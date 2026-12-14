"""Shared application queries and retained drafts through the real terminal."""
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
from test_support.terminal import Session
from test_support.runner import cases, run_suite


def workflow(binary, artifacts, width, plain):
    ui = Session(binary, width, ("--no-color",) if plain else (), mouse=False)
    suffix = f"{width}-{'plain' if plain else 'color'}"
    try:
        ui.wait("Waiting for projects")
        assert ui.text().count("Loading") == 2
        ui.send("r\tr")
        ui.wait("1 queries started")
        ui.wait("1640 hours planned")
        ui.screenshot(artifacts, f"shared-loaded-{suffix}")
        ui.send("jjj")
        ui.settle()
        ui.send("\t/Project 01\r")
        ui.wait("Filter: Project 01")
        ui.send("r\tr")
        ui.wait("2 queries started")
        ui.settle(0.1)
        assert ui.text().count("Refreshing") == 2
        ui.screenshot(artifacts, f"shared-refresh-{suffix}")
        ui.settle(2.3)
        assert "Refreshing" not in ui.text()
        assert "Filter: Project 01" in ui.text()
        ui.send("\te")
        ui.wait("edit project 1")
        ui.send("i\x15Shared title")
        ui.send("\x1b")
        ui.wait("Unsaved changes")
        ui.send("s2")
        ui.wait("Priority projects")
        ui.wait("800 hours planned")
        ui.wait("Shared title")
        assert "edit project" not in ui.text()
        ui.screenshot(artifacts, f"shared-saved-away-{suffix}")
        ui.send("b")
        ui.wait("All projects")
        ui.send("e")
        ui.wait("Saved revision 2")
        assert "Shared title" in ui.text()
        assert "Unsaved changes" not in ui.text()
        ui.send("\x1b")
        ui.send("?")
        ui.wait("Both panes read one app-owned report.")
        ui.screenshot(artifacts, f"shared-help-{suffix}")
        ui.send("\x1b")

        ui.send("2")
        ui.wait("800 hours planned")
        ui.send("ei\x15Priority title")
        ui.send("\x1b")
        ui.wait("Unsaved changes")
        ui.send("b2")
        ui.wait("Draft protected · f Forward")
        assert "40 projects · snapshot 2" in ui.text()
        ui.screenshot(artifacts, f"shared-protected-{suffix}")
        ui.send("f")
        ui.wait("Priority title")
        assert "Unsaved changes" in ui.text()
        ui.send("i\x15")
        ui.send("\x1b")
        ui.send("sb2")
        ui.wait("Draft protected · f Forward")
        ui.send("f")
        ui.wait("Name is required. Draft retained.")
        assert "Unsaved changes" in ui.text()
        ui.screenshot(artifacts, f"shared-recovered-{suffix}")
        ui.send("Db2")
        ui.wait("800 hours planned")
        assert "Draft protected" not in ui.text()
        assert "edit project" not in ui.text()
        ui.quit()
    finally:
        ui.close()


if __name__ == "__main__":
    run_suite("shared-data", cases("sharing", workflow, ((120, False), (80, True))),
              "target/debug/examples/shared-data",
              ["cargo", "build", "--locked", "-p", "myr", "--all-features", "--example", "shared-data"])
