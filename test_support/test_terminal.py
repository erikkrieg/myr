import json
import os
from contextlib import suppress
from pathlib import Path
from types import SimpleNamespace
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import Mock, call, patch

from test_support.gate import ROOT, run_driver
from test_support.terminal import Session, SUPERVISOR, signal_group


class TerminalCancellation(unittest.TestCase):
    def test_termination_releases_the_child_and_disposable_home(self):
        driver = """
import json, signal, sys
from contextlib import closing
from test_support.terminal import Session
signal.signal(signal.SIGTERM, signal.SIG_DFL)
with closing(Session(binary=sys.executable, args=("-I", "-B", "-c",
        "import time; print('NORMAL', flush=True); time.sleep(5)"))) as ui:
    ui.wait("NORMAL")
    print(json.dumps([ui.process.pid, ui._home.name]), flush=True)
    signal.raise_signal(signal.SIGTERM)
"""
        run = subprocess.run(
            [sys.executable, "-B", "-c", driver], cwd=ROOT,
            capture_output=True, text=True, timeout=12,
        )
        self.assertEqual(run.returncode, 128 + signal.SIGTERM, run.stderr[-1024:])
        pid, home = json.loads(run.stdout)
        self.assertFalse(Path(home).exists())
        deadline = time.monotonic() + 2
        while time.monotonic() < deadline:
            try:
                os.killpg(pid, 0)
            except ProcessLookupError:
                break
            time.sleep(0.01)
        else:
            self.fail("The terminal process group survived cancellation")

    def test_termination_during_startup_waits_until_the_driver_can_be_reaped(self):
        with patch("test_support.gate.subprocess.Popen") as spawn:
            original = signal.getsignal(signal.SIGTERM)
            self.addCleanup(signal.signal, signal.SIGTERM, original)
            signal.signal(signal.SIGTERM, signal.SIG_DFL)
            worker = Mock()

            def start():
                request = signal.getsignal(signal.SIGTERM)
                self.assertTrue(callable(request))
                request(signal.SIGTERM, None)
                return worker

            spawn.return_value.__enter__.side_effect = start
            with self.assertRaises(SystemExit) as caught:
                run_driver(["fixture.py"])
            self.assertEqual(caught.exception.code, 128 + signal.SIGTERM)
            worker.terminate.assert_called_once()
            worker.wait.assert_called_once_with(timeout=8)
            self.assertEqual(signal.getsignal(signal.SIGTERM), signal.SIG_DFL)

    def test_driver_cancels_the_worker_and_preserves_the_callers_policy(self):
        original = signal.getsignal(signal.SIGTERM)
        self.addCleanup(signal.signal, signal.SIGTERM, original)
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        with patch("test_support.gate.subprocess.Popen") as spawn:
            worker = spawn.return_value.__enter__.return_value
            worker.wait.side_effect = [KeyboardInterrupt, 0]
            with self.assertRaises(KeyboardInterrupt):
                run_driver(["fixture.py"])
            self.assertTrue(spawn.call_args.kwargs["start_new_session"])
            worker.terminate.assert_called_once()
            self.assertEqual(worker.wait.call_count, 2)
        self.assertEqual(signal.getsignal(signal.SIGTERM), signal.SIG_IGN)


