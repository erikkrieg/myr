use anyhow::{Context, Result, bail, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use nix::{
    fcntl::{self, FcntlArg, FdFlag, OFlag},
    libc,
    pty::{Winsize, openpty},
    sys::signal::{Signal, killpg},
    unistd::Pid,
};
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    flag,
};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    os::{fd::AsRawFd, unix::process::CommandExt},
    path::Path,
    process::{Child, Command},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use unicode_width::UnicodeWidthStr;

const STEP: Duration = Duration::from_millis(5);
// The background demo includes a deliberately slow 10-second request.
const TIMEOUT: Duration = Duration::from_secs(12);
const MAX_BYTES: usize = 16 * 1024 * 1024;
static STOP: OnceLock<Arc<AtomicBool>> = OnceLock::new();

fn cancellation() -> &'static AtomicBool {
    STOP.get_or_init(|| {
        let flag = Arc::new(AtomicBool::new(false));
        for signal in [SIGINT, SIGTERM, SIGHUP] {
            flag::register(signal, flag.clone()).expect("install signal handler");
        }
        flag
    })
}

fn size(cols: u16, rows: u16) -> Winsize {
    Winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    }
}

pub fn command(path: impl AsRef<Path>) -> Command {
    // Darwin revokes the slave when the session leader exits. Check the
    // terminal inside the same session while it is still valid.
    let mut cmd = Command::new("sh");
    cmd.args([
        "-ec",
        r#"
before=$(stty -g)
"$@"
after=$(stty -g)
if [ "$before" != "$after" ]; then
    echo "terminal settings were not restored" >&2
    exit 1
fi
"#,
        "myr-checks",
    ])
    .arg(path.as_ref());
    cmd.env_clear().env("TERM", "xterm-256color");
    for name in [
        "PATH",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "TERMINFO",
        "TERMINFO_DIRS",
    ] {
        if let Some(value) = env::var_os(name) {
            cmd.env(name, value);
        }
    }
    cmd
}

pub enum Mouse {
    Disabled,
    Click,
    ClickWithFocus,
    Drag,
    Editor,
}

#[derive(Default)]
struct TerminalState {
    replies: Vec<u8>,
    in_frame: bool,
}

impl vt100::Callbacks for TerminalState {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        prefix: Option<u8>,
        _: Option<u8>,
        params: &[&[u16]],
        op: char,
    ) {
        match (prefix, params, op) {
            (None, [[6]], 'n') => {
                let (row, col) = screen.cursor_position();
                write!(self.replies, "\x1b[{};{}R", row + 1, col + 1).unwrap();
            }
            (Some(b'?'), [[2026]], 'h') => self.in_frame = true,
            (Some(b'?'), [[2026]], 'l') => self.in_frame = false,
            _ => {}
        }
    }
}

pub struct Session {
    child: Child,
    master: Option<File>,
    slave: File,
    parser: vt100::Parser<TerminalState>,
    pub raw: Vec<u8>,
    deadline: Instant,
    _home: TempDir,
}

