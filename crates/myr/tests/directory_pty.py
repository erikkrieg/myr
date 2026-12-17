"""Follow the directory lesson including both bad and repaired live overrides."""
import base64
from pathlib import Path
import re
import sys
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))

from test_support.runner import cases, run_suite
from test_support.terminal import Session


def lesson(binary, artifacts, width, plain):
    with TemporaryDirectory(prefix="myr-directory-") as folder:
        override = Path(folder) / "directory.myr"
        ui = Session(binary, width, height=20, args=(str(override),), mouse=False)

        def copy(keys, expected):
            start = len(ui.raw)
            ui.send(keys)
            copies = re.findall(rb"\x1b\]52;c;([^\x07\x1b]*)", ui.raw[start:])
            assert [base64.b64decode(data).decode() for data in copies] == [expected]

        try:
            ui.wait("Note for Ada")
            ui.send("j")
            ui.wait("Check the icons")
            ui.send("/zzz")
            ui.wait("No matching person")
            ui.send("\x1b")
            ui.wait("Check the icons")
            ui.send("/design\r")
            copy("y", "Bo\tdesign")
            ui.send(" j ")
            ui.wait("Note for Cy")
            copy(":ya\t\r", "Bo\tdesign\nCy\tdesign")
            ui.send("\x1b")
            ui.send("Li")
            ui.wait("INSERT")
            ui.send("\x15queue prints")
            ui.send("\x1b")
            ui.wait("Note for Cy *")
            ui.send("Hk")
            ui.wait("Check the icons")
            ui.send("j\r")
            ui.wait("queue prints")
            override.write_text("app {theme:'paper'}\npane details {title:'Handoff'}\n")
            ui.wait("Handoff")
            paper = ui.screen.buffer[0][0].bg
            assert paper == "f5f1e9"
            override.write_text("app {theme:'slate'}\nscreen home [people typo]\n")
            ui.wait("Config error")
            ui.wait("typo")
            assert ui.screen.buffer[0][0].bg == paper
            for label in ("Handoff", "Note for Cy *", "queue prints"):
                assert label in ui.text(), ui.text()
            ui.screenshot(artifacts, "directory-rejected")
            override.write_text("app {theme:'slate'}\npane details {title:'Ready'}\n")
            ui.wait("Ready")
            ui.wait("NORMAL")
            assert ui.screen.buffer[0][0].bg == "17212d"
            assert "Config error" not in ui.text()
            assert "Note for Cy *" in ui.text() and "queue prints" in ui.text()
            ui.send(":w\r")
            ui.wait("Note for Cy")
            assert "Note for Cy *" not in ui.text() and "queue prints" in ui.text()
            ui.screenshot(artifacts, "directory-saved")
            ui.send(":q")
            ui.wait("Quit")
            assert "Save and close" not in ui.text(), ui.text()
            ui.quit("\r")
        finally:
            ui.close()


if __name__ == "__main__":
    run_suite("directory", cases("lesson", lesson, [(80, False)]), "target/debug/examples/directory",
              ["cargo", "build", "--locked", "-p", "myr", "--features", "layout-config", "--example", "directory"])
