"""Real terminal theme coverage, including reload of a reusable palette file."""
import argparse
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
from time import monotonic

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))
from test_support.terminal import Session


def background(ui, expected):
    deadline = monotonic() + 5
    while monotonic() < deadline:
        ui.settle(0.05)
        if ui.screen.buffer[0][0].bg == expected:
            return
    raise AssertionError(f"Expected background {expected}, got {ui.screen.buffer[0][0].bg}")


def showcase(binary, artifacts):
    with TemporaryDirectory(prefix="myr-themes-") as directory:
        config = Path(directory) / "user.myr"
        for name, bg in [("terminal", "default"), ("lavender", "181622"),
                         ("slate", "17212d"), ("paper", "f5f1e9")]:
            config.write_text(f"app {{theme:'{name}'}}")
            ui = Session(binary, width=100, height=38, args=("--user-config", str(config)))
            try:
                ui.wait("Retry after 30 seconds")
                background(ui, bg)
                assert ui.screen.buffer[37][99].bg == bg
                ui.screenshot(artifacts, f"theme-{name}", scale=3)
                ui.send("j")
                ui.wait("201 · 87 ms")
                ui.send("es")
                ui.wait("Saved sandbox profile")
                ui.send("d/absent")
                ui.send("\x1b")
                ui.wait("Retry after 30 seconds")
                ui.quit()
            finally:
                ui.close()
        ui = Session(binary, width=100, height=38, args=("--user-config", str(config)),
                     env_overrides={"NO_COLOR": "1"})
        try:
            ui.wait("Retry after 30 seconds")
            background(ui, "default")
            assert b"38;2;" not in ui.raw and b"48;2;" not in ui.raw
            ui.quit()
        finally:
            ui.close()


def reload_file(binary, artifacts):
    with TemporaryDirectory(prefix="myr-theme-reload-") as directory:
        root = Path(directory)
        config, palette = root / "user.myr", root / "dusk.json5"
        config.write_text("app {theme:'dusk', themes:{dusk:{file:'dusk.json5'}}}")
        palette.write_text("{base:'slate'}")
        ui = Session(binary, args=("--user-config", str(config)))
        try:
            ui.wait("Layout playground / Overview")
            background(ui, "17212d")
            ui.send("/012\r:panes\r/notes\r\riRetained draft. \x1b")
            ui.wait("Retained draft.")
            palette.write_text("{base:'paper'}")
            background(ui, "f5f1e9")
            ui.wait("Retained draft.")
            ui.wait("Filter: 012")
            ui.send("?")
            ui.wait("Contextual help")
            assert all(cell.bg == "f5f1e9" for row in ui.screen.buffer.values() for cell in row.values())
            ui.screenshot(artifacts, "theme-paper-help", scale=3)
            ui.send("\x1b")
            palette.write_text("{colors:{accent:'broken'}}")
            ui.wait("Expected #RRGGBB")
            assert ui.screen.buffer[0][0].bg == "f5f1e9"
            palette.write_text("{base:'lavender'}")
            background(ui, "181622")
            ui.wait("Filter: 012")
            ui.wait("Retained draft.")
            ui.quit()
        finally:
            ui.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path)
    parser.add_argument("--binary-dir", type=Path, default=ROOT / "target/debug/examples")
    args = parser.parse_args()
    showcase(args.binary_dir / "showcase", args.artifacts)
    reload_file(args.binary_dir / "layout", args.artifacts)
    print("Themes: four palettes, monochrome, interactions, live file reload and error recovery passed")
