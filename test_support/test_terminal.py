import os
from contextlib import suppress
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

from test_support.terminal import Session, SUPERVISOR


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


def kill_group(pid):
    try:
        os.killpg(pid, signal.SIGKILL)
    except ProcessLookupError:
        pass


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
                kill_group(session.process.pid)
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
