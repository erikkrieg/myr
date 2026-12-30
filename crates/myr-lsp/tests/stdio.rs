use lsp_server::{Message, Notification, Request};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufReader, Read},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

const URI: &str = "file:///synthetic/%F0%9F%A6%80.myr";
const TIMEOUT: Duration = Duration::from_secs(5);

struct Client {
    child: Child,
    replies: Receiver<Message>,
    version: i32,
    next_id: i32,
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Client {
    fn start(options: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_myr-lsp"))
            .arg("--stdio")
            .args(options)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let (tx, replies) = mpsc::channel();
        thread::spawn(move || {
            while let Some(message) = Message::read(&mut stdout).unwrap() {
                if tx.send(message).is_err() {
                    return;
                }
            }
        });
        let mut client = Self {
            child,
            replies,
            version: 0,
            next_id: 0,
        };
        let info = client.request("initialize", json!({"processId":null, "capabilities":{}}));
        assert_eq!(info["capabilities"]["positionEncoding"], "utf-16");
        assert_eq!(info["capabilities"]["documentFormattingProvider"], true);
        client.notify("initialized", json!({}));
        client
    }

    fn receive(&self) -> Message {
        self.replies.recv_timeout(TIMEOUT).expect("server reply")
    }

    fn send(&mut self, message: Message) {
        message.write(self.child.stdin.as_mut().unwrap()).unwrap();
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(Notification::new(method.into(), params).into());
    }

    fn call(&mut self, method: &str, params: Value) -> lsp_server::Response {
        self.next_id += 1;
        self.send(Request::new(self.next_id.into(), method.into(), params).into());
        let reply = self.receive();
        let Message::Response(response) = reply else {
            panic!("Unexpected {reply:?}")
        };
        assert_eq!(response.id, self.next_id.into());
        response
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let response = self.call(method, params);
        assert!(response.error.is_none(), "{response:?}");
        response.result.unwrap_or(Value::Null)
    }

    fn diagnostics(&self) -> Vec<Value> {
        let Message::Notification(note) = self.receive() else {
            panic!("Expected diagnostics")
        };
        assert_eq!(note.method, "textDocument/publishDiagnostics");
        assert_eq!(note.params["uri"], URI);
        if self.version > 1 {
            assert_eq!(note.params["version"], self.version);
        }
        note.params["diagnostics"].as_array().unwrap().clone()
    }

    fn edit(&mut self, text: &str) -> Vec<Value> {
        self.version += 1;
        if self.version == 1 {
            self.notify(
                "textDocument/didOpen",
                json!({"textDocument":{"uri":URI,"languageId":"myr","version":1,"text":text}}),
            );
        } else {
            self.notify("textDocument/didChange", json!({"textDocument":{"uri":URI,"version":self.version},"contentChanges":[{"text":text}]}));
        }
        self.diagnostics()
    }

    fn at(&mut self, method: &str, line: u32, column: u32) -> Value {
        self.request(
            &format!("textDocument/{method}"),
            json!({"textDocument":{"uri":URI},"position":{"line":line,"character":column}}),
        )
    }

    fn finish(mut self) {
        self.notify("textDocument/didClose", json!({"textDocument":{"uri":URI}}));
        self.version = 0;
        assert!(self.diagnostics().is_empty());
        self.request("shutdown", Value::Null);
        self.notify("exit", Value::Null);
        self.child.stdin.take();
        let deadline = Instant::now() + TIMEOUT;
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline, "server did not stop");
            thread::sleep(Duration::from_millis(10));
        };
        let mut errors = String::new();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut errors)
            .unwrap();
        assert!(status.success() && errors.is_empty(), "{status}: {errors}");
    }
}

#[test]
fn unicode_documents_diagnostics_and_stale_versions() {
    let mut server = Client::start(&[]);
    let valid = "pane 'café 😀' {custom:{values:[true,0x2,],}}\nscreen Main ['café 😀' empty]";
    assert!(server.edit(valid).is_empty());
    let doc = json!({"textDocument":{"uri":URI}});
    let symbols = server.request("textDocument/documentSymbol", doc.clone());
    assert_eq!(symbols.as_array().unwrap().len(), 2);
    assert_eq!(
        server.at("definition", 1, 16)["range"]["start"],
        json!({"line":0,"character":5})
    );
    assert!(
        server
            .at("completion", 1, 13)
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["label"] == "café 😀")
    );
    assert_eq!(server.at("hover", 1, 16)["contents"]["kind"], "plaintext");
    let format = json!({"textDocument":{"uri":URI},"options":{"tabSize":2,"insertSpaces":true}});
    let edits = server.request("textDocument/formatting", format.clone());
    let formatted = edits[0]["newText"].as_str().unwrap();
    assert!(formatted.contains("values: [\n") && formatted.contains("0x2"));
    assert_eq!(server.edit("pane 'café 😀' {")[0]["severity"], 1);
    assert_eq!(server.request("textDocument/formatting", format), json!([]));
    assert!(server.edit(valid).is_empty());
    let warnings = server.edit(&format!("{valid}\nscreen main ['café 😀']"));
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0]["severity"], 2);
    assert!(
        warnings[0]["message"]
            .as_str()
            .unwrap()
            .contains("use \"Main\"")
    );
    assert_eq!(
        warnings[0]["range"]["start"],
        json!({"line":2,"character":7})
    );
    let related = &warnings[0]["relatedInformation"][0]["location"];
    assert_eq!(related["uri"], URI);
    assert_eq!(related["range"]["start"], json!({"line":1,"character":7}));
    assert!(server.edit(valid).is_empty());
    server.notify(
        "textDocument/didChange",
        json!({"textDocument":{"uri":URI,"version":2},"contentChanges":[{"text":"bad"}]}),
    );
    assert_eq!(server.request("textDocument/documentSymbol", doc), symbols);
    for (method, code) in [("textDocument/hover", -32602), ("unknown/request", -32601)] {
        assert_eq!(server.call(method, json!({})).error.unwrap().code, code);
    }
    server.finish();
}

