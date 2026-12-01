use super::*;
use serde_json::{Value, json};

pub(super) enum Target {
    Zellij {
        cli: PathBuf,
        session: String,
        origin: u64,
        temp_dir: Option<PathBuf>,
    },
    Rex {
        cli: PathBuf,
        session: String,
        origin: String,
    },
}
impl Target {
    pub fn detect(request: &Request, cancel: &AtomicBool) -> io::Result<Option<Self>> {
        let zellij = env::var("ZELLIJ_SESSION_NAME")
            .ok()
            .zip(env::var("ZELLIJ_PANE_ID").ok())
            .and_then(|(session, pane)| {
                pane.trim_start_matches("terminal_")
                    .parse()
                    .ok()
                    .map(|origin| Self::Zellij {
                        cli: request.zellij.clone(),
                        session,
                        origin,
                        temp_dir: None,
                    })
            });
        let rex = env::var("REX_SESSION")
            .ok()
            .zip(env::var("REX_BLOCK").ok())
            .map(|(session, origin)| Self::Rex {
                cli: request.rex.clone(),
                session,
                origin,
            });
        let mode = if request.mode == OpenMode::Auto
            && (zellij.is_some() && rex.is_some() || env::var_os("TMUX").is_some())
        {
            nearest_multiplexer(cancel).unwrap_or(OpenMode::Suspend)
        } else {
            request.mode
        };
        let target = match mode {
            OpenMode::Suspend => return Ok(None),
            OpenMode::Auto => zellij.or(rex),
            OpenMode::Zellij => {
                Some(zellij.ok_or_else(|| io::Error::other("No originating Zellij pane"))?)
            }
            OpenMode::Rex => Some(rex.ok_or_else(|| io::Error::other("No originating Rex pane"))?),
        };
        Ok(target)
    }
    pub fn open(mut self, control: &Control, cancel: &AtomicBool) -> io::Result<Pane> {
        match &mut self {
            Self::Zellij {
                cli,
                session,
                origin,
                temp_dir,
            } => {
                let panes = locate_zellij(cli, session, temp_dir, cancel, || {
                    if env::var_os("ZELLIJ_SOCKET_DIR").is_some() {
                        None
                    } else {
                        host_temp_dir(cancel)
                    }
                })?;
                let tab = panes
                    .as_array()
                    .and_then(|p| p.iter().find(|p| terminal_id(p) == Some(*origin)))
                    .and_then(|p| p["tab_id"].as_u64())
                    .ok_or_else(|| io::Error::other("Originating Zellij pane no longer exists"))?;
                let mut command = zellij(cli, session, temp_dir.as_deref());
                command
                    .args([
                        "run",
                        "--floating",
                        "--close-on-exit",
                        "--name",
                        "editor",
                        "--tab-id",
                    ])
                    .arg(tab.to_string())
                    .arg("--cwd")
                    .arg(&control.cwd)
                    .arg("--")
                    .args(&control.argv)
                    .env("ZELLIJ_PANE_ID", origin.to_string());
                let output = quiet(&mut command, cancel)?;
                let id = output
                    .trim()
                    .strip_prefix("terminal_")
                    .and_then(|id| id.parse::<u64>().ok())
                    .ok_or_else(|| io::Error::other("Zellij did not return the created pane ID"))?;
                Ok(Pane {
                    target: self,
                    id: id.to_string(),
                    control_path: control.path.display().to_string(),
                })
            }
            Self::Rex {
                cli,
                session,
                origin,
            } => {
                let details = rex_api(
                    cli,
                    session,
                    "session.describe_block",
                    json!({"block_id": origin}),
                    cancel,
                )?;
                let identity: Value = serde_json::from_str(&quiet(
                    Command::new(cli.as_path()).args(["--autostart=false", "whoami", "--json"]),
                    cancel,
                )?)
                .map_err(io::Error::other)?;
                if details["block"]["host_id"].as_str().is_none()
                    || details["block"]["host_id"] != identity["host_id"]
                {
                    return Err(io::Error::other(
                        "Rex editor must run on the same host as the edited file",
                    ));
                }
                let window = details["block"]["window_id"]
                    .as_str()
                    .ok_or_else(|| io::Error::other("Originating Rex pane has no window"))?;
                let result = rex_api(
                    cli,
                    session,
                    "session.new_layer",
                    json!({
                        "window_id": window, "bounds": [0.1, 0.1, 0.8, 0.8], "focus": true,
                        "layout": {"block": {"flavor": "com.superlogical.terminal.shell", "label": "editor", "options": {
                            "shell": "none", "command": control.argv, "cwd": control.cwd,
                            "exit": {"on_completion": true, "quick_exit_threshold_ms": 0}
                        }}}
                    }),
                    cancel,
                )?;
                let id = result["block_ids"][0]
                    .as_str()
                    .ok_or_else(|| io::Error::other("Rex did not return the created block ID"))?
                    .to_owned();
                Ok(Pane {
                    target: self,
                    id,
                    control_path: control.path.display().to_string(),
                })
            }
        }
    }
}

