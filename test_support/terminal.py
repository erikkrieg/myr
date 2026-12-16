"""PTY lifecycle, terminal decoding, assertions and optional synthetic captures."""
import codecs
from collections import namedtuple
import fcntl
import os
from pathlib import Path
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time

import pyte
from test_support.gate import Termination, executable
from test_support.timing import current_measurement

MAX_OUTPUT = 16 * 1024 * 1024
SESSION_SECONDS = 120

StyledChar = namedtuple("StyledChar", [*pyte.screens.Char._fields, "dim"])


class Screen(pyte.Screen):
    @property
    def default_char(self):
        return StyledChar(**super().default_char._asdict(), dim=False)

    def set_margins(self, *params, private=False):
        if not private:
            super().set_margins(*params)

    def select_graphic_rendition(self, *attrs):
        if not hasattr(self.cursor.attrs, "dim"):
            self.cursor.attrs = StyledChar(**self.cursor.attrs._asdict(), dim=False)
        dim = self.cursor.attrs.dim
        normalized = []
        i = 0
        while i < len(attrs):
            attr = attrs[i]
            if attr in (38, 48) and i + 1 < len(attrs):
                size = 3 if attrs[i+1] == 5 else 5
                sequence = attrs[i:i+size]
                if len(sequence) == 3 and sequence[1] == 5 and 0 <= sequence[2] < 16:
                    index = sequence[2]
                    normalized.append((30 if attr == 38 else 40) + index + (52 if index >= 8 else 0))
                else:
                    normalized.extend(sequence)
                i += size
                continue
            if attr in (0, 22):
                dim = False
            elif attr == 2:
                dim = True
            normalized.append(attr)
            i += 1
        super().select_graphic_rendition(*normalized)
        self.cursor.attrs = self.cursor.attrs._replace(dim=dim if attrs else False)


SUPERVISOR = """
import subprocess,sys,termios
before=termios.tcgetattr(0)
result=subprocess.run(sys.argv[1:])
print('TERMINAL_RESTORED='+str(int(termios.tcgetattr(0)==before)),flush=True)
sys.exit(result.returncode)
"""


def _owns_group(process):
    # Darwin can report EPERM while our exited leader is still a zombie.
    if process.poll() is None:
        return True
    # Surviving descendants keep the group ID reserved. A new process at
    # the reaped leader's PID means the original group is gone.
    try:
        os.getpgid(process.pid)
    except ProcessLookupError:
        os.killpg(process.pid, 0)
        return True
    return False


def signal_group(process, sig):
    for delay in (0.01, 0.04, None):
        try:
            if not _owns_group(process):
                return False
            os.killpg(process.pid, sig)
            return True
        except ProcessLookupError:
            return False
        except PermissionError:
            if delay is None or sys.platform != "darwin":
                raise
            time.sleep(delay)


