"""A real Neovim session with only the local layout runtime and synthetic data."""
import argparse
import os
from pathlib import Path
import shutil
import sys
import time

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))
from test_support.gate import capture_directory, executable, identify
from test_support.terminal import Session

runtime = Path(os.environ.get("MYR_NVIM_RUNTIME", ROOT / "editors/neovim")).resolve()
parser = argparse.ArgumentParser()
parser.add_argument("--artifacts", type=capture_directory)
parser.add_argument("--binary", type=executable, default=shutil.which("nvim"))
args = parser.parse_args()
if not args.binary:
    parser.error("Supply --binary or put Neovim on PATH")
identify(args.binary)
ui = Session(args.binary, 120, [
    "-u", "NONE", "-i", "NONE", "-n",
    "--cmd", "set rtp^=" + str(runtime).replace(" ", "\\ "),
    "--cmd", "filetype on", "--cmd", "syntax enable", "+set number termguicolors",
    str(ROOT / "editors/neovim/tests/example.myr"),
])
try:
    ui.wait("Synthetic layout")
    ui.settle()
    assert "E484" not in ui.text() and "E410" not in ui.text(), ui.text()
    def style(text):
        for y, line in enumerate(ui.screen.display):
            x = line.find(text)
            if x >= 0:
                cell = ui.screen.buffer[y][x]
                return cell.fg, cell.bold
        raise AssertionError(f"Missing {text}:\n{ui.text()}")
    ui.screenshot(args.artifacts, "neovim-layout")
    assert style("pane") != style("'café'"), (style("pane"), style("'café'"), ui.text())
    assert style("custom-key") != style("0x2A"), ui.text()
    assert style("account/history") != style("Synthetic layout"), ui.text()
    ui.send(":qa!\r")
    deadline = time.monotonic() + 5
    while ui.process.poll() is None and time.monotonic() < deadline:
        ui.pump()
    ui.settle()
    assert ui.process.poll() == 0, ui.text()
    assert b"TERMINAL_RESTORED=1" in ui.raw
    print("layout syntax: terminal colors and clean exit passed")
finally:
    ui.close()