#[test]
fn preferences_require_an_explicit_catalog() {
    let output = Command::new(env!("CARGO_BIN_EXE_myr-lsp"))
        .args(["--preferences", "shared.myr"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--preferences requires --catalog"));
}

#[test]
fn preference_changes_refresh_open_documents_and_recover_from_errors() {
    let root = std::env::temp_dir().join(format!("myr-lsp-preferences-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let metadata = root.join("app.json");
    let preferences = root.join("preferences.myr");
    let mut catalog =
        myr_language::catalog::Catalog::read("tests/fixtures/completion.catalog.json").unwrap();
    catalog.app = myr_language::parse_options(
        metadata.to_str().unwrap(),
        "{theme:'dusk', themes:{dusk:{file:'missing.json5'}}}",
    )
    .unwrap();
    fs::write(&metadata, catalog.to_json().unwrap()).unwrap();

    let mut server = Client::start(&[
        "--preferences",
        preferences.to_str().unwrap(),
        "--catalog",
        metadata.to_str().unwrap(),
    ]);
    let user = "pane profile {wrap:true}";
    assert_eq!(server.edit(user)[0]["severity"], 1);
    let refresh = |server: &mut Client| {
        server.notify("workspace/didChangeWatchedFiles", json!({"changes":[]}));
        server.diagnostics()
    };
    fs::write(&preferences, "app {theme:'paper'}").unwrap();
    assert!(refresh(&mut server).is_empty());
    let hover = server.at("hover", 0, 20);
    assert!(
        hover["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("home: true")
    );
    fs::write(&preferences, "app {graphics:'kitty'}").unwrap();
    let invalid = refresh(&mut server);
    assert!(
        invalid[0]["message"]
            .as_str()
            .unwrap()
            .contains("Unsupported shared preference")
    );
    assert!(
        invalid[0]["relatedInformation"][0]["location"]["uri"]
            .as_str()
            .unwrap()
            .ends_with("/preferences.myr")
    );
    fs::write(&preferences, "app {theme:'slate'}").unwrap();
    assert!(server.edit(user).is_empty());
    fs::remove_file(&preferences).unwrap();
    assert_eq!(refresh(&mut server)[0]["severity"], 1);
    server.finish();
    fs::remove_file(metadata).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn catalog_completions_replace_utf16_ranges() {
    let mut server = Client::start(&["--catalog", "tests/fixtures/completion.catalog.json"]);
    server.edit("");
    for (draft, column, label, start, end, result, tail) in [
        (
            "pane profile {wr",
            16,
            "wrap",
            14,
            16,
            r#"pane profile {"wrap""#,
            ":true}",
        ),
        (
            "screen home {panes:{profile:{wr",
            31,
            "wrap",
            29,
            31,
            r#"screen home {panes:{profile:{"wrap""#,
            ":false}}}",
        ),
        (
            "app {tag:'😀', navigationKeys:'shiftHjkl', extra:1}",
            33,
            "shiftHjkl",
            30,
            41,
            r#"app {tag:'😀', navigationKeys:"shiftHjkl", extra:1}"#,
            "",
        ),
        (
            "app {navigationKeys:'sh}",
            23,
            "shiftHjkl",
            20,
            23,
            r#"app {navigationKeys:"shiftHjkl"}"#,
            "",
        ),
    ] {
        server.edit(draft);
        let items = server.at("completion", 0, column);
        let mut found = items
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["label"] == label);
        let edit = &found.next().unwrap()["textEdit"];
        assert!(found.next().is_none());
        assert_eq!(
            edit["range"],
            json!({"start":{"line":0,"character":start},"end":{"line":0,"character":end}})
        );
        let mut text: Vec<_> = draft.encode_utf16().collect();
        text.splice(start..end, edit["newText"].as_str().unwrap().encode_utf16());
        assert_eq!(String::from_utf16(&text).unwrap(), result);
        assert!(server.edit(&format!("{result}{tail}")).is_empty());
    }
    server.edit("app {navigationKeys:'😀'}");
    assert_eq!(server.at("completion", 0, 22), json!([]));
    assert_eq!(server.at("completion", 0, 26), json!([]));
    server.edit("pane profile { // wr");
    assert_eq!(server.at("completion", 0, 20), json!([]));
    server.finish();
}