pub(super) struct Pane {
    target: Target,
    id: String,
    control_path: String,
}
impl Pane {
    fn owns_zellij(&self, pane: &Value) -> bool {
        pane["pane_command"]
            .as_str()
            .is_some_and(|command| command.contains(&self.control_path))
    }
    pub fn running(&self, cancel: &AtomicBool) -> io::Result<bool> {
        match &self.target {
            Target::Zellij {
                cli,
                session,
                temp_dir,
                ..
            } => {
                let id = self.id.parse::<u64>().map_err(io::Error::other)?;
                Ok(zellij_panes(cli, session, temp_dir.as_deref(), cancel)?
                    .as_array()
                    .is_some_and(|panes| {
                        panes.iter().any(|p| {
                            terminal_id(p) == Some(id) && self.owns_zellij(p) && p["exited"] != true
                        })
                    }))
            }
            Target::Rex { cli, session, .. } => {
                let status = rex_api(
                    cli,
                    session,
                    "com.superlogical.terminal.process",
                    json!({"block_id": self.id, "args": {}}),
                    cancel,
                )?;
                Ok(status["last_exit"].is_null())
            }
        }
    }
}
impl Drop for Pane {
    fn drop(&mut self) {
        let cancel = AtomicBool::new(false);
        match &self.target {
            Target::Zellij {
                cli,
                session,
                temp_dir,
                ..
            } => {
                let owned = zellij_panes(cli, session, temp_dir.as_deref(), &cancel)
                    .ok()
                    .is_some_and(|panes| {
                        panes.as_array().is_some_and(|panes| {
                            panes.iter().any(|pane| {
                                terminal_id(pane).map(|id| id.to_string()).as_deref()
                                    == Some(&self.id)
                                    && self.owns_zellij(pane)
                            })
                        })
                    });
                if !owned {
                    return;
                }
                let _ = quiet(
                    zellij(cli, session, temp_dir.as_deref()).args([
                        "action",
                        "close-pane",
                        "--pane-id",
                        &format!("terminal_{}", self.id),
                    ]),
                    &cancel,
                );
            }
            Target::Rex { cli, session, .. } => {
                // Close only our block: the user may have added other blocks to the layer.
                let _ = rex_api(
                    cli,
                    session,
                    "block.close",
                    json!({"block_id": self.id}),
                    &cancel,
                );
            }
        }
    }
}
fn zellij(cli: &Path, session: &str, temp_dir: Option<&Path>) -> Command {
    let mut command = Command::new(cli);
    command.args(["--session", session]);
    if let Some(path) = temp_dir {
        command.env("TMPDIR", path);
    }
    command
}
fn zellij_panes(
    cli: &Path,
    session: &str,
    temp_dir: Option<&Path>,
    cancel: &AtomicBool,
) -> io::Result<Value> {
    serde_json::from_str(&quiet(
        zellij(cli, session, temp_dir).args(["action", "list-panes", "--json", "--all"]),
        cancel,
    )?)
    .map_err(io::Error::other)
}
// Development shells can replace TMPDIR even though Zellij still uses the host socket directory.
pub(super) fn locate_zellij(
    cli: &Path,
    session: &str,
    temp_dir: &mut Option<PathBuf>,
    cancel: &AtomicBool,
    fallback: impl FnOnce() -> Option<PathBuf>,
) -> io::Result<Value> {
    match zellij_panes(cli, session, temp_dir.as_deref(), cancel) {
        Ok(panes) => Ok(panes),
        Err(error) => {
            if temp_dir.is_some() || cancel.load(Ordering::Relaxed) {
                return Err(error);
            }
            let Some(path) = fallback() else {
                return Err(error);
            };
            if path == env::temp_dir() {
                return Err(error);
            }
            let panes = zellij_panes(cli, session, Some(&path), cancel)?;
            *temp_dir = Some(path);
            Ok(panes)
        }
    }
}
fn host_temp_dir(cancel: &AtomicBool) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        quiet(
            Command::new("/usr/bin/getconf").arg("DARWIN_USER_TEMP_DIR"),
            cancel,
        )
        .ok()
        .map(|path| PathBuf::from(path.trim()))
        .filter(|path| path.is_absolute())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = cancel;
        Some(PathBuf::from("/tmp"))
    }
    #[cfg(not(unix))]
    {
        let _ = cancel;
        None
    }
}
fn terminal_id(pane: &Value) -> Option<u64> {
    (pane["is_plugin"] == false)
        .then(|| pane["id"].as_u64())
        .flatten()
}
fn rex_api(
    cli: &Path,
    session: &str,
    method: &str,
    mut args: Value,
    cancel: &AtomicBool,
) -> io::Result<Value> {
    args["session_id"] = session.into();
    serde_json::from_str(&quiet(
        Command::new(cli).args([
            "--autostart=false",
            "--timeout",
            "4s",
            "api",
            "call",
            method,
            &args.to_string(),
        ]),
        cancel,
    )?)
    .map_err(io::Error::other)
}
fn nearest_multiplexer(cancel: &AtomicBool) -> Option<OpenMode> {
    let output = quiet(
        Command::new("/bin/ps").args(["-eo", "pid=,ppid=,comm="]),
        cancel,
    )
    .ok()?;
    nearest_in_processes(&output, std::process::id())
}
fn nearest_in_processes(output: &str, mut pid: u32) -> Option<OpenMode> {
    let processes: Vec<_> = output
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            Some((
                parts.next()?.parse::<u32>().ok()?,
                parts.next()?.parse::<u32>().ok()?,
                parts.collect::<Vec<_>>().join(" "),
            ))
        })
        .collect();
    for _ in 0..64 {
        let (_, parent, path) = processes.iter().find(|(id, _, _)| *id == pid)?;
        match Path::new(path).file_name()?.to_str()? {
            "zellij" => return Some(OpenMode::Zellij),
            "rex" => return Some(OpenMode::Rex),
            name if name.starts_with("tmux") => return Some(OpenMode::Suspend),
            _ => pid = *parent,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_hosts_choose_the_nearest_process_not_environment_order() {
        let tree = "1 0 /sbin/init\n2 1 /Applications/Rex Beta.app/rex\n3 2 /bin/zellij\n4 3 /bin/sample\n";
        assert_eq!(nearest_in_processes(tree, 4), Some(OpenMode::Zellij));
        assert_eq!(nearest_in_processes(tree, 2), Some(OpenMode::Rex));
        assert_eq!(
            nearest_in_processes("1 0 tmux: server\n2 1 sample", 2),
            Some(OpenMode::Suspend)
        );
        assert_eq!(nearest_in_processes("2 2 sample", 2), None);
    }
}
