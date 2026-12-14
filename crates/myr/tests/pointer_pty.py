"""Exercise drag reporting and cancellation through the real terminal runner."""
import argparse
import fcntl
import struct
import termios
from pathlib import Path
import sys
import time

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))
from test_support.gate import executable, identify
from test_support.terminal import Session


def check(binary):
    ui = Session(binary, width=80, height=24,
                 args=('pointer::pointer_terminal_fixture', '--exact', '--ignored',
                       '--nocapture', '--test-threads=1'))
    def mouse(code, x, y, end='M'):
        ui.send(f'\x1b[<{code};{x + 1};{y + 1}{end}')
    try:
        ui.wait('pointer fixture')
        assert b'\x1b[?1002h' in ui.raw
        assert b'\x1b[?1004h' in ui.raw
        assert b'\x1b[?1003h' not in ui.raw
        mouse(0, 2, 2)
        mouse(32, 70, 3)
        ui.wait('moves 1 releases 0 cancels 0')
        mouse(0, 70, 3, 'm')
        ui.wait('moves 1 releases 1 cancels 0')
        mouse(32, 3, 3)
        ui.wait('moves 1 releases 1 cancels 0')
        mouse(0, 2, 2)
        ui.send('\x1b[O')
        ui.wait('cancels 1')
        mouse(0, 2, 2)
        ui.screen.resize(lines=26, columns=90)
        fcntl.ioctl(ui.slave, termios.TIOCSWINSZ, struct.pack("HHHH", 26, 90, 0, 0))
        ui.wait('cancels 2')
        mouse(0, 2, 2)
        ui.send('s')
        ui.wait('cancels 3')
        assert b'POINTER_SUSPEND' in ui.raw
        assert ui.raw.count(b'\x1b[?1002h') == 2
        mouse(2, 2, 2)
        mouse(34, 70, 3)
        ui.wait('moves 2 releases 1 cancels 3')
        mouse(2, 70, 3, 'm')
        ui.wait('moves 2 releases 2 cancels 3')
        ui.send('\x03')
        deadline = time.monotonic() + 5
        while ui.process.poll() is None and time.monotonic() < deadline:
            ui.pump()
        ui.settle()
        assert ui.process.returncode == 0, ui.text()
        assert b'TERMINAL_RESTORED=1' in ui.raw
        for mode in (1002, 1004, 1006):
            assert ui.raw.rfind(f'\x1b[?{mode}l'.encode()) > ui.raw.rfind(f'\x1b[?{mode}h'.encode())
    finally:
        ui.close()
    print('PASS: drag outside pane, release, orphan motion, focus loss, resize, suspend/resume, right-button drag and terminal restoration')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=executable, help="Exact interaction test executable reported by Cargo")
    binary = parser.parse_args().binary
    identify(binary)
    check(binary)
