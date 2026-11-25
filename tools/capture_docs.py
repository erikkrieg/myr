"""Capture synthetic example output through the shared PTY renderer."""
import argparse
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from test_support.terminal import Session


def capture(output):
    playground = Session(ROOT / 'target/debug/examples/playground', width=120, args=('--rows', '24'))
    try:
        playground.wait('24 visible')
        playground.screenshot(output, 'playground')
        playground.send('?')
        playground.wait('Focused pane')
        playground.screenshot(output, 'help')
        playground.quit()
    finally:
        playground.close()

    starter = Session(ROOT / 'target/debug/examples/starter', width=80, mouse=False)
    try:
        starter.wait('Hello from Myr')
        starter.screenshot(output, 'starter')
        starter.send('q')
        starter.wait('TERMINAL_RESTORED=1')
        starter.process.wait(timeout=3)
        assert starter.process.returncode == 0
    finally:
        starter.close()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path, help='Temporary directory for PNGs and decoded terminal text')
    args = parser.parse_args()
    capture(args.output)