class TerminalReaping(unittest.TestCase):
    def setUp(self):
        system = patch("test_support.terminal.os")
        self.addCleanup(system.stop)
        self.system = system.start()
        self.system.getpgid.side_effect = ProcessLookupError
        self.process = Mock(pid=123, returncode=None)
        self.process.poll.return_value = 0

    def close_during_assertion(self):
        ui = Session.__new__(Session)
        ui.process = self.process
        ui.master, ui.slave = 101, 102
        ui.binary = Path("synthetic")
        ui.text = Mock(return_value="last frame")
        ui._closed = False
        ui._measurement = None
        ui.raw = b""
        ui._termination = Mock()
        ui._home = Mock()
        failure = AssertionError("missing row")
        with patch("sys.stderr"), self.assertRaises(AssertionError) as raised:
            try:
                raise failure
            finally:
                ui.close()
        self.assertIs(raised.exception, failure)
        ui._home.cleanup.assert_called_once()
        return failure

    def test_exited_leader_is_reaped_before_empty_group_check(self):
        def group(pid, sig):
            if not self.process.poll.called:
                raise PermissionError
            raise ProcessLookupError

        self.system.killpg.side_effect = group
        with patch("sys.platform", "darwin"), patch("time.sleep"):
            failure = self.close_during_assertion()
        self.assertIsNone(failure.__cause__)
        self.system.killpg.assert_called_once_with(123, 0)
        self.process.wait.assert_called_once()

    def test_darwin_reaps_exit_between_signal_attempts(self):
        self.process.poll.side_effect = [None, 0]
        self.system.killpg.side_effect = [PermissionError, ProcessLookupError]
        with patch("sys.platform", "darwin"), patch("time.sleep"):
            signal_group(self.process, signal.SIGKILL)
        self.assertEqual(self.system.killpg.call_args_list, [call(123, signal.SIGKILL), call(123, 0)])

    def test_reaped_leader_with_surviving_group_still_signals_descendants(self):
        with patch("sys.platform", "linux"):
            failure = self.close_during_assertion()
        self.assertIsNone(failure.__cause__)
        self.assertEqual(self.system.killpg.call_args_list, [
            call(123, 0), call(123, signal.SIGTERM), call(123, 0), call(123, signal.SIGKILL),
        ])

    def test_reused_leader_pid_is_never_signalled(self):
        self.system.getpgid.side_effect = None
        self.system.getpgid.return_value = 123
        signal_group(self.process, signal.SIGKILL)
        self.system.killpg.assert_not_called()

    def test_real_permission_failure_remains_visible_during_assertion(self):
        self.system.killpg.side_effect = PermissionError("group inaccessible")
        with patch("sys.platform", "darwin"), patch("time.sleep"):
            failure = self.close_during_assertion()
        self.assertIsInstance(failure.__cause__, PermissionError)

    def test_linux_permission_denied_is_not_retried(self):
        self.process.poll.return_value = None
        self.system.killpg.side_effect = PermissionError
        with patch("sys.platform", "linux"), self.assertRaises(PermissionError):
            signal_group(self.process, signal.SIGKILL)
        self.system.killpg.assert_called_once_with(123, signal.SIGKILL)


class TerminalAssertions(unittest.TestCase):
    def test_darwin_cleanup_tolerates_only_a_transient_race(self):
        process = Mock(pid=123)
        process.poll.return_value = None
        with patch("sys.platform", "darwin"), patch("time.sleep"), patch("os.killpg") as send:
            send.side_effect = [PermissionError(), ProcessLookupError()]
            signal_group(process, signal.SIGKILL)
            self.assertEqual(send.call_count, 2)
            send.side_effect = PermissionError()
            with self.assertRaises(PermissionError):
                signal_group(process, signal.SIGKILL)

    def setUp(self):
        self.ui = Session.__new__(Session)
        self.ui.binary = Path("synthetic")

    def test_first_frame_in_a_combined_read_preserves_the_prior_display(self):
        self.ui.width, self.ui.height, self.ui.plain = 20, 3, False
        self.ui.raw = bytearray(b"\x1b[?2026hTable\x1b[?2026l")
        start = len(self.ui.raw)
        self.ui.raw.extend(b"\x1b[?2026h\x1b[2;1H\x1b[48;2;43;39;63mBirch\x1b[?2026l")
        self.ui.raw.extend(b"\x1b[?2026h\x1b[1;1HDetail\x1b[?2026l")
        frame = self.ui.first_frame_after(start)
        self.assertEqual(frame.display[0].strip(), "Table")
        self.ui.table_cell("Birch", focused=True, screen=frame)
        with self.assertRaisesRegex(AssertionError, "Missing synchronized frame"):
            self.ui.first_frame_after(len(self.ui.raw))

    def test_monochrome_focus_requires_cursor_not_just_reversed_mark(self):
        self.ui.plain = True
        cell = SimpleNamespace(reverse=True, dim=True, bg="default", fg="default")
        self.ui.screen = SimpleNamespace(display=["│ Row", "▐ Row"], buffer=[{2: cell}, {2: cell}])
        self.assertTrue(self.ui.table_cell("Row", focused=True).dim)
        self.ui.screen.display.pop()
        with self.assertRaises(AssertionError):
            self.ui.table_cell("Row", focused=True)
        self.assertTrue(self.ui.table_cell("Row", focused=True, bordered=False).dim)
        self.ui.screen.display[0] = "▐ Row"
        cell.reverse = False
        with self.assertRaises(AssertionError):
            self.ui.table_cell("Row", focused=True)

    def test_color_focus_and_mark_still_require_their_styles(self):
        self.ui.plain = False
        cell = SimpleNamespace(reverse=True, bg="default", fg="default")
        self.ui.screen = SimpleNamespace(display=["▐ Row"], buffer=[{2: cell}])
        with self.assertRaises(AssertionError):
            self.ui.table_cell("Row", focused=True)
        cell.bg = "2b273f"
        with self.assertRaises(AssertionError):
            self.ui.table_cell("Row", focused=True, marked=True)
        cell.fg = "magenta"
        self.assertIs(self.ui.table_cell("Row", focused=True, marked=True), cell)

    def test_deadline_and_output_limit_fail_before_decode(self):
        self.ui.master = 9
        self.ui._started = time.monotonic() - 1000
        with self.assertRaises(TimeoutError):
            self.ui.pump()
        self.ui._started = time.monotonic()
        self.ui.raw = bytearray(b"abc")
        with patch("test_support.terminal.MAX_OUTPUT", 3), patch("select.select", return_value=([9], [], [])), \
                patch("os.read", return_value=b"d"), self.assertRaisesRegex(AssertionError, "3 bytes"):
            self.ui.pump()
        self.assertEqual(self.ui.raw, b"abc")

    def test_quit_requires_restoration_after_successful_exit(self):
        self.ui.process = Mock(returncode=0)
        self.ui.send = self.ui.settle = Mock()
        self.ui.mouse = False
        self.ui.raw = b"\x1b[?1000l\x1b[?1006l\x1b[?1007s\x1b[?1007l\x1b[?1007rTERMINAL_RESTORED=0"
        with self.assertRaises(AssertionError):
            self.ui.quit()
        self.ui.raw = self.ui.raw[:-1] + b"1"
        self.ui.quit()

    def test_spawn_failure_closes_descriptors_and_removes_home(self):
        with patch("test_support.terminal.Screen"), patch("pyte.Stream"), \
                patch("pty.openpty", return_value=(101, 102)), \
                patch("fcntl.ioctl"), patch("subprocess.Popen", side_effect=OSError("spawn")), \
                patch("test_support.terminal.os") as system:
            with self.assertRaisesRegex(OSError, "spawn"):
                self.ui.__init__(sys.executable)
        system.close.assert_any_call(101)
        system.close.assert_any_call(102)
        self.assertFalse(Path(self.ui._home.name).exists())


