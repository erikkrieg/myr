mod diagnostics;
mod document;
mod snapshot;
use document::OpenDocument;
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::{
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
    DocumentFormattingParams, DocumentSymbolParams, ReferenceParams, TextDocumentPositionParams,
};
use myr_language::catalog::Catalog;
use serde_json::{Value, json};
use snapshot::CatalogFile;
use std::{collections::BTreeMap, error::Error, sync::Arc};

fn main() {
    if let Err(error) = run() {
        eprintln!("myr-lsp: {error}");
        std::process::exit(1);
    }
}
fn run() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let mut catalog = None;
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--version" => {
                println!("myr-lsp {}", myr_language::identity::version());
                return Ok(());
            }
            "--help" => {
                println!(
                    "myr-lsp [--stdio] [--catalog PATH]\nLanguage Server Protocol over stdin/stdout for .myr files."
                );
                return Ok(());
            }
            "--stdio" => (),
            "--catalog" => {
                let path = args.next().ok_or("--catalog requires a file")?;
                catalog = Some(CatalogFile::open(path.as_ref())?);
            }
            _ => return Err(format!("Unknown argument {argument}; use --help").into()),
        }
    }
    let (connection, threads) = Connection::stdio();
    let result = serve(&connection, catalog);
    drop(connection);
    threads.join()?;
    result
}
fn serve(connection: &Connection, mut source: Option<CatalogFile>) -> Result<(), Box<dyn Error>> {
    let (id, _) = connection.initialize_start()?;
    connection.initialize_finish(
        id,
        json!({
            "capabilities": {
                "positionEncoding":"utf-16",
                "textDocumentSync":{"openClose":true,"change":1},
                "documentFormattingProvider":true,"documentSymbolProvider":true,"definitionProvider":true,"referencesProvider":true,"hoverProvider":true,
                "completionProvider":{"resolveProvider":false}
            },
            "serverInfo":{"name":"myr-lsp","version":myr_language::identity::version()}
        }),
    )?;
    let mut documents = BTreeMap::<String, OpenDocument>::new();
    for message in &connection.receiver {
        if let Some(file) = &mut source
            && file.refresh()
        {
            for document in documents.values_mut() {
                document.set_catalog(file.catalog.clone());
            }
        }
        match message {
            Message::Request(request) => {
                if connection.handle_shutdown(&request)? {
                    return Ok(());
                }
                let response = respond(request, &documents);
                connection.sender.send(response.into())?;
            }
            Message::Notification(notification) => {
                if notification.method == "exit" {
                    return Err("exit before shutdown".into());
                }
                let catalog = source.as_ref().and_then(|file| file.catalog.clone());
                if let Err(error) = notify(connection, notification, &mut documents, catalog) {
                    eprintln!("myr-lsp: ignored invalid notification: {error}");
                }
            }
            Message::Response(_) => (),
        }
    }
    Ok(())
}
fn respond(request: Request, documents: &BTreeMap<String, OpenDocument>) -> Response {
    let id = request.id.clone();
    let result: Result<Value, serde_json::Error> = (|| {
        if request.method == "textDocument/formatting" {
            let params: DocumentFormattingParams = serde_json::from_value(request.params)?;
            return Ok(documents
                .get(params.text_document.uri.as_str())
                .map_or(json!([]), OpenDocument::formatting));
        }
        if request.method == "textDocument/documentSymbol" {
            let params: DocumentSymbolParams = serde_json::from_value(request.params)?;
            return Ok(documents
                .get(params.text_document.uri.as_str())
                .map_or(json!([]), OpenDocument::symbols));
        }
        if request.method == "textDocument/references" {
            let params: ReferenceParams = serde_json::from_value(request.params)?;
            let uri = params.text_document_position.text_document.uri.as_str();
            return Ok(documents.get(uri).map_or(json!([]), |document| {
                document.references(
                    uri,
                    params.text_document_position.position,
                    params.context.include_declaration,
                )
            }));
        }
        if !matches!(
            request.method.as_str(),
            "textDocument/hover" | "textDocument/definition" | "textDocument/completion"
        ) {
            return Ok(Value::Null);
        }
        let params: TextDocumentPositionParams = serde_json::from_value(request.params)?;
        let uri = params.text_document.uri.as_str();
        let Some(document) = documents.get(uri) else {
            return Ok(Value::Null);
        };
        Ok(match request.method.as_str() {
            "textDocument/hover" => document.hover(params.position),
            "textDocument/definition" => document.definition(uri, params.position),
            "textDocument/completion" => document.completion(params.position),
            _ => unreachable!(),
        })
    })();
    if !matches!(
        request.method.as_str(),
        "textDocument/formatting"
            | "textDocument/documentSymbol"
            | "textDocument/references"
            | "textDocument/hover"
            | "textDocument/definition"
            | "textDocument/completion"
    ) {
        return Response::new_err(
            id,
            ErrorCode::MethodNotFound as i32,
            format!("Unsupported method {}", request.method),
        );
    }
    match result {
        Ok(value) => Response::new_ok(id, value),
        Err(error) => Response::new_err(id, ErrorCode::InvalidParams as i32, error.to_string()),
    }
}
fn publish(
    connection: &Connection,
    uri: &str,
    document: Option<&OpenDocument>,
) -> Result<(), Box<dyn Error>> {
    connection.sender.send(
        Notification::new(
            "textDocument/publishDiagnostics".into(),
            json!({
                "uri":uri,"version":document.map(|d| d.version),
                "diagnostics":document.map_or(vec![], OpenDocument::diagnostics)
            }),
        )
        .into(),
    )?;
    Ok(())
}
fn notify(
    connection: &Connection,
    notification: Notification,
    documents: &mut BTreeMap<String, OpenDocument>,
    catalog: Option<Arc<Catalog>>,
) -> Result<(), Box<dyn Error>> {
    match notification.method.as_str() {
        "textDocument/didOpen" => {
            let params: DidOpenTextDocumentParams = serde_json::from_value(notification.params)?;
            let item = params.text_document;
            let uri = item.uri.as_str().to_owned();
            let document = OpenDocument::new(&uri, item.version, item.text).with_catalog(catalog);
            publish(connection, &uri, Some(&document))?;
            documents.insert(uri, document);
        }
        "textDocument/didChange" => {
            let params: DidChangeTextDocumentParams = serde_json::from_value(notification.params)?;
            let uri = params.text_document.uri.as_str();
            let Some(current) = documents.get(uri) else {
                return Ok(());
            };
            if params.text_document.version <= current.version {
                return Ok(());
            }
            if params
                .content_changes
                .iter()
                .any(|change| change.range.is_some())
            {
                return Err("Client sent ranged changes despite full-sync capability".into());
            }
            if let Some(change) = params.content_changes.into_iter().last() {
                let document = OpenDocument::new(uri, params.text_document.version, change.text)
                    .with_catalog(catalog);
                publish(connection, uri, Some(&document))?;
                documents.insert(uri.into(), document);
            }
        }
        "textDocument/didClose" => {
            let params: DidCloseTextDocumentParams = serde_json::from_value(notification.params)?;
            let uri = params.text_document.uri.as_str();
            documents.remove(uri);
            publish(connection, uri, None)?;
        }
        _ => (),
    }
    Ok(())
}
