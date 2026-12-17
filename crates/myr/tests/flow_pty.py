"""Interactive Flow example: expansion, activation, host Back and focused copy."""
import base64
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))

from test_support.runner import cases, run_suite
from test_support.terminal import Session


def click(ui, text):
    row = next(y for y, line in enumerate(ui.screen.display) if text in line)
    col = ui.screen.display[row].index(text)
    ui.send(f"\x1b[<0;{col+1};{row+1}M\x1b[<0;{col+1};{row+1}m")


def check_copy(ui, expected):
    start = len(ui.raw)
    ui.send("y")
    copies = re.findall(rb"\x1b\]52;c;([^\x07\x1b]*)", ui.raw[start:])
    assert [base64.b64decode(copy).decode() for copy in copies] == [expected]


def workflow(binary, artifacts, width, plain):
    ui = Session(binary, width, height=28, env_overrides={"NO_COLOR": "1" if plain else None})
    try:
        ui.wait("External backlog")
        click(ui, "Web requests")
        ui.wait("Console")
        ui.screenshot(artifacts, f"flow-click-expanded-{width}-{plain}", scale=2)
        click(ui, "900 jobs")
        ui.wait("▸ Web requests")
        assert "Console" not in ui.text()
        assert "Opened web" not in ui.text()
        ui.screenshot(artifacts, f"flow-click-collapsed-{width}-{plain}", scale=2)
        ui.send(" ")
        ui.wait("Console")
        ui.send("j\r")
        ui.wait("Opened api")
        check_copy(ui, "API\t650 jobs")
        ui.send("\x1b")
        ui.wait("Back remains an application action")
        ui.screenshot(artifacts, f"flow-{width}-{plain}", scale=2)
        ui.send("\x1b[D")
        ui.send("\x1b[D")
        ui.wait("▸ Web requests")
        assert "Console" not in ui.text()
        row = next(y for y, line in enumerate(ui.screen.display) if "Web requests" in line)
        col = ui.screen.display[row].index("▸")
        ui.send(f"\x1b[<0;{col+1};{row+1}M\x1b[<0;{col+1};{row+1}m")
        ui.wait("Console")
        click(ui, "Console")
        ui.wait("Opened console")
        ui.send("G\r")
        ui.wait("Opened failed")
        ui.wait("0 jobs")
        ui.send("gg")
        ui.send("\x1b[D")
        ui.wait("▸ Web requests")
        ui.send("j\r")
        ui.wait("Opened rejected")
        ui.wait("1,140 jobs")
        check_copy(ui, "Rejected\t60 jobs")
        ui.screenshot(artifacts, f"flow-intake-{width}-{plain}", scale=2)
        ui.quit()
    finally:
        ui.close()


def irrigation(binary, artifacts, width, plain):
    ui = Session(binary, width, args=("--irrigation",), env_overrides={"NO_COLOR": "1" if plain else None})
    try:
        ui.wait("Rain tank")
        ui.wait("Reservoir")
        click(ui, "Nursery")
        assert "Misters" not in ui.text() and "Reading Nursery" not in ui.text()
        ui.send("\r")
        ui.wait("Reading Nursery")
        click(ui, "Nursery")
        ui.wait("Misters")
        ui.send("gg")
        ui.send(" ")
        ui.wait("East pump")
        ui.send("j\r")
        ui.wait("Reading Pump(1)")
        check_copy(ui, "East pump\t6.25 L/s")
        click(ui, "Standby")
        ui.wait("Reading Standby")
        check_copy(ui, "Standby\t0 L/s")
        click(ui, "Rain tank")
        ui.wait("Reading Tank")
        ui.wait("offline")
        ui.wait("0 L/s")
        if plain:
            row = next(y for y, line in enumerate(ui.screen.display) if "Rain tank" in line)
            col = ui.screen.display[row].index("Rain tank")
            assert ui.screen.buffer[row][col].reverse
        ui.screenshot(artifacts, f"flow-irrigation-{width}-{plain}", scale=2)
        check_copy(ui, "Rain tank\toffline")
        ui.quit()
    finally:
        ui.close()


if __name__ == "__main__":
    journeys = cases("flow", workflow) + cases("irrigation", irrigation, ((80, True), (120, False)))
    run_suite("flow", journeys, "target/debug/examples/flow",
              ["cargo", "build", "--locked", "-p", "myr", "--features", "layout-config", "--example", "flow"])