CHILD = """
import os, signal, sys, time
from pathlib import Path
signal.signal(signal.SIGTERM, signal.SIG_IGN)
signal.signal(signal.SIGHUP, signal.SIG_IGN)
pid_file = Path(sys.argv[1])
pending = pid_file.with_suffix(".tmp")
pending.write_text(str(os.getpid()))
pending.replace(pid_file)
while True:
    try:
        if sys.argv[2] == 'flood':
            os.write(1, b'x' * 65536)
        else:
            time.sleep(0.01)
    except OSError:
        time.sleep(0.01)
"""


def running(pid):
    result = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True)
    return result.returncode == 0 and not result.stdout.strip().startswith("Z")


class TerminalCleanupTests(unittest.TestCase):
    def check_cleanup(self, supervisor, parent_exited):
        with tempfile.TemporaryDirectory() as directory, patch("test_support.terminal.SUPERVISOR", supervisor):
            pid_file = Path(directory) / "child.pid"
            session = Session(sys.executable, args=["-c", CHILD, str(pid_file), "idle" if parent_exited else "flood"], mouse=False)
            try:
                until = time.monotonic() + 5
                while not pid_file.exists() and time.monotonic() < until:
                    time.sleep(0.01)
                self.assertTrue(pid_file.exists(), "Synthetic child did not start")
                child = int(pid_file.read_text())
                self.assertEqual(os.getpgid(child), session.process.pid)
                if parent_exited:
                    session.process.wait(3)
                session.close()
                self.assertIsNotNone(session.process.poll())
                until = time.monotonic() + 3
                while running(child) and time.monotonic() < until:
                    time.sleep(0.01)
                self.assertFalse(running(child), "Terminal cleanup left its child running")
                for fd in (session.master, session.slave):
                    with self.assertRaises(OSError):
                        os.fstat(fd)
                session.close()
            finally:
                signal_group(session.process, signal.SIGKILL)
                for fd in (session.master, session.slave):
                    with suppress(OSError):
                        os.close(fd)
                session.process.wait(3)

    def test_close_stops_blocked_child_that_ignores_termination(self):
        self.check_cleanup(SUPERVISOR, False)

    def test_close_stops_child_after_supervisor_has_exited(self):
        supervisor = """
import subprocess, sys, time
from pathlib import Path
subprocess.Popen(sys.argv[1:])
while not Path(sys.argv[-2]).exists():
    time.sleep(0.01)
"""
        self.check_cleanup(supervisor, True)


if __name__ == "__main__":
    unittest.main()