impl Session {
    pub fn start(cmd: &mut Command, cols: u16, rows: u16) -> Result<Self> {
        ensure!(!cancellation().load(Ordering::Relaxed), "interrupted");
        let home = tempfile::tempdir()?;
        let pty = openpty(Some(&size(cols, rows)), None)?;
        for fd in [&pty.master, &pty.slave] {
            fcntl::fcntl(fd, FcntlArg::F_SETFD(FdFlag::FD_CLOEXEC))?;
        }
        fcntl::fcntl(&pty.master, FcntlArg::F_SETFL(OFlag::O_NONBLOCK))?;
        let slave = File::from(pty.slave);
        cmd.current_dir(home.path())
            .env("HOME", home.path())
            .env("TMPDIR", home.path())
            .stdin(slave.try_clone()?)
            .stdout(slave.try_clone()?)
            .stderr(slave.try_clone()?);
        // SAFETY: after fork only set up the new session and its controlling
        // terminal. Command has already duplicated the open slave onto stdin.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = cmd
            .spawn()
            .with_context(|| format!("launch {:?}", cmd.get_program()))?;
        Ok(Self {
            child,
            master: Some(File::from(pty.master)),
            slave,
            parser: vt100::Parser::new_with_callbacks(rows, cols, 0, TerminalState::default()),
            raw: Vec::new(),
            deadline: Instant::now() + Duration::from_secs(120),
            _home: home,
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }
    pub fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }
    pub fn text(&self) -> String {
        self.screen().contents()
    }
    pub fn find(&self, needle: &str) -> Result<(u16, u16)> {
        let screen = self.screen();
        for (y, row) in screen.rows(0, screen.size().1).enumerate() {
            if let Some((before, _)) = row.split_once(needle) {
                return Ok((before.width() as u16, y as u16));
            }
        }
        bail!("Missing {needle:?}\n{}", self.text())
    }
    pub fn cell(&self, label: &str) -> Result<&vt100::Cell> {
        let (x, y) = self.find(label)?;
        self.screen().cell(y, x).context("outside terminal")
    }
    pub fn click(&mut self, label: &str) -> Result<()> {
        let (x, y) = self.find(label)?;
        let (x, y) = (x + 1, y + 1);
        self.send(&format!("\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m"))
    }

    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<()> {
        // SAFETY: the slave remains open and TIOCSWINSZ reads one winsize.
        if unsafe { libc::ioctl(self.slave.as_raw_fd(), libc::TIOCSWINSZ, &size(cols, rows)) } == -1
        {
            return Err(io::Error::last_os_error().into());
        }
        self.parser.screen_mut().set_size(rows, cols);
        Ok(())
    }

    fn pump(&mut self) -> Result<bool> {
        ensure!(!cancellation().load(Ordering::Relaxed), "interrupted");
        ensure!(
            Instant::now() < self.deadline,
            "terminal session exceeded 120s"
        );
        let mut bytes = [0; 32768];
        let count = match self.master.as_mut().unwrap().read(&mut bytes) {
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                0
            }
            Err(e) if e.raw_os_error() == Some(libc::EIO) => 0,
            Err(e) => return Err(e.into()),
        };
        if count == 0 {
            return Ok(false);
        }
        ensure!(
            self.raw.len() + count <= MAX_BYTES,
            "excess terminal output"
        );
        self.raw.extend_from_slice(&bytes[..count]);
        self.parser.process(&bytes[..count]);
        let replies = &mut self.parser.callbacks_mut().replies;
        self.master.as_mut().unwrap().write_all(replies)?;
        replies.clear();
        Ok(true)
    }

    pub fn drain(&mut self, period: Duration) -> Result<()> {
        let until = Instant::now() + period;
        while Instant::now() < until || self.parser.callbacks().in_frame {
            ensure!(
                Instant::now() < until + TIMEOUT,
                "incomplete terminal frame"
            );
            if !self.pump()? {
                thread::sleep(STEP);
            }
        }
        Ok(())
    }

    pub fn wait_for(&mut self, description: &str, condition: impl Fn(&Self) -> bool) -> Result<()> {
        let until = Instant::now() + TIMEOUT;
        loop {
            // A partial synchronized update can contain both old and new click targets.
            if !self.parser.callbacks().in_frame && condition(self) {
                return Ok(());
            }
            if Instant::now() >= until {
                break;
            }
            if !self.pump()? {
                if self.child.try_wait()?.is_some() {
                    break;
                }
                thread::sleep(STEP);
            }
        }
        bail!("Expected {description}\n{}", self.text())
    }
    pub fn wait(&mut self, label: &str) -> Result<()> {
        self.wait_for(label, |ui| ui.text().contains(label))
    }
    pub fn absent(&mut self, label: &str) -> Result<()> {
        self.wait_for(&format!("{label:?} to disappear"), |ui| {
            !ui.text().contains(label)
        })
    }

