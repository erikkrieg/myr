"""Capture synthetic example output through the shared PTY renderer."""
import argparse
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from test_support.gate import capture_directory, executable, identify
from test_support.terminal import Session


def capture_showcase(output, binary):
    showcase = Session(binary, width=100, height=38)
    try:
        showcase.wait('response body')
        showcase.wait('Retry after 30 seconds')
        showcase.screenshot(output, 'showcase', scale=3)
        showcase.send('j')
        showcase.wait('201 · 87 ms')
        showcase.send('e')
        showcase.send('s')
        showcase.wait('Saved sandbox profile')
        showcase.send('d/absent')
        showcase.send('\x1b')
        showcase.wait('Retry after 30 seconds')
        showcase.quit()
    finally:
        showcase.close()


def capture_playground(output, binary):
    playground = Session(binary, width=120, args=('--rows', '24'))
    try:
        playground.wait('24 visible')
        playground.screenshot(output, 'playground', scale=3)
        playground.send('?')
        playground.wait('Focused pane')
        playground.screenshot(output, 'help', scale=3)
        playground.quit()
    finally:
        playground.close()


def capture_starter(output, binary):
    starter = Session(binary, width=60, height=14, mouse=False)
    try:
        starter.wait('Saved: Ada · platform')
        starter.wait('NORMAL')
        starter.send('jkj')
        starter.send('i')
        starter.wait('INSERT')
        starter.send('\x15jupiter')
        starter.wait('jupiter')
        starter.wait('Saved: Ada · platform')
        starter.send('q')
        starter.wait('jupiterq')
        starter.send('\x7f')
        starter.screenshot(output, 'starter', scale=3)
        starter.send('\x1b')
        starter.wait('NORMAL')
        starter.send(':w')
        starter.wait('COMMAND')
        starter.send('\r')
        starter.wait('Saved: Ada · jupiter')
        starter.send('i\x15orbit')
        starter.send('\x1b')
        starter.send('a')
        starter.wait('Saved: Ada · orbit')
        starter.send('i\x15platform')
        starter.send('\x1b')
        starter.send('j\r')
        starter.wait('Saved: Ada · platform')
        starter.send('q')
        starter.process.wait(timeout=3)
        starter.settle()
        assert starter.process.returncode == 0
        assert b'TERMINAL_RESTORED=1' in starter.raw
    finally:
        starter.close()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=capture_directory, help='Temporary directory for PNGs and decoded terminal text')
    parser.add_argument('--binary-dir', type=Path, default=ROOT / 'target/debug/examples')
    captures = {'showcase': capture_showcase, 'playground': capture_playground, 'starter': capture_starter}
    parser.add_argument('--example', choices=captures, help='Capture only this example')
    args = parser.parse_args()
    for name, capture in captures.items():
        if args.example is None or args.example == name:
            binary = executable(args.binary_dir / name)
            identify(binary)
            capture(args.output, binary)