class Session:
    def __init__(self, binary, width=120, args=(), env_overrides=None, mouse=True, height=34):
        self.binary = executable(binary)
        self._started = time.monotonic()
        self._measurement = current_measurement.get()
        self._closed = False
        self.process = None
        self.master = self.slave = None
        self.width, self.height = width, height
        self.mouse = mouse
        self.screen = Screen(width, self.height)
        self.screen.write_process_input = lambda data: self._write(data)
        self.stream = pyte.Stream(self.screen)
        self.decoder = codecs.getincrementaldecoder("utf-8")("replace")
        self.raw = bytearray()
        self._home = tempfile.TemporaryDirectory(prefix="myr-pty-")
        self._termination = Termination()
        try:
            self.master, self.slave = pty.openpty()
            os.set_blocking(self.master, False)
            fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))
            self._start(args, env_overrides)
            self._termination.activate()
        except BaseException:
            self.close()
            raise

    def _start(self, args, env_overrides):
        def child_terminal():
            os.setsid()
            fcntl.ioctl(self.slave, termios.TIOCSCTTY, 0)

        home = self._home.name
        env = {k: os.environ[k] for k in ("PATH", "LANG", "LC_ALL", "LC_CTYPE", "TERMINFO", "TERMINFO_DIRS") if k in os.environ}
        env.update(TERM="xterm-256color", HOME=home, TMPDIR=home, PYTHONDONTWRITEBYTECODE="1")
        for name, value in (env_overrides or {}).items():
            if value is None:
                env.pop(name, None)
            else:
                env[name] = value
        self.plain = "--no-color" in args or "NO_COLOR" in env
        self.process = subprocess.Popen(
            [sys.executable, "-I", "-B", "-c", SUPERVISOR, str(self.binary), *args],
            stdin=self.slave, stdout=self.slave, stderr=self.slave,
            cwd=home, env=env, preexec_fn=child_terminal,
        )

    def _write(self, keys):
        data = keys.encode()
        while data:
            if not select.select([], [self.master], [], 1)[1]:
                raise TimeoutError(f"Terminal input stalled: {self.binary}")
            data = data[os.write(self.master, data):]

    def pump(self, timeout=0.05):
        if time.monotonic() - self._started > SESSION_SECONDS:
            raise TimeoutError(f"Terminal exceeded {SESSION_SECONDS}s: {self.binary}")
        if select.select([self.master], [], [], timeout)[0]:
            data = os.read(self.master, 65536)
            if len(self.raw) + len(data) > MAX_OUTPUT:
                raise AssertionError(f"Terminal exceeded {MAX_OUTPUT} bytes: {self.binary}")
            self.raw.extend(data)
            self.stream.feed(self.decoder.decode(data))

    def settle(self, seconds=0.15):
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            self.pump()

    def text(self):
        return "\n".join(self.screen.display)

    def first_frame_after(self, offset):
        # One PTY read can contain both a transient frame and its replacement.
        end = self.raw.find(b"\x1b[?2026l", offset)
        if end < 0:
            raise AssertionError("Missing synchronized frame")
        screen = Screen(self.width, self.height)
        pyte.Stream(screen).feed(self.raw[:end].decode("utf-8", "replace"))
        return screen

    def table_cell(self, text, *, focused=False, marked=False, bordered=True, screen=None):
        screen = self.screen if screen is None else screen
        for y, line in enumerate(screen.display):
            if text not in line:
                continue
            x = line.index(text)
            cell = screen.buffer[y][x]
            if self.plain:
                # Marks also use reverse video. Only the cursor has a border marker.
                if (focused or marked) and not cell.reverse:
                    continue
                if focused and bordered and "▐" not in line[:x]:
                    continue
            else:
                if focused and cell.bg not in ("brightwhite", "2b273f"):
                    continue
                if marked and cell.fg != "magenta":
                    continue
            return cell
        raise AssertionError(f"Missing styled table row {text!r}:\n" + "\n".join(screen.display))

    def wait(self, text, seconds=5):
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            self.pump()
            if text in self.text():
                return
            if self.process.poll() is not None:
                break
        raise AssertionError(f"Missing {text!r}:\n{self.text()}")


    def send(self, keys):
        self._write(keys)
        self.settle()

    def screenshot(self, directory, name, *, scale=1):
        if directory is None:
            return
        self.settle()
        from test_support.capture import render_png
        directory.mkdir(parents=True, exist_ok=True)
        (directory / f"{name}.txt").write_text(self.text())
        render_png(self.screen, directory / f"{name}.png", scale=scale)

    def close(self):
        if self._closed:
            return
        self._closed = True
        self._termination.defer()
        failure = sys.exc_info()[1]
        try:
            # A full PTY output buffer can block process exit even after SIGKILL.
            for fd in (self.master, self.slave):
                if fd is not None:
                    os.close(fd)
            if self.process is not None:
                sent_term = signal_group(self.process, signal.SIGTERM)
                try:
                    self.process.wait(3)
                except subprocess.TimeoutExpired:
                    signal_group(self.process, signal.SIGKILL)
                    self.process.wait(3)
                finally:
                    if sent_term:
                        signal_group(self.process, signal.SIGKILL)
        except PermissionError as error:
            if failure is not None:
                raise failure from error
            raise
        finally:
            try:
                self._home.cleanup()
            finally:
                self._termination.close()
            if self._measurement is not None:
                self._measurement.sessions.append((self._started, time.monotonic()))
            if self.process is not None and sys.exc_info()[0] is not None:
                print(f"Last screen for {self.binary} ({len(self.raw)} bytes)\n{self.text()[-8192:]}", file=sys.stderr)

    def quit(self, keys="\x03"):
        self.send(keys)
        until = time.monotonic()+3
        while time.monotonic()<until and self.process.poll() is None:
            self.pump()
        self.settle()
        assert self.process.returncode == 0
        assert b"TERMINAL_RESTORED=1" in self.raw
        assert not re.search(rb"\x1b\[\?(?:9|1001|1002|1003)h", self.raw)
        for mode in (1000, 1006):
            enable = f"\x1b[?{mode}h".encode()
            disable = f"\x1b[?{mode}l".encode()
            assert (enable in self.raw) == self.mouse
            assert self.raw.rfind(disable) > self.raw.rfind(enable)
        assert all(mode in self.raw for mode in (b"\x1b[?1007s", b"\x1b[?1007l", b"\x1b[?1007r"))
