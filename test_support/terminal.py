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
import termios
import time

import pyte
from test_support.timing import current_measurement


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


class Session:
    def __init__(self, binary, width=120, args=(), env_overrides=None, mouse=True, height=34):
        self._started = time.monotonic()
        self._measurement = current_measurement.get()
        self._closed = False
        self.master, self.slave = pty.openpty()
        self.width, self.height = width, height
        self.mouse = mouse
        self.screen = Screen(width, self.height)
        self.screen.write_process_input = lambda data: os.write(self.master, data.encode())
        self.stream = pyte.Stream(self.screen)
        self.decoder = codecs.getincrementaldecoder("utf-8")("replace")
        self.raw = b""
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", self.height, width, 0, 0))

        def child_terminal():
            os.setsid()
            fcntl.ioctl(self.slave, termios.TIOCSCTTY, 0)

        env = dict(os.environ, TERM="xterm-256color")
        env.pop("NO_COLOR", None)
        for name, value in (env_overrides or {}).items():
            if value is None:
                env.pop(name, None)
            else:
                env[name] = value
        self.process = subprocess.Popen(
            [sys.executable, "-c", SUPERVISOR, str(binary), *args],
            stdin=self.slave, stdout=self.slave, stderr=self.slave,
            env=env, preexec_fn=child_terminal,
        )

    def pump(self, timeout=0.05):
        if select.select([self.master], [], [], timeout)[0]:
            data = os.read(self.master, 65536)
            self.raw += data
            self.stream.feed(self.decoder.decode(data))

    def settle(self, seconds=0.15):
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            self.pump()

    def text(self):
        return "\n".join(self.screen.display)


    def table_cell(self, text, *, focused=False, marked=False):
        for y, line in enumerate(self.screen.display):
            if text not in line:
                continue
            cell = self.screen.buffer[y][line.index(text)]
            if focused and cell.bg not in ("brightwhite", "2b273f"):
                continue
            if marked and cell.fg != "magenta":
                continue
            return cell
        raise AssertionError(f"Missing styled table row {text!r}:\n{self.text()}")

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
        os.write(self.master, keys.encode())
        self.settle()

    def screenshot(self, directory, name, *, scale=1):
        if directory is None:
            return
        self.settle()
        from test_support.capture import render_png
        directory.mkdir(parents=True, exist_ok=True)
        (directory / f"{name}.txt").write_text(self.text())
        render_png(self.screen, directory / f"{name}.png", scale=scale)

    def _signal_group(self, sig):
        try:
            os.killpg(self.process.pid, sig)
        except ProcessLookupError:
            pass

    def close(self):
        if self._closed:
            return
        self._closed = True
        # A full PTY output buffer can block process exit even after SIGKILL.
        os.close(self.master)
        os.close(self.slave)
        try:
            self._signal_group(signal.SIGTERM)
            try:
                self.process.wait(3)
            except subprocess.TimeoutExpired:
                self._signal_group(signal.SIGKILL)
                self.process.wait(3)
        finally:
            self._signal_group(signal.SIGKILL)
            if self._measurement is not None:
                self._measurement.sessions.append((self._started, time.monotonic()))

    def quit(self):
        self.send("\x03")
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
