use super::*;
use serde_json::{Value, json};
use std::{
    io::Write,
    os::unix::{fs::PermissionsExt, process::CommandExt},
};

fn tool(name: &str) -> PathBuf {
    env::split_paths(&env::var_os("PATH").unwrap())
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .and_then(|path| std::path::absolute(path).ok())
        .unwrap_or_else(|| panic!("Missing {name} on PATH"))
}

pub(super) fn install(cli: &Path) {
    // Reuse this test executable for the protocol. Keep libtest output off the
    // simulated CLI's stdout, even when its caller supplies an empty PATH.
    let wrapper = format!(
        "#!{}\ntest_binary={}\n{}",
        tool("sh").display(),
        shell_words::quote(env::current_exe().unwrap().to_str().unwrap()),
        include_str!("fake_mux.sh"),
    );
    fs::write(cli, wrapper).unwrap();
    fs::set_permissions(cli, fs::Permissions::from_mode(0o700)).unwrap();
}

struct Host(PathBuf);

impl Host {
    fn log(&self, file: &str, value: impl std::fmt::Display) {
        let mut log = fs::File::options()
            .create(true)
            .append(true)
            .open(self.0.join(file))
            .unwrap();
        writeln!(log, "{value}").unwrap();
    }

    fn launch(&self, argv: &[String], cwd: &str) {
        fs::write(self.0.join("command"), json!(argv).to_string()).unwrap();
        if self.0.join("simulated").exists() {
            return;
        }
        let [outer, run, control, inner, launch] = argv else {
            panic!("{argv:?}")
        };
        assert_eq!(outer, inner);
        assert_eq!(outer, "/bin/sh");
        assert_eq!(Path::new(run), Path::new(control).join("run.sh"));
        assert_eq!(Path::new(launch), Path::new(control).join("command.sh"));
        // Nix builders expose shell utilities through PATH instead of /usr/bin.
        let script = fs::read_to_string(launch).unwrap();
        let args = script.strip_prefix("exec /usr/bin/env ").unwrap();
        fs::write(
            launch,
            format!(
                "exec {} {args}",
                shell_words::quote(tool("env").to_str().unwrap())
            ),
        )
        .unwrap();
        let sh = tool("sh");
        let mut child = Command::new(&sh);
        child
            .arg(run)
            .arg(control)
            .arg(&sh)
            .arg(launch)
            .current_dir(cwd)
            .env_clear()
            .env("HOME", &self.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        for key in ["PATH", "TMPDIR"] {
            if let Some(value) = env::var_os(key) {
                child.env(key, value);
            }
        }
        let pid = child.spawn().unwrap().id();
        fs::write(self.0.join("pid"), pid.to_string()).unwrap();
    }

    fn mode(&self) -> String {
        fs::read_to_string(self.0.join("probe")).unwrap_or_else(|_| "running".into())
    }

    fn command(&self) -> Vec<String> {
        let mut args: Vec<String> =
            serde_json::from_slice(&fs::read(self.0.join("command")).unwrap()).unwrap();
        if self.mode() == "reused" {
            args[0] = "another-pane".into();
        }
        args
    }

    fn probe(&self) -> Option<bool> {
        let mode = self.mode();
        let state = match mode.as_str() {
            "transient" if self.0.join("probes").exists() => "running",
            "transient" => "offline",
            other => other,
        };
        self.log("probes", state);
        match state {
            "offline" => std::process::exit(1),
            "malformed" => None,
            _ => Some(matches!(state, "exited" | "reused")),
        }
    }

    fn close(&self) {
        fs::write(self.0.join("closed"), "").unwrap();
        if let Ok(pid) = fs::read_to_string(self.0.join("pid")) {
            let pid: u32 = pid.parse().unwrap();
            assert!(pid > 1);
            let _ = Command::new(tool("sh"))
                .arg("-c")
                .arg(format!("kill -TERM -{pid}"))
                .status();
        }
    }

    fn rex(&self, method: &str, request: Value) -> Value {
        assert_eq!(request["session_id"], "session:test");
        match method {
            "session.describe_block" => {
                let mut block = json!({"host_id":"local-test","window_id":"window:origin"});
                if request["block_id"] == "block:editor" {
                    if self.mode() == "offline" {
                        std::process::exit(1);
                    }
                    block["options"] = json!({"command": self.command()});
                } else {
                    assert_eq!(request["block_id"], "block:origin");
                }
                json!({"block":block})
            }
            "session.new_layer" => {
                assert_eq!(request["window_id"], "window:origin");
                assert_eq!(request["bounds"], json!([0.1, 0.1, 0.8, 0.8]));
                let options = &request["layout"]["block"]["options"];
                let args: Vec<String> = serde_json::from_value(options["command"].clone()).unwrap();
                self.launch(&args, options["cwd"].as_str().unwrap());
                json!({"layer_id":"layer:editor","block_ids":["block:editor"]})
            }
            "com.superlogical.terminal.process" => {
                assert_eq!(request["block_id"], "block:editor");
                match self.probe() {
                    Some(exited) => json!({"last_exit":exited.then_some(7)}),
                    None => json!({}),
                }
            }
            "block.close" => {
                assert_eq!(request["block_id"], "block:editor");
                self.close();
                json!({})
            }
            _ => panic!("{method}"),
        }
    }

    fn handle(&self, args: &[String]) -> String {
        self.log("calls", json!(args));
        let temp = env::var("TMPDIR").ok();
        self.log("temp-dirs", json!(temp));
        if let Ok(required) = fs::read_to_string(self.0.join("required-temp"))
            && temp.as_ref() != Some(&required)
        {
            eprintln!("There is no active session!");
            std::process::exit(1);
        }
        let has = |value| args.iter().any(|arg| arg == value);
        let after = |value| args.iter().position(|arg| arg == value).unwrap() + 1;
        if has("whoami") {
            json!({"host_id":"local-test"}).to_string()
        } else if has("api") {
            self.rex(
                &args[args.len() - 2],
                serde_json::from_str(args.last().unwrap()).unwrap(),
            )
            .to_string()
        } else if has("list-panes") {
            assert_eq!(&args[..2], ["--session", "test"]);
            let mut panes = vec![json!({"id":3,"is_plugin":false,"tab_id":9})];
            if self.0.join("command").exists() {
                let Some(exited) = self.probe() else {
                    return "{}".into();
                };
                panes.push(json!({"id":7,"is_plugin":false,"exited":exited,"pane_command":self.command().join(" ")}));
            }
            json!(panes).to_string()
        } else if has("run") {
            assert_eq!(args[after("--tab-id")], "9");
            assert_eq!(env::var("ZELLIJ_PANE_ID").unwrap(), "3");
            assert!(has("--floating"));
            self.launch(&args[after("--")..], &args[after("--cwd")]);
            if self.0.join("reject").exists() {
                eprintln!("Synthetic launcher failure");
                std::process::exit(1);
            }
            "terminal_7".into()
        } else {
            assert!(has("close-pane"));
            assert_eq!(args.last().unwrap(), "terminal_7");
            self.close();
            String::new()
        }
    }
}

#[test]
#[ignore = "invoked only by the fixture in a separate process"]
fn dispatch() {
    let Ok(dir) = env::var("MYR_MUX_TEST") else {
        return;
    };
    let host = Host(PathBuf::from(dir));
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    let args: Vec<_> = input.split_terminator('\0').map(str::to_owned).collect();
    let reply = host.handle(&args);
    fs::write(host.0.join("reply"), format!("{reply}\n")).unwrap();
}
