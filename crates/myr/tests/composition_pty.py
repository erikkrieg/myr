"""Compare geometry and retained views through actual terminal resizing."""
import fcntl
import os
from pathlib import Path
import signal
import struct
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
from test_support.terminal import Session
from test_support.runner import cases, run_suite


def resize(ui, height):
    ui.height = height
    ui.screen.resize(lines=height, columns=ui.width)
    fcntl.ioctl(ui.slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, ui.width, 0, 0))
    os.killpg(ui.process.pid, signal.SIGWINCH)
    ui.settle()


def workflow(binary, artifacts, width, plain):
    ui = Session(binary, width, height=27, env_overrides={"NO_COLOR": "1" if plain else None})
    suffix = f"{width}-{'plain' if plain else 'color'}"
    try:
        ui.wait("Nested groups")
        ui.send("jj")
        ui.wait("Cedar / design review")
        ui.screenshot(artifacts, f"composition-tall-{suffix}", scale=2)
        ui.send("\t\t")
        ui.wait("focus summary")
        for height in [16, 17, 18, 19]:
            resize(ui, height)
            ui.send("3")
            ui.wait(f"content {width}x{height - 3}")
            ui.wait("focus summary")
            ui.wait("selected Cedar")
            assert "layout does not fit" not in ui.text(), ui.text()
            body = ui.screen.display[2:-1]
            ui.screenshot(artifacts, f"composition-nested-{height}-{suffix}", scale=2)
            ui.send("2")
            ui.wait("Refined flat grid")
            assert body == ui.screen.display[2:-1], ui.text()
            ui.send("1")
            ui.wait("Flat grid")
            assert ("layout does not fit" in ui.text()) == (height < 19), ui.text()
            if height == 16:
                ui.screenshot(artifacts, f"composition-flat-small-{suffix}", scale=2)
        ui.send("3w")
        ui.wait("Sidebar: 40")
        ui.wait("focus summary")
        resize(ui, 15)
        ui.wait("root/work:")
        ui.wait("layout does not fit")
        resize(ui, 27)
        ui.wait("Cedar / design review")
        ui.wait("focus summary")
        ui.send("\x1b[<0;3;5M\x1b[<0;3;5m")
        ui.wait("focus records")
        ui.send("?")
        ui.wait("comparison help")
        ui.send("\x1b")
        ui.wait("focus records")
        ui.quit()
    finally:
        ui.close()


if __name__ == "__main__":
    run_suite("composition", cases("comparison", workflow, ((80, False), (120, True))),
              "target/debug/examples/composition",
              ["cargo", "build", "--locked", "-p", "myr", "--example", "composition"])
