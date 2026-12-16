use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

mod multiplexers;
use multiplexers::{Pane, Probe};

/// Where to open an external editor. If a floating pane cannot be set up,
/// the runner suspends the TUI and runs the command in the current terminal.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OpenMode {
    /// Use the detected Zellij or Rex session. Suspend if the host is ambiguous.
    #[default]
    Auto,
    /// Pause the TUI and give the editor the current terminal until it exits.
    Suspend,
    /// Try a floating pane in the originating Zellij tab.
    Zellij,
    /// Try a floating layer in the originating Rex window on the same host.
    Rex,
}

/// A terminal editor request. Generic terminal commands still always suspend.
pub struct Request {
    /// Command to run. Use a wait flag for editors that otherwise exit before editing ends.
    ///
    /// Use [`OpenMode::Suspend`] if the child must honor [`Command::env_clear`].
    /// Floating hosts reconstruct the launch environment from the process and
    /// explicit variable changes. They cannot detect an environment reset.
    pub command: Command,
    /// How the runner should hand the terminal to the editor.
    pub mode: OpenMode,
    /// Executable name or path for the Zellij CLI.
    pub zellij: PathBuf,
    /// Executable name or path for the Rex CLI.
    pub rex: PathBuf,
}
impl Request {
    /// Takes ownership of `command` with `OpenMode::Auto` and the default
    /// executable names `zellij` and `rex`.
    pub fn new(command: Command) -> Self {
        Self {
            command,
            mode: OpenMode::Auto,
            zellij: "zellij".into(),
            rex: "rex".into(),
        }
    }
    /// Uses `TUI_EDITOR_MODE` to choose `auto` (the default), `suspend`, `zellij`
    /// or `rex` for the supplied command. Unknown values select `suspend`.
    /// `TUI_ZELLIJ` and `TUI_REX` override the respective executable paths.
    pub fn from_environment(command: Command) -> Self {
        let mut request = Self::new(command);
        request.mode = match env::var("TUI_EDITOR_MODE").as_deref() {
            Ok("zellij") => OpenMode::Zellij,
            Ok("rex") => OpenMode::Rex,
            Ok("suspend") => OpenMode::Suspend,
            Ok("auto") | Err(_) => OpenMode::Auto,
            _ => OpenMode::Suspend,
        };
        if let Some(path) = env::var_os("TUI_ZELLIJ") {
            request.zellij = path.into();
        }
        if let Some(path) = env::var_os("TUI_REX") {
            request.rex = path.into();
        }
        request
    }
}

pub(crate) enum Outcome {
    Finished(io::Result<ExitStatus>),
    Suspend(Box<Command>, Option<String>),
}

pub(crate) struct Job {
    cancel: Arc<AtomicBool>,
    opened: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    result: mpsc::Receiver<Outcome>,
}
impl Job {
    pub fn start(request: Request) -> io::Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let opened = Arc::new(AtomicBool::new(false));
        let ready = opened.clone();
        let (send, result) = mpsc::channel();
        let flag = cancel.clone();
        let worker = thread::Builder::new()
            .name("tui-editor".into())
            .spawn(move || {
                let captured = crate::terminal::capture_background_unwind(
                    std::panic::AssertUnwindSafe(|| execute(request, &flag, &ready)),
                );
                let outcome = captured.result.unwrap_or_else(|_| {
                    Outcome::Finished(Err(io::Error::other(format!(
                        "Editor worker panicked: {}",
                        captured.panics.join("\n")
                    ))))
                });
                let _ = send.send(outcome);
            })?;
        Ok(Self {
            cancel,
            opened,
            worker: Some(worker),
            result,
        })
    }
    pub fn opened(&self) -> bool {
        self.opened.load(Ordering::Relaxed)
    }
    pub fn poll(&self) -> Option<Outcome> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Outcome::Finished(Err(
                io::Error::other("Editor worker stopped"),
            ))),
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn execute(request: Request, cancel: &AtomicBool, opened: &AtomicBool) -> Outcome {
    let result: io::Result<Option<(Control, Pane)>> = (|| {
        let Some(target) = multiplexers::Target::detect(&request, cancel)? else {
            return Ok(None);
        };
        let control = Control::new(&request.command)?;
        let pane = target.open(&control, cancel)?;
        // A late launcher response cannot start an editor after suspend fallback.
        if cancel.load(Ordering::Relaxed) {
            pane.close_if_owned();
            return Err(io::ErrorKind::Interrupted.into());
        }
        fs::write(control.path.join("go"), b"").inspect_err(|_| pane.close_if_owned())?;
        opened.store(true, Ordering::Relaxed);
        Ok(Some((control, pane)))
    })();
    match result {
        Ok(Some((control, pane))) => Outcome::Finished(wait(control, pane, cancel)),
        Ok(None) => Outcome::Suspend(Box::new(request.command), None),
        Err(error) => Outcome::Suspend(
            Box::new(request.command),
            Some(format!(
                "Floating editor unavailable; using suspend: {error}"
            )),
        ),
    }
}

