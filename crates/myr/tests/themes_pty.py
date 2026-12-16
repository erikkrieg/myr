"""Real terminal theme coverage, including reload of a reusable palette file."""
import argparse
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
from time import monotonic

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))
from test_support.gate import capture_directory, executable, identify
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
                         ("slate", "17212d"), ("paper", "f5f1e9"),
                         ("catppuccin-mocha", "1e1e2e"),
                         ("catppuccin-latte", "eff1f5"), ("dracula", "282a36")]:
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


def added_theme_picker(binary, artifacts):
    for name, bg in [("catppuccin-mocha", "1e1e2e"),
                     ("catppuccin-latte", "eff1f5"), ("dracula", "282a36")]:
        with TemporaryDirectory(prefix="myr-builtin-picker-") as directory:
            config = Path(directory) / "user.myr"
            source = "app {theme:'lavender'}"
            config.write_text(source)
            ui = Session(binary, width=100, height=38, args=("--user-config", str(config)))
            try:
                ui.wait("Layout playground / Overview")
                ui.send(":theme\r/" + name)
                background(ui, bg)
                ui.wait(name)
                assert config.read_text() == source
                ui.screenshot(artifacts, f"picker-{name}", scale=2)
                ui.send("\r\r")
                ui.settle()
                assert "Themes" not in ui.text()
                assert config.read_text() == source.replace("'lavender'", f'"{name}"')
                ui.quit()
            finally:
                ui.close()
            reopened = Session(binary, args=("--user-config", str(config)))
            try:
                background(reopened, bg)
                reopened.quit()
            finally:
                reopened.close()


def showcase_navigation(binary, artifacts):
    with TemporaryDirectory(prefix="myr-workbench-") as directory:
        config = Path(directory) / "user.myr"
        source = "app {theme:'lavender', navigationKeys:'hl'}"
        config.write_text(source)
        args = ("--user-config", str(config))
        ui = Session(binary, width=100, height=38, args=args)
        try:
            ui.wait("NORMAL · Tab switch pane")
            ui.send("j")
            ui.wait("201 · 87 ms")
            ui.send(":navigationKeys invalid\r")
            ui.wait("Use :navigationKeys hl,")
            assert config.read_text() == source
            ui.send("\x1b")
            ui.send(":navigationKeys escapeEnter\r")
            ui.wait("SCREEN · NORMAL")
            assert "escapeEnter" in config.read_text()
            ui.screenshot(artifacts, "navigation-screen", scale=2)
            ui.send(" ")
            ui.wait("PANE · NORMAL")
            ui.wait("201 · 87 ms")
            ui.send("\x1b")
            ui.wait("SCREEN · NORMAL")
            ui.send("q")
            assert ui.process.wait(timeout=3) == 0
        finally:
            ui.close()

        ui = Session(binary, width=100, height=38, args=args)
        try:
            ui.wait("SCREEN · NORMAL")
            ui.send("\r")
            ui.wait("PANE · NORMAL")
            ui.send(":navigationKeys shiftHjkl\r")
            ui.wait("Shift-H/J/K/L switch pane")
            ui.send(":navigationKeys\r")
            ui.wait("NORMAL · Tab switch pane")
            assert '"hl"' in config.read_text()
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


def wait_for_missing_palette(ui):
    # Long paths switch the picker to a two-line filename and error summary.
    deadline = monotonic() + 5
    while monotonic() < deadline:
        ui.pump()
        for row in ui.screen.display:
            left = row.find("┌ Themes")
            right = row.find("┐", left + 1)
            if left >= 0 and right > left:
                body = "".join(line[left + 1:right].strip() for line in ui.screen.display)
                if all(part in body for part in ("Palette unavailable", "missing.json5:1:1", "os error 2")):
                    return
    raise AssertionError(f"Missing palette diagnostic:\n{ui.text()}")


def picker_workflow(binary, artifacts, workbench=False):
    with TemporaryDirectory(prefix="myr-theme-picker-") as directory:
        root = Path(directory)
        config = root / "user.myr"
        source = "app {theme:'lavender', themes:{dusk:{file:'dusk.json5'}, unavailable:{file:'missing.json5'}}}"
        config.write_text(source)
        (root / "dusk.json5").write_text("{base:'slate',colors:{accent:'#e7a0d6'}}")
        ui = Session(binary, width=100, height=38, args=("--user-config", str(config)))
        try:
            ui.wait("Retry after 30 seconds" if workbench else "Layout playground / Overview")
            background(ui, "181622")
            if workbench:
                ui.send("jej")
                ui.send("i\x151234\x1b")
                ui.wait("1234")
            else:
                ui.send("/012\r:panes\r/notes\r\riRetained draft. \x1b")
                ui.wait("Retained draft.")
            ui.send(":theme\r")
            ui.wait("Themes")
            ui.send("j")
            background(ui, "17212d")
            ui.send("k")
            background(ui, "181622")
            ui.send("/paper")
            background(ui, "f5f1e9")
            ui.wait("Themes")
            ui.screenshot(artifacts, f"theme-picker-{'showcase' if workbench else 'layout'}", scale=2)
            ui.send("\x1b")
            background(ui, "181622")
            ui.send("\x1b")
            assert "Themes" not in ui.text()
            assert config.read_text() == source
            ui.send(":theme\rG")
            wait_for_missing_palette(ui)
            assert ui.screen.buffer[0][0].bg == "181622"
            ui.send("\r")
            ui.wait("Themes")
            ui.send("/dusk\r\r")
            background(ui, "17212d")
            assert "Themes" not in ui.text()
            ui.send(":theme\r")
            ui.wait("Themes")
            # Click a row rather than accepting it: focus alone must preview.
            y = next(y for y, line in enumerate(ui.screen.display) if "paper" in line)
            x = ui.screen.display[y].index("paper")
            ui.send(f"\x1b[<0;{x+1};{y+1}M\x1b[<0;{x+1};{y+1}m")
            background(ui, "f5f1e9")
            ui.wait("Themes")
            ui.send("\x1b")
            background(ui, "17212d")
            if workbench:
                ui.wait("1234")
                ui.wait("201 · 87 ms")
            else:
                ui.wait("Retained draft.")
                ui.wait("Filter: 012")
            saved = config.read_text()
            assert saved == source.replace("'lavender'", '\"dusk\"')
            ui.quit()
        finally:
            ui.close()
        reopened = Session(binary, width=100, height=38, args=("--user-config", str(config)))
        try:
            background(reopened, "17212d")
            reopened.quit()
        finally:
            reopened.close()


