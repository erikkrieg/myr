use std::{
    backtrace::Backtrace,
    cell::{Cell, RefCell},
    panic::UnwindSafe,
    sync::Once,
};

thread_local! {
    static BACKGROUND: Cell<bool> = const { Cell::new(false) };
    static PANICS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn install_hook() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if BACKGROUND.get() {
                PANICS.with_borrow_mut(|panics| {
                    if panics.len() < 4 {
                        let mut detail = format!("{info}\n{}", Backtrace::force_capture());
                        if detail.len() > 8192 {
                            let mut end = 8192;
                            while !detail.is_char_boundary(end) {
                                end -= 1;
                            }
                            detail.truncate(end);
                            detail.push_str("\n[truncated]");
                        }
                        panics.push(detail);
                    }
                });
            } else {
                super::restore();
                previous(info);
            }
        }));
    });
}

/// A background result and bounded panic diagnostics, including panics caught by libraries.
/// Hosts own private logging and must not print diagnostics into a running terminal.
pub struct BackgroundOutcome<T> {
    /// The job's return value or the panic payload that escaped the job.
    pub result: std::thread::Result<T>,
    /// Up to four panic reports with backtraces, including panics caught within the job.
    pub panics: Vec<String>,
}

/// Captures a background job without invoking the terminal panic hook.
/// Discard unsafe worker state after an unexpected panic; no rollback is implied.
/// Foreground and unrelated threads retain their hook. Capture is limited to this thread.
pub fn capture_background_unwind<T>(work: impl FnOnce() -> T + UnwindSafe) -> BackgroundOutcome<T> {
    install_hook();
    struct Scope(bool, Vec<String>);
    impl Drop for Scope {
        fn drop(&mut self) {
            BACKGROUND.set(self.0);
            PANICS.set(std::mem::take(&mut self.1));
        }
    }
    let _scope = Scope(BACKGROUND.replace(true), PANICS.take());
    let result = std::panic::catch_unwind(work);
    BackgroundOutcome {
        result,
        panics: PANICS.take(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_panics_are_quiet_but_other_threads_and_foreground_keep_the_hook() {
        const CHILD: &str = "MYR_TEST_BACKGROUND_PANIC";
        if std::env::var_os(CHILD).is_some() {
            std::panic::set_hook(Box::new(|_| eprintln!("UNHANDLED")));
            assert_eq!(capture_background_unwind(|| 7).result.unwrap(), 7);
            assert!(
                capture_background_unwind(|| panic!("private worker details"))
                    .result
                    .is_err()
            );
            let captured = capture_background_unwind(|| {
                assert!(std::panic::catch_unwind(|| panic!("handled by parser")).is_err());
                assert!(
                    capture_background_unwind(|| panic!("nested job"))
                        .result
                        .is_err()
                );
                assert!(std::panic::catch_unwind(|| panic!("still background")).is_err());
                assert!(
                    std::thread::spawn(|| panic!("other thread"))
                        .join()
                        .is_err()
                );
            });
            captured.result.unwrap();
            assert_eq!(captured.panics.len(), 2);
            assert!(captured.panics[0].contains("handled by parser"));
            assert!(captured.panics[0].contains("terminal/panic.rs"));
            assert!(captured.panics[0].contains("background_panics_are_quiet"));
            assert!(captured.panics[1].contains("still background"));
            assert!(std::panic::catch_unwind(|| panic!("foreground")).is_err());
            return;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "terminal::panic::tests::background_panics_are_quiet_but_other_threads_and_foreground_keep_the_hook", "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "UNHANDLED\nUNHANDLED\n"
        );
        assert!(
            !output.stdout.contains(&27),
            "No terminal reset outside a session"
        );
    }
}
