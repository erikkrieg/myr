mod diagnostics;
mod document;
mod snapshot;
use document::OpenDocument;
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::{
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
    DocumentFormattingParams, DocumentSymbolParams, ReferenceParams, TextDocumentPositionParams,
};
use serde_json::{Value, json};
use snapshot::CatalogFile;
use std::{collections::BTreeMap, error::Error, path::PathBuf};

fn main() {
    if let Err(error) = run() {
        eprintln!("myr-lsp: {error}");
        std::process::exit(1);
    }
}
fn run() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let mut catalog = None;
    let mut preferences = None;
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--version" => {
                println!("myr-lsp {}", myr_language::identity::version());
                return Ok(());
            }
            "--help" => {
                println!(
                    "myr-lsp [--stdio] [--catalog PATH [--preferences PATH]]\nLanguage Server Protocol over stdin/stdout for .myr files.\nA missing preferences file contributes no overrides."
                );
                return Ok(());
            }
            "--stdio" => (),
            "--catalog" | "--preferences" => {
                let path = args
                    .next()
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or_else(|| format!("{argument} requires a path"))?;
                if argument == "--catalog" {
                    catalog = Some(PathBuf::from(path));
                } else {
                    preferences = Some(PathBuf::from(path));
                }
            }
            _ => return Err(format!("Unknown argument {argument}; use --help").into()),
        }
    }
    if preferences.is_some() && catalog.is_none() {
        return Err("--preferences requires --catalog".into());
    }
    let catalog = catalog
        .as_deref()
        .map(|path| CatalogFile::open(path, preferences.as_deref()))
        .transpose()?;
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
        let refreshed = source.as_mut().is_some_and(CatalogFile::refresh);
        if refreshed && let Some(file) = &source {
            for document in documents.values_mut() {
                document.set_source(file);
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
                if let Err(error) = notify(
                    connection,
                    notification,
                    &mut documents,
                    source.as_ref(),
                    refreshed,
                ) {
                    eprintln!("myr-lsp: ignored invalid notification: {error}");
                }
            }
            Message::Response(_) => (),
        }
        if refreshed {
            for (uri, document) in &documents {
                publish(connection, uri, Some(document))?;
            }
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
    source: Option<&CatalogFile>,
    republish_all: bool,
) -> Result<(), Box<dyn Error>> {
    let (uri, version, text) = match notification.method.as_str() {
        "textDocument/didOpen" => {
            let params: DidOpenTextDocumentParams = serde_json::from_value(notification.params)?;
            let item = params.text_document;
            (item.uri.as_str().to_owned(), item.version, item.text)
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
            let Some(change) = params.content_changes.into_iter().last() else {
                return Ok(());
            };
            (uri.to_owned(), params.text_document.version, change.text)
        }
        "textDocument/didClose" => {
            let params: DidCloseTextDocumentParams = serde_json::from_value(notification.params)?;
            let uri = params.text_document.uri.as_str();
            documents.remove(uri);
            return publish(connection, uri, None);
        }
        _ => return Ok(()),
    };
    let mut document = OpenDocument::new(&uri, version, text);
    if let Some(file) = source {
        document.set_source(file);
    }
    if !republish_all {
        publish(connection, &uri, Some(&document))?;
    }
    documents.insert(uri, document);
    Ok(())
}