def palette_border(ui):
    y = next(y for y, line in enumerate(ui.screen.display) if "Palette" in line)
    line = ui.screen.display[y]
    left = line.rfind("┌", 0, line.index("Palette"))
    right = line.index("┐", left)
    reference = ui.screen.buffer[y + 1][left]
    expected = (reference.fg, reference.bg, reference.bold, reference.dim)
    assert reference.data == "│" and reference.dim and not reference.bold
    for x, row in [*((x, y) for x in range(left, right + 1)), (right, y + 1)]:
        cell = ui.screen.buffer[row][x]
        assert (cell.fg, cell.bg, cell.bold, cell.dim) == expected, (x, row, cell)


def palette_preview(binary, artifacts):
    for width, monochrome in [(80, False), (120, False), (80, True)]:
        with TemporaryDirectory(prefix="myr-palette-preview-") as directory:
            config = Path(directory) / "user.myr"
            source = "app {theme:'lavender', themes:{custom:{base:'slate', colors:{accent2:177}}}}"
            config.write_text(source)
            ui = Session(binary, width=width, height=28, args=("--user-config", str(config)),
                         env_overrides={"NO_COLOR": "1"} if monochrome else {})
            try:
                ui.wait("Layout playground / Overview")
                ui.send(":theme\r")
                ui.wait("Palette")
                ui.wait("#f080cb")
                ui.wait("codeLiteral")
                palette_border(ui)
                ui.screenshot(artifacts, f"palette-lavender-{width}-{'mono' if monochrome else 'color'}", scale=2)
                palette_row = next(y for y, line in enumerate(ui.screen.display) if "Palette" in line)
                theme_row = next(y for y, line in enumerate(ui.screen.display) if "lavender" in line and "Dark" in line)
                assert (palette_row < theme_row) == (width >= 120)
                ui.send("/catppuccin-latte")
                ui.wait("#7e29ee")
                palette_border(ui)
                ui.screenshot(artifacts, f"palette-latte-{width}-{'mono' if monochrome else 'color'}", scale=2)
                ui.send("\x1b")
                ui.send("/custom")
                ui.wait("accent2     177")
                palette_border(ui)
                ui.screenshot(artifacts, f"palette-custom-{width}-{'mono' if monochrome else 'color'}", scale=2)
                if monochrome:
                    assert b"38;2;" not in ui.raw and b"48;2;" not in ui.raw
                ui.send("\x1b")
                ui.send("\x1b")
                assert config.read_text() == source
                ui.quit()
            finally:
                ui.close()


def small_palette_preview(binary, artifacts):
    with TemporaryDirectory(prefix="myr-small-palette-") as directory:
        config = Path(directory) / "user.myr"
        source = "app {theme:'terminal'}"
        config.write_text(source)
        ui = Session(binary, width=40, height=16, args=("--user-config", str(config)))
        try:
            ui.wait("Layout playground / Overview")
            ui.send(":theme\r")
            ui.wait("PgUp/PgDn")
            ui.screenshot(artifacts, "palette-small-top", scale=2)
            ui.send("\x1b[6~" * 5)
            ui.wait("codeLiteral")
            ui.screenshot(artifacts, "palette-small-bottom", scale=2)
            ui.send("/slate")
            ui.wait("#e1e9f2")
            ui.send("\x1b[6~" * 5)
            ui.wait("codeLiteral")
            ui.wait("/ slate")
            ui.send("\x1b")
            ui.send("\x1b")
            assert config.read_text() == source
            ui.quit()
        finally:
            ui.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=capture_directory)
    parser.add_argument("--binary-dir", type=Path, required=True)
    parser.add_argument("--picker-only", action="store_true")
    args = parser.parse_args()
    try:
        layout = executable(args.binary_dir / "layout")
        workbench = executable(args.binary_dir / "showcase")
    except ValueError as error:
        parser.error(str(error))
    identify(layout)
    identify(workbench)
    if not args.picker_only:
        showcase(workbench, args.artifacts)
        showcase_navigation(workbench, args.artifacts)
        reload_file(layout, args.artifacts)
    small_palette_preview(layout, args.artifacts)
    palette_preview(layout, args.artifacts)
    added_theme_picker(layout, args.artifacts)
    picker_workflow(workbench, args.artifacts, workbench=True)
    picker_workflow(layout, args.artifacts)
    print("Themes: requested terminal workflows passed")