fn wait(control: Control, pane: Pane, cancel: &AtomicBool) -> io::Result<ExitStatus> {
    let status = wait_for_exit(control, pane, cancel)?;
    // The shell or env can return these codes without ever starting the editor.
    if let Some(code @ (126 | 127)) = status.code() {
        return Err(io::Error::other(format!(
            "Could not confirm the floating editor started (launcher status {code})"
        )));
    }
    Ok(status)
}

fn wait_for_exit(control: Control, pane: Pane, cancel: &AtomicBool) -> io::Result<ExitStatus> {
    let mut check = Instant::now();
    loop {
        if let Some(status) = control.status()? {
            pane.close_if_owned();
            return Ok(status);
        }
        if cancel.load(Ordering::Relaxed) {
            pane.close_if_owned();
            return Err(io::ErrorKind::Interrupted.into());
        }
        if Instant::now() >= check {
            // A failed host query says nothing about the editor's unsaved work.
            if pane.probe(cancel) == Probe::Exited {
                return control.status()?.ok_or_else(|| {
                    io::Error::other("Floating editor closed before reporting its exit status")
                });
            }
            check = Instant::now() + Duration::from_millis(500);
        }
        thread::sleep(Duration::from_millis(30));
    }
}

struct Control {
    _directory: tempfile::TempDir,
    path: PathBuf,
    cwd: PathBuf,
    argv: Vec<String>,
}
impl Control {
    fn new(command: &Command) -> io::Result<Self> {
        let directory = tempfile::Builder::new()
            .prefix("tui-floating-editor-")
            .tempdir()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700))?;
        }
        let path = directory.path().to_owned();
        fs::write(path.join("run.sh"), include_str!("run.sh"))?;
        let cwd = command
            .get_current_dir()
            .map(Path::to_owned)
            .unwrap_or(env::current_dir()?);
        let cwd = fs::canonicalize(cwd)?;
        let mut editor_argv = vec!["/usr/bin/env".to_owned()];
        for (key, value) in command.get_envs() {
            if value.is_none() {
                editor_argv.extend(["-u".into(), utf8(key)?]);
            }
        }
        let path_env = command.get_envs().find(|(key, _)| *key == "PATH");
        let search = match path_env {
            Some((_, value)) => value.map(ToOwned::to_owned),
            None => env::var_os("PATH"),
        };
        let mut environment: std::collections::BTreeMap<_, _> = env::vars_os()
            .filter(|(key, _)| {
                let name = key.to_string_lossy();
                !name.starts_with("REX_")
                    && !name.starts_with("ZELLIJ")
                    && !matches!(
                        name.as_ref(),
                        "TERM"
                            | "COLORTERM"
                            | "LINES"
                            | "COLUMNS"
                            | "TERM_PROGRAM"
                            | "TERM_PROGRAM_VERSION"
                            | "TERM_SESSION_ID"
                            | "WINDOWID"
                    )
            })
            .collect();
        for (key, value) in command.get_envs() {
            if let Some(value) = value {
                environment.insert(key.into(), value.into());
            } else {
                environment.remove(key);
            }
        }
        for (key, value) in environment {
            editor_argv.push(format!("{}={}", utf8(&key)?, utf8(&value)?));
        }
        let program = Path::new(command.get_program());
        let program = if program.is_absolute() {
            program.to_owned()
        } else if program.components().count() > 1 {
            cwd.join(program)
        } else {
            search
                .as_ref()
                .and_then(|paths| {
                    env::split_paths(paths)
                        .map(|p| cwd.join(p).join(program))
                        .find(|p| p.is_file())
                })
                .ok_or_else(|| io::Error::other("Editor executable is not on PATH"))?
        };
        editor_argv.push(utf8(program.as_os_str())?);
        for arg in command.get_args() {
            editor_argv.push(utf8(arg)?);
        }
        // Keep inherited environment values out of multiplexer arguments and metadata.
        let launch = path.join("command.sh");
        fs::write(
            &launch,
            format!("exec {}\n", shell_words::join(&editor_argv)),
        )?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&launch, fs::Permissions::from_mode(0o600))?;
        }
        let argv = vec![
            "/bin/sh".into(),
            utf8(path.join("run.sh").as_os_str())?,
            utf8(path.as_os_str())?,
            "/bin/sh".into(),
            utf8(launch.as_os_str())?,
        ];
        Ok(Self {
            _directory: directory,
            path,
            cwd,
            argv,
        })
    }
    fn status(&self) -> io::Result<Option<ExitStatus>> {
        match fs::read_to_string(self.path.join("status")) {
            Ok(text) => {
                let code: u8 = text.trim().parse().map_err(io::Error::other)?;
                #[cfg(unix)]
                {
                    use std::os::unix::process::ExitStatusExt;
                    Ok(Some(ExitStatus::from_raw(i32::from(code) << 8)))
                }
                #[cfg(not(unix))]
                {
                    let _ = code;
                    Err(io::Error::other("Floating editors require Unix"))
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
}
fn utf8(value: &std::ffi::OsStr) -> io::Result<String> {
    value
        .to_str()
        .map(str::to_owned)
        .ok_or_else(|| io::Error::other("Floating editor arguments require UTF-8"))
}

fn quiet(command: &mut Command, cancel: &AtomicBool) -> io::Result<String> {
    let output = tempfile::tempfile()?;
    let errors = tempfile::tempfile()?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(output.try_clone()?)
        .stderr(errors.try_clone()?)
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other(
                "Multiplexer command cancelled or timed out",
            ));
        }
        thread::sleep(Duration::from_millis(20));
    };
    let read = |mut file: fs::File| -> io::Result<String> {
        use std::io::{Seek, SeekFrom};
        file.seek(SeekFrom::Start(0))?;
        let mut value = String::new();
        file.take(64 * 1024).read_to_string(&mut value)?;
        Ok(value)
    };
    if status.success() {
        read(output)
    } else {
        let error = read(errors)?;
        Err(io::Error::other(format!(
            "Multiplexer command {status}: {}",
            error.trim()
        )))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use multiplexers::Target;
    use std::os::unix::fs::PermissionsExt;

    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let cli = dir.path().join("fake multiplexer");
        let script = dir.path().join("fake_mux.py");
        fs::write(&script, include_str!("external/fake_mux.py")).unwrap();
        let python = env::var_os("MYR_TEST_PYTHON").unwrap_or_else(|| "python3".into());
        let status = Command::new(python)
            .args(["-I", "-B", "-S"])
            .arg(script)
            .arg("--install")
            .arg(&cli)
            .status()
            .expect("Set MYR_TEST_PYTHON or put python3 on PATH");
        assert!(status.success(), "Failed to install fake multiplexer");
        (dir, cli)
    }
    fn test_editor(root: &Path, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(root)
            .env("HOME", root)
            .env_remove("BASH_ENV")
            .env_remove("ENV");
        command
    }
    fn target(cli: PathBuf, rex: bool) -> Target {
        if rex {
            Target::Rex {
                cli,
                session: "session:test".into(),
                origin: "block:origin".into(),
            }
        } else {
            Target::Zellij {
                cli,
                session: "test".into(),
                origin: 3,
                temp_dir: None,
            }
        }
    }
    #[test]
    fn fake_multiplexer_keeps_its_interpreter_without_python_on_the_host_path() {
        let (dir, cli) = fixture();
        let output = Command::new(cli)
            .args(["--autostart=false", "whoami", "--json"])
            .env_clear()
            .env("HOME", dir.path())
            .env("PATH", dir.path())
            .env("PYTHONHOME", dir.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let identity: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(identity["host_id"], "local-test");
    }
    #[test]
    #[cfg(feature = "layout-config")]
    fn floating_launch_failure_keeps_recovered_settings_unsaved() {
        use crate::{
            focus::PaneId,
            layout::{ConfigEditor, EditScope, PaneCatalog, parse},
            logs::LogPane,
        };

        let panes = PaneCatalog::new(vec![LogPane::spec("logs", PaneId("logs"))]).unwrap();
        let app = parse("app.myr", "screen Overview [logs]")
            .unwrap()
            .application(&panes)
            .unwrap();
        for rex in [false, true] {
            let (dir, cli) = fixture();
            let destination = dir.path().join("user.myr");
            let recovery = dir.path().join("draft");
            let buffer = app
                .prepare_recoverable_buffer(&destination, EditScope::Application, None, &recovery)
                .unwrap();
            let draft = buffer.path();
            let proposed = "app {startScreen:'Overview'}";
            fs::write(&draft, proposed).unwrap();
            drop(buffer);
            let mut editor = ConfigEditor::with_recovery(&recovery);
            let missing = dir.path().join("missing-editor");
            let setting = shell_words::quote(missing.to_str().unwrap());
            editor
                .open(&app, &destination, EditScope::Application, None, &setting)
                .unwrap();
            let control = Control::new(&editor.take_command().unwrap()).unwrap();
            let cancel = AtomicBool::new(false);
            let pane = target(cli, rex).open(&control, &cancel).unwrap();
            fs::write(control.path.join("go"), "").unwrap();
            let error = editor
                .finish(&app, wait(control, pane, &cancel))
                .unwrap_err();
            assert!(
                !destination.exists(),
                "A missing editor must never submit the recovered draft"
            );
            assert_eq!(fs::read_to_string(&draft).unwrap(), proposed);
            assert!(error.to_string().contains("Draft retained"), "{error}");
            assert!(editor.recovery_path().is_some());
        }
    }

    #[test]
    fn launcher_exit_codes_do_not_authorize_a_final_save() {
        for code in [126, 127] {
            let (dir, cli) = fixture();
            let mut command = test_editor(dir.path(), "sh");
            command.args(["-c", &format!("exit {code}")]);
            let control = Control::new(&command).unwrap();
            let cancel = AtomicBool::new(false);
            let pane = target(cli, false).open(&control, &cancel).unwrap();
            fs::write(control.path.join("go"), "").unwrap();
            let error = wait(control, pane, &cancel).unwrap_err();
            assert!(error.to_string().contains(&code.to_string()));
        }
    }

    #[test]
    fn editors_preserve_arguments_environment_and_nonzero_exit_without_relaunching() {
        for rex in [false, true] {
            let (dir, cli) = fixture();
            let file = dir.path().join("draft ' $(not-a-command).json5");
            let mut command = test_editor(dir.path(), "sh");
            command
                .args([
                    "-c",
                    "printf '%s' \"$1|$EDITOR_TEST_VALUE\" > \"$2\"; exit 7",
                    "editor",
                    "literal $(no) '",
                ])
                .arg(&file)
                .env("EDITOR_TEST_VALUE", "value with spaces");
            let control = Control::new(&command).unwrap();
            let flag = AtomicBool::new(false);
            let pane = target(cli, rex).open(&control, &flag).unwrap();
            assert!(
                !file.exists(),
                "Editor must wait for launch acknowledgement"
            );
            fs::write(control.path.join("go"), "").unwrap();
            let status = wait(control, pane, &flag).unwrap();
            assert_eq!(status.code(), Some(7));
            assert_eq!(
                fs::read_to_string(file).unwrap(),
                "literal $(no) '|value with spaces"
            );
            assert!(dir.path().join("closed").exists());
        }
    }
    #[test]
    fn host_temp_fallback_is_retained_without_changing_the_editor_environment() {
        let (dir, cli) = fixture();
        let host_temp = dir.path().join("host-temp");
        fs::create_dir(&host_temp).unwrap();
        fs::write(
            dir.path().join("required-temp"),
            host_temp.to_str().unwrap(),
        )
        .unwrap();
        let flag = AtomicBool::new(false);
        let mut temp_dir = None;
        multiplexers::locate_zellij(&cli, "test", &mut temp_dir, &flag, || {
            Some(host_temp.clone())
        })
        .unwrap();
        assert_eq!(temp_dir.as_ref(), Some(&host_temp));
        let file = dir.path().join("editor-environment");
        let app_temp = dir.path().join("app-temp");
        fs::create_dir(&app_temp).unwrap();
        let mut command = test_editor(dir.path(), "sh");
        command
            .args(["-c", r#"printf '%s' "$TMPDIR" > "$1""#, "editor"])
            .arg(&file)
            .env("TMPDIR", &app_temp);
        let control = Control::new(&command).unwrap();
        let pane = Target::Zellij {
            cli,
            session: "test".into(),
            origin: 3,
            temp_dir,
        }
        .open(&control, &flag)
        .unwrap();
        fs::write(control.path.join("go"), "").unwrap();
        assert!(wait(control, pane, &flag).unwrap().success());
        let editor_temp = fs::read_to_string(file).unwrap();
        assert_eq!(editor_temp, app_temp.to_str().unwrap());
        assert!(dir.path().join("closed").exists());
        let temps: Vec<Option<PathBuf>> = fs::read_to_string(dir.path().join("temp-dirs"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert!(temps.len() >= 5);
        assert_ne!(temps[0].as_ref(), Some(&host_temp));
        assert!(
            temps[1..]
                .iter()
                .all(|temp| temp.as_ref() == Some(&host_temp))
        );
    }
    #[test]
    fn discovery_does_not_override_working_or_explicit_socket_settings() {
        let (dir, cli) = fixture();
        let flag = AtomicBool::new(false);
        let mut temp_dir = None;
        multiplexers::locate_zellij(&cli, "test", &mut temp_dir, &flag, || {
            panic!("Working discovery must not retry")
        })
        .unwrap();
        assert!(temp_dir.is_none());
        fs::write(dir.path().join("required-temp"), "unreachable").unwrap();
        assert!(multiplexers::locate_zellij(&cli, "test", &mut temp_dir, &flag, || None).is_err());
        assert!(temp_dir.is_none());
        assert!(!dir.path().join("pid").exists());
        assert_eq!(
            fs::read_to_string(dir.path().join("calls"))
                .unwrap()
                .lines()
                .count(),
            2
        );
    }
    #[test]
    fn ambiguous_launch_failure_never_starts_editor_before_suspend_fallback() {
        let (dir, cli) = fixture();
        fs::write(dir.path().join("reject"), "").unwrap();
        let file = dir.path().join("must-not-run");
        let mut command = test_editor(dir.path(), "touch");
        command.arg(&file);
        let control = Control::new(&command).unwrap();
        let flag = AtomicBool::new(false);
        assert!(target(cli, false).open(&control, &flag).is_err());
        assert!(dir.path().join("pid").is_file());
        drop(control);
        thread::sleep(Duration::from_millis(200));
        assert!(!file.exists());
    }
    #[test]
    fn cancellation_closes_only_the_owned_editor_pane() {
        for rex in [false, true] {
            let (dir, cli) = fixture();
            let control = Control::new(test_editor(dir.path(), "sleep").arg("60")).unwrap();
            let flag = AtomicBool::new(false);
            let pane = target(cli, rex).open(&control, &flag).unwrap();
            fs::write(control.path.join("go"), "").unwrap();
            flag.store(true, Ordering::Relaxed);
            assert_eq!(
                wait(control, pane, &flag).unwrap_err().kind(),
                io::ErrorKind::Interrupted
            );
            assert!(dir.path().join("closed").exists());
        }
    }
    #[test]
    fn unknown_probes_keep_the_editor_and_draft_until_the_editor_reports_status() {
        for rex in [false, true] {
            for mode in ["transient", "offline", "malformed"] {
                let (dir, cli) = fixture();
                let root = dir.path();
                fs::write(root.join("probe"), mode).unwrap();
                let draft = root.join("draft");
                let release = root.join("release");
                let mut editor = test_editor(root, "sh");
                editor
                    .args([
                        "-c",
                        r#"printf pending > "$1"
                           while [ ! -f "$2" ]; do [ -d "$3" ] || exit 1; sleep 0.02; done
                           printf corrected > "$1"; exit 7"#,
                        "editor",
                    ])
                    .arg(&draft)
                    .arg(&release)
                    .arg(root);
                let control = Control::new(&editor).unwrap();
                let flag = Arc::new(AtomicBool::new(false));
                let pane = target(cli, rex).open(&control, &flag).unwrap();
                fs::write(control.path.join("go"), "").unwrap();
                let cancel = flag.clone();
                let worker = thread::spawn(move || wait(control, pane, &cancel));
                // Two five-second host calls and a retry interval can outlast ten seconds.
                let probe_deadline = Instant::now() + Duration::from_secs(20);
                let expected = match mode {
                    "transient" => "offline\nrunning\n",
                    "offline" => "offline\noffline\n",
                    _ => "malformed\nmalformed\n",
                };
                let probes = root.join("probes");
                while !worker.is_finished() && Instant::now() < probe_deadline {
                    let log = fs::read_to_string(&probes).unwrap_or_default();
                    if log.starts_with(expected)
                        && fs::read_to_string(&draft).is_ok_and(|text| text == "pending")
                    {
                        break;
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                let pending = fs::read_to_string(&draft).unwrap_or_default();
                let log = fs::read_to_string(&probes).unwrap_or_default();
                let open = !worker.is_finished() && !root.join("closed").exists();
                fs::write(&release, "").unwrap();
                let exit_deadline = Instant::now() + Duration::from_secs(20);
                while !worker.is_finished() && Instant::now() < exit_deadline {
                    thread::sleep(Duration::from_millis(10));
                }
                flag.store(true, Ordering::Relaxed);
                let result = worker.join().unwrap();
                assert!(open && log.starts_with(expected), "rex={rex} {mode}: {log}");
                assert_eq!(pending, "pending");
                assert_eq!(result.unwrap().code(), Some(7));
                assert_eq!(fs::read_to_string(draft).unwrap(), "corrected");
            }
        }
    }
    #[test]
    fn confirmed_exit_without_status_reports_failure_without_closing_again() {
        for rex in [false, true] {
            let (dir, cli) = fixture();
            fs::write(dir.path().join("simulated"), "").unwrap();
            let control = Control::new(&test_editor(dir.path(), "true")).unwrap();
            let flag = AtomicBool::new(false);
            let pane = target(cli, rex).open(&control, &flag).unwrap();
            fs::write(dir.path().join("probe"), "exited").unwrap();
            assert_eq!(pane.probe(&flag), Probe::Exited);
            let error = wait(control, pane, &flag).unwrap_err();
            assert!(error.to_string().contains("before reporting"));
            assert!(!dir.path().join("closed").exists());
        }
    }
    #[test]
    fn cleanup_requires_fresh_ownership_even_after_a_healthy_probe() {
        for rex in [false, true] {
            for mode in ["reused", "offline"] {
                for cancel in [false, true] {
                    let (dir, cli) = fixture();
                    fs::write(dir.path().join("simulated"), "").unwrap();
                    let control = Control::new(&test_editor(dir.path(), "true")).unwrap();
                    let flag = AtomicBool::new(false);
                    let pane = target(cli, rex).open(&control, &flag).unwrap();
                    assert_eq!(pane.probe(&flag), Probe::Running);
                    fs::write(dir.path().join("probe"), mode).unwrap();
                    if cancel {
                        assert_eq!(pane.probe(&flag), Probe::Unknown);
                        flag.store(true, Ordering::Relaxed);
                        let error = wait(control, pane, &flag).unwrap_err();
                        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
                    } else {
                        fs::write(control.path.join("status"), "0\n").unwrap();
                        assert!(wait(control, pane, &flag).unwrap().success());
                    }
                    assert!(!dir.path().join("closed").exists(), "rex={rex} {mode}");
                }
            }
        }
    }
    #[test]
    fn completion_never_mutates_the_original_command_for_suspend() {
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().join("editor cwd");
        fs::create_dir(&cwd).unwrap();
        let mut command = Command::new("echo");
        command
            .arg("a b")
            .env("EDITOR_TEST", "yes")
            .current_dir(&cwd);
        let control = Control::new(&command).unwrap();
        assert_eq!(command.get_program(), "echo");
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["a b"]);
        let (key, value) = command.get_envs().next().unwrap();
        assert_eq!(key, "EDITOR_TEST");
        assert_eq!(value.unwrap(), "yes");
        assert_eq!(command.get_current_dir(), Some(cwd.as_path()));
        assert_eq!(control.cwd, fs::canonicalize(cwd).unwrap());
        assert!(control.cwd.is_absolute());
    }
    #[test]
    #[ignore = "requires an isolated installed multiplexer session and its origin environment"]
    fn installed_multiplexer_runs_and_closes_a_floating_editor() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("edited file");
        let mut command = test_editor(directory.path(), "sh");
        command
            .args(["-c", "printf 'edited' > \"$1\"; sleep 1; exit 7", "editor"])
            .arg(&file);
        let job = Job::start(Request::from_environment(command)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Some(result) = job.poll() {
                match result {
                    Outcome::Finished(result) => assert_eq!(result.unwrap().code(), Some(7)),
                    Outcome::Suspend(_, reason) => panic!("Unexpected fallback: {reason:?}"),
                }
                break;
            }
            assert!(Instant::now() < deadline, "Editor did not complete");
            thread::sleep(Duration::from_millis(30));
        }
        assert_eq!(fs::read_to_string(file).unwrap(), "edited");
    }
}