    pub fn send(&mut self, keys: &str) -> Result<()> {
        let until = Instant::now() + Duration::from_secs(1);
        let mut pending = keys.as_bytes();
        while !pending.is_empty() {
            ensure!(Instant::now() < until, "stalled sending terminal input");
            match self.master.as_mut().unwrap().write(pending) {
                Ok(n) => pending = &pending[n..],
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    self.pump()?;
                    thread::sleep(STEP);
                }
                Err(e) => return Err(e.into()),
            }
        }
        // A lone Escape must outlive the input decoder's ambiguity window.
        self.drain(Duration::from_millis(if keys.ends_with('\x1b') {
            100
        } else {
            35
        }))
    }
    pub fn step(&mut self, keys: &str, label: &str) -> Result<()> {
        self.send(keys)?;
        self.wait(label)
    }

    pub fn copy(&mut self, expected: &str) -> Result<()> {
        self.copy_with("y", expected)
    }

    pub fn copy_with(&mut self, keys: &str, expected: &str) -> Result<()> {
        let start = self.raw.len();
        self.send(keys)?;
        let sequence = format!("\x1b]52;c;{}", STANDARD.encode(expected));
        self.wait_for("OSC 52 copy", |ui| {
            String::from_utf8_lossy(&ui.raw[start..]).contains(&sequence)
        })?;
        // The copy highlight lasts 120 ms. Inspect focus after the normal
        // frame returns, as a user would after the flash.
        self.drain(Duration::from_millis(150))?;
        let data = String::from_utf8_lossy(&self.raw[start..]);
        ensure!(
            data.matches("\x1b]52;c;").count() == 1
                && ["\x07", "\x1b\\"]
                    .iter()
                    .any(|end| data.contains(&format!("{sequence}{end}"))),
            "unexpected clipboard write"
        );
        Ok(())
    }

    pub fn quit(&mut self, keys: &str, mouse: Mouse) -> Result<()> {
        self.send(keys)?;
        let until = Instant::now() + TIMEOUT;
        let status = loop {
            if let Some(status) = self.child.try_wait()? {
                break status;
            }
            ensure!(Instant::now() < until, "quit timed out\n{}", self.text());
            if !self.pump()? {
                thread::sleep(STEP)
            }
        };
        while self.pump()? {}
        ensure!(status.success(), "exit {status}\n{}", self.text());

        if matches!(mouse, Mouse::Editor) {
            return Ok(());
        }
        let raw = String::from_utf8_lossy(&self.raw);
        for mode in [9, 1000, 1001, 1002, 1003, 1004, 1006] {
            let enabled = match mouse {
                Mouse::Disabled | Mouse::Editor => false,
                Mouse::Click => matches!(mode, 1000 | 1006),
                Mouse::ClickWithFocus => matches!(mode, 1000 | 1004 | 1006),
                Mouse::Drag => matches!(mode, 1002 | 1004 | 1006),
            };
            let start = raw.rfind(&format!("\x1b[?{mode}h"));
            let end = raw.rfind(&format!("\x1b[?{mode}l"));
            ensure!(
                start.is_some() == enabled && (!enabled || end > start),
                "unexpected terminal mode {mode}"
            );
        }
        for code in ["?1007s", "?1007l", "?1007r"] {
            ensure!(
                raw.contains(&format!("\x1b[{code}")),
                "missing alternate scroll state {code}"
            );
        }
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            // setsid gives this child its own group. Signal before wait so a
            // subsequent process cannot reuse the leader's PID during cleanup.
            let _ = killpg(Pid::from_raw(self.pid() as i32), Signal::SIGKILL);
            let _ = self.child.kill();
            // Darwin can block session teardown until the master closes when
            // an assertion interrupted a frame with output still queued.
            drop(self.master.take());
            let deadline = Instant::now() + Duration::from_secs(2);
            while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < deadline {
                thread::sleep(STEP);
            }
        }
    }
}

#[test]
fn synchronized_updates_can_span_reads_and_request_a_cursor_position() {
    let mut parser = vt100::Parser::new_with_callbacks(3, 20, 0, TerminalState::default());
    parser.process(b"\x1b[?202");
    parser.process(b"6hnew label\x1b[6n");
    assert!(parser.callbacks().in_frame);
    assert_eq!(parser.callbacks().replies, b"\x1b[1;10R");
    parser.process(b"\r\nnew child\x1b[?2026");
    assert!(parser.callbacks().in_frame);
    parser.process(b"l");
    assert!(!parser.callbacks().in_frame);
    assert_eq!(parser.screen().contents(), "new label\nnew child");
}
