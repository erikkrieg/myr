"""Standalone framework workflows; shared terminal machinery lives in test_support."""
from pathlib import Path
import os
import re
import signal
import shlex
import tempfile
import time
import sys
import fcntl
import struct
import termios

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
from test_support.terminal import Session as TerminalSession
from test_support.runner import cases, run_suite


class Session(TerminalSession):
    def __init__(self, binary, width=120, args=(), env_overrides=None, rows=24):
        options = list(args)
        if rows is not None and "--rows" not in options:
            options = ["--rows", str(rows), *options]
        super().__init__(binary, width, options, env_overrides, mouse="--no-mouse" not in options)

    def switch_screen(self, name):
        x = self.screen.display[1].index(name) + 1
        self.send(f"\x1b[<0;{x};2M\x1b[<0;{x};2m")
        self.wait(f"UI playground / {name}")


    def edit_closed(self):
        self.settle()
        assert "Edit record ·" not in self.text(), self.text()
        assert "Discard this draft?" not in self.text(), self.text()
        assert "JSON5 draft" not in self.text(), self.text()


    def history_back(self):
        self.send(":history\r")
        self.wait("History · newest first")
        self.send("j\r")



def workflow(binary, artifacts):
    ui = Session(binary)
    try:
        ui.wait("UI playground")
        ui.wait("24 visible")
        ui.screenshot(artifacts, "wide")
        ui.send(" j ")
        ui.wait("2 marked")
        ui.screenshot(artifacts, "selected")
        row = ui.screen.display[7]
        selected = ui.screen.buffer[7][row.index("Birch")]
        assert selected.fg == "magenta" and selected.bg == "2b273f", selected
        right_border = ui.screen.display[2].index("┐")
        assert row[0] == "▐" and row[1] == row[right_border-1] == " "
        assert ui.screen.buffer[7][0].bg == ui.screen.buffer[7][right_border-1].bg == "default"
        assert ui.screen.buffer[7][1].bg == "2b273f"
        content_end = right_border - (3 if row[right_border-2] in ("│", "┃") else 1)
        assert {ui.screen.buffer[7][x].bg for x in range(2, content_end)} == {"2b273f"}
        ui.send("Vjj ")
        ui.wait("4 marked")
        ui.send("\x1b")
        ui.wait("0 marked")
        ui.send("ggjjjjj")
        ui.table_cell("Fern atlas", focused=True)
        ui.send("p")
        ui.wait("\nPANE")
        ui.screenshot(artifacts, "pane-navigation")
        ui.send("l\x1b")
        ui.wait("UI playground")
        ui.send("ph\r/no-match-at-all\r")
        ui.wait("No matching rows")
        ui.screenshot(artifacts, "empty")
        ui.send("/\x15\r")
        ui.wait("24 visible")
        ui.send("fSample")
        ui.wait("12 matches")
        ui.screenshot(artifacts, "picker")
        switch_start = len(ui.raw)
        ui.send("\t j \r")
        ui.wait("2 marked")
        assert not re.search(rb"\x1b\[\?(?:47|1047|1049)[hl]", ui.raw[switch_start:])
        ui.send("\x1b")
        ui.send("ggei\x15")
        ui.send("\x1b")
        ui.send("s")
        ui.wait("Name is required")
        ui.screenshot(artifacts, "invalid-draft")
        ui.send("iAster edited\r:wq\r")
        ui.edit_closed()
        ui.send("ei\x15Temporary")
        ui.send("\x1b")
        ui.send("\x1b")
        ui.wait("Discard this draft?")
        ui.send("\x1b")
        ui.wait("Edit record")
        ui.send("\x1b")
        ui.send("\r")
        ui.edit_closed()
        ui.send(":sort\r/Pages descending\r\r")
        ui.wait("Sort: Pages ↓")
        ui.send("?")
        ui.wait("Contextual help")
        ui.screenshot(artifacts, "help")
        ui.send("\x1b")
        ui.settle()
        before = len(ui.raw)
        ui.settle(0.6)
        assert len(ui.raw) == before, "Idle state continuously redraws"
        ui.quit()
    finally:
        ui.close()


def screen_navigation_workflow(binary, artifacts, width=120, args=()):
    ui = Session(binary, width, args)
    suffix = f"{width}" + ("-plain" if args else "")
    def page(name="Screen", detail=None):
        ui.settle()
        expected = f"UI playground / {name} Mode" + (f" / {detail}" if detail else "")
        assert ui.screen.display[0].strip() == expected, ui.text()
        assert ui.screen.display[1].strip() == "1 Screen Mode   2 Pane Mode"
        if not args:
            for root, x in (("Screen", 2), ("Pane", 18)):
                assert (ui.screen.buffer[1][x].fg == "magenta") == (root == name and detail is None), ui.text()
    def revisit(query):
        ui.send(":history\r/" + query + "\r\r")
    try:
        ui.wait("24 visible")
        ui.send("5j")
        ui.table_cell("Birch field guide", focused=True)
        ui.send("gg2h")
        page("Pane")
        ui.send("1h")
        page()
        ui.send("/guide\r \r/ginkgo\rl")
        page(detail="Ginkgo journal")
        ui.screenshot(artifacts, f"nested-screen-navigation-{suffix}")
        ui.send("h")
        page()
        ui.wait("9 visible")
        ui.wait("1 marked")
        ui.send("h")
        page()
        revisit("Ginkgo")
        page(detail="Ginkgo journal")
        ui.switch_screen("Screen Mode")
        page()
        ui.send("h")
        page()
        ui.send("2:goto record 18\r:goto record 19\rh")
        page("Pane")
        ui.wait("24 visible")
        ui.switch_screen("Screen Mode")
        ui.send("E")
        page(detail="Aster design notes / Edit record · Form")
        ui.send("i\x15Draft 123")
        ui.send("\x1b")
        ui.send("2")
        page("Pane")
        ui.send("h")
        page("Pane")
        revisit("Edit record")
        page(detail="Aster design notes / Edit record · Form")
        ui.wait("Draft 123")
        ui.screenshot(artifacts, f"screen-navigation-restored-draft-{suffix}")
        ui.send(":wq\r")
        ui.edit_closed()
        page(detail="Draft 123")
        ui.send("h")
        page()
        ui.send("e")
        ui.wait("Edit record · Form")
        ui.send("2")
        assert "Screen Mode" in ui.screen.display[0] and "Edit record · Form" in ui.text()
        x = ui.screen.display[1].index("2 Pane Mode") + 1
        ui.send(f"\x1b[<0;{x};2M\x1b[<0;{x};2m")
        assert "Screen Mode" in ui.screen.display[0] and "Edit record · Form" in ui.text()
        ui.send("h")
        ui.edit_closed()
        ui.send("/\x152")
        assert ui.screen.display[0].strip() == "UI playground / Screen Mode"
        ui.send("\x1b")
        ui.send(":2")
        assert ui.screen.display[0].strip() == "UI playground / Screen Mode"
        ui.send("\x1b")
        ui.send("2")
        page("Pane")
        assert "Draft 123" not in ui.text()
        ui.send("1")
        page()
        ui.wait("Draft 123")
        ui.send(":goto editRecord 8\r")
        page(detail="Hazel studies / Edit record · Form")
        ui.send("i\x15Discard me")
        ui.send("\x1b")
        ui.send("h")
        ui.wait("Discard this draft?")
        ui.send("\r")
        page(detail="Hazel studies")
        ui.send("h")
        page()
        ui.quit()
    finally:
        ui.close()


def navigation_workflow(binary, artifacts, width):
    ui = Session(binary, width)
    def page(name=None):
        heading = "UI playground / Screen Mode" + (" / " + name if name else "")
        ui.settle()
        assert ui.screen.display[0].strip() == heading, ui.text()
    try:
        ui.wait("UI playground / Screen Mode")
        ui.send("/guide\r ")
        ui.wait("9 visible")
        ui.wait("1 marked")
        ui.send("\r")
        page("Aster design notes")
        ui.wait("List")
        ui.screenshot(artifacts, f"details-{width}")
        ui.send("/ginkgo\r")
        ui.send("\r")
        page("Ginkgo journal")
        ui.send("\tei\x15Updated Ginkgo\r:wq\r")
        page("Updated Ginkgo")
        ui.history_back()
        page("Aster design notes")
        assert "Filter: ginkgo" in ui.text(), ui.text()
        ui.table_cell("Updated Ginkgo", focused=True)
        ui.send("h")
        page()
        ui.wait("9 visible")
        ui.wait("1 marked")
        assert "Filter: guide" in ui.text(), ui.text()
        ui.table_cell("Aster design notes", focused=True, marked=True)
        # Opening uses the current row, not the abandoned forward-history entry.
        ui.send("jj")
        ui.table_cell("Delta sketches", focused=True)
        ui.send("l")
        page("Delta sketches")
        ui.send(":floatingDetails\r")
        ui.wait("Floating record details")
        ui.screenshot(artifacts, f"floating-details-{width}")
        ui.send("l")
        assert "Floating record details" not in ui.text()
        page("Delta sketches")
        ui.send("/aster\rl")
        page("Aster design notes")
        ui.history_back()
        page("Delta sketches")
        ui.send("h")
        page()
        ui.send(":floatingDetails\r\r")
        page("Delta sketches")
        ui.send("h")
        page()
        ui.send("h")
        page()
        ui.send("/does-not-exist\rl")
        page()
        ui.wait("No matching rows")
        ui.send("/\x15guide\rl")
        page("Aster design notes")
        ui.send("ei\x15Temporary name")
        ui.send("\x1b")
        ui.send("h")
        ui.wait("Discard this draft?")
        ui.send("\r")
        page("Aster design notes")
        ui.send("h")
        page()
        ui.quit()
    finally:
        ui.close()


def pane_workflow(binary, artifacts, width):
    ui = Session(binary, width)
    def title_position(title):
        for y, line in enumerate(ui.screen.display):
            match = re.search(r"[┌─] (" + re.escape(title) + r") [─┐]", line)
            if match:
                return match.start(1), y
        raise AssertionError(f"Missing pane {title}:\n{ui.text()}")
    def focused(title):
        x, y = title_position(title)
        assert ui.screen.buffer[y][x - 2].fg == "magenta", ui.text()
    def click(title):
        x, y = title_position(title)
        ui.send(f"\x1b[<0;{x+1};{y+1}M\x1b[<0;{x+1};{y+1}m")
    try:
        ui.wait("24 visible")
        ui.send(" ")
        ui.wait("1 marked")
        click("Text preview")
        focused("Text preview")
        ui.send("j")
        ui.table_cell("Aster", marked=True)
        ui.send("p")
        ui.wait("\nPANE")
        ui.send("h" if width >= 105 else "k")
        focused("Table")
        ui.send("l" if width >= 105 else "j")
        focused("Text preview")
        ui.wait("\nPANE")
        ui.screenshot(artifacts, f"pane-mode-{width}")
        click("Table")
        focused("Table")
        ui.send("\r")
        assert ui.screen.display[0].strip() == "UI playground / Screen Mode"
        ui.send("\r")
        assert ui.screen.display[0].strip().endswith("/ Aster design notes")
        ui.send("h")
        assert ui.screen.display[0].strip() == "UI playground / Screen Mode"
        ui.wait("1 marked")
        ui.send("l")
        assert ui.screen.display[0].strip().endswith("/ Aster design notes")
        click("Text viewer")
        focused("Text viewer")
        before = ui.text()
        ui.send("\x1b[<66;3;5M\x1b[<67;3;5M\x1b[<32;3;5M")
        assert ui.text() == before, "Wheel or drag changed the page"
        ui.send("h/guide")
        ui.send(f"\x1b[<0;{ui.screen.cursor.x+1};{ui.screen.cursor.y+1}M\x1b[<0;{ui.screen.cursor.x+1};{ui.screen.cursor.y+1}m")
        ui.wait("\nFILTER")
        click("Text preview")
        ui.wait("9 visible")
        assert "\nFILTER" not in ui.text()
        click("Table")
        ui.send("fGuide")
        ui.wait("1 matches")
        click("Results")
        focused("Results")
        ui.send("pj")
        focused("Search")
        ui.wait("\nPANE")
        ui.send("k")
        focused("Results")
        ui.send("\x1b")
        assert "Find records" in ui.text(), "Escape from pane mode closed the task"
        before = ui.text()
        ui.send("\x1b[<0;1;1M\x1b[<0;1;1m")
        assert ui.text() == before, "Click leaked behind a floating task"
        ui.screenshot(artifacts, f"click-picker-{width}")
        ui.send("\x1b")
        ui.send("eiTemporary ")
        click("Description")
        focused("Description")
        ui.send("pkk")
        focused("Name")
        ui.send("\r")
        ui.send("\x1b")
        ui.wait("Discard this draft?")
        ui.send("\x1b")
        ui.wait("Temporary")
        ui.send("\x1b")
        ui.send("\r")
        ui.edit_closed()
        ui.quit()
    finally:
        ui.close()


def chart_navigation_workflow(binary, artifacts):
    ui = Session(binary, 120)
    def focused(title):
        for y, line in enumerate(ui.screen.display):
            if title in line and "─" in line:
                assert ui.screen.buffer[y][line.index(title) - 2].fg == "magenta", ui.text()
                return
        raise AssertionError(ui.text())
    try:
        ui.wait("24 visible")
        for mode in ("Screen", "Pane"):
            if mode == "Pane":
                ui.switch_screen("Pane Mode")
                ui.wait("UI playground / Pane Mode")
            ui.send("p")
            for motion, title in [("l", "Text preview"), ("j", "Bar chart"), ("h", "Table"), ("l", "Text preview"), ("j", "Bar chart"), ("k", "Text preview")]:
                ui.send(motion)
                focused(title)
            ui.send("j")
            ui.screenshot(artifacts, f"chart-focused-{mode.lower()}")
            ui.send("p")
            before = ui.screen.display[:]
            ui.send("j/k \r")
            assert ui.screen.display == before, "Display pane triggered a record action"
            ui.send("\t")
            focused("Table")
            ui.send("\t\t")
            focused("Bar chart")
            for y, line in enumerate(ui.screen.display):
                if "Text preview" in line and "─" in line:
                    x = line.index("Text preview")
                    ui.send(f"\x1b[<0;{x+1};{y+1}M\x1b[<0;{x+1};{y+1}m")
                    break
            focused("Text preview")
            for y, line in enumerate(ui.screen.display):
                if "Bar chart" in line and "─" in line:
                    x = line.index("Bar chart")
                    ui.send(f"\x1b[<0;{x+1};{y+1}M\x1b[<0;{x+1};{y+1}m")
                    break
            focused("Bar chart")
            ui.send("T")
            focused("Table")
        ui.send("plj")
        focused("Bar chart")
        ui.width = 80
        fcntl.ioctl(ui.slave, termios.TIOCSWINSZ, struct.pack("HHHH", ui.height, ui.width, 0, 0))
        ui.screen.resize(lines=ui.height, columns=ui.width)
        ui.settle(0.5)
        assert "Bar chart" not in ui.text()
        focused("Table")
        ui.send("j")
        focused("Text preview")
        ui.quit()
    finally:
        ui.close()


def editing_workflow(binary, artifacts, width):
    with tempfile.TemporaryDirectory(prefix="framework editor qa ") as directory:
        root = Path(directory)
        script = root / "test editor.py"
        script.write_text("""
import json, os, pathlib, sys, termios
assert sys.argv[1] == '--wait'
assert sys.stdin.isatty() and sys.stdout.isatty()
attrs = termios.tcgetattr(0)
assert attrs[3] & termios.ICANON and attrs[3] & termios.ECHO, attrs
path = pathlib.Path(sys.argv[-1])
assert path.stat().st_mode & 0o777 == 0o600
counter = pathlib.Path(__file__).with_suffix('.count')
step = int(counter.read_text()) + 1 if counter.exists() else 1
counter.write_text(str(step))
pathlib.Path(__file__).with_suffix('.draft').write_text(str(path))
if step == 1:
    path.write_text('{name: ,}')
elif step == 2:
    assert path.read_text() == '{name: ,}', 'Retry overwrote invalid draft'
    path.write_text(json.dumps(dict(name='Aster external', pages=33, description='External draft', kind='Notes')))
elif step == 3:
    path.write_text(json.dumps(dict(name='Aster retry', pages=42, description='Retained after failure', kind='Guide')))
    sys.exit(1)
else:
    assert 'Aster retry' in path.read_text(), 'Failed editor changes were lost'
""")
        editor = f"{shlex.quote(sys.executable)} {shlex.quote(str(script))} --wait"
        ui = Session(binary, width, env_overrides={"EDITOR": editor})
        try:
            ui.wait("24 visible")
            ui.send("/aster\r E")
            ui.wait("UI playground / Screen Mode / Aster design notes / Edit record · Form")
            ui.send("\t i\x150\r s")
            ui.wait("Pages must be a whole number")
            ui.screenshot(artifacts, f"form-screen-invalid-{width}")
            ui.send("i\x1540\r")
            ui.send("\x1b")
            assert ui.screen.display[0].strip().endswith("Edit record · Form")
            ui.send("h")
            ui.wait("Discard this draft?")
            ui.send("\x1b")
            ui.wait("Edit record · Form")
            ui.send(":wq\r")
            ui.edit_closed()
            ui.send("h")
            ui.wait("1 visible")
            assert "40" in ui.text()
            ui.send("e")
            ui.wait("Edit record · Form")
            ui.screenshot(artifacts, f"form-floating-{width}")
            ui.send("\x1b")
            ui.send("x" if width == 80 else "X")
            ui.wait("JSON5 draft")
            origin = ui.screen.display[0]
            ui.send("e")
            ui.wait("Invalid JSON5")
            ui.screenshot(artifacts, f"editor-invalid-{width}")
            ui.send("s")
            ui.wait("Invalid JSON5")
            ui.send("e")
            ui.wait("Aster external")
            assert ui.screen.display[0] == origin
            assert "JSON5 draft" in ui.text(), "Editor return skipped the draft review"
            ui.screenshot(artifacts, f"editor-draft-{width}")
            draft = Path(script.with_suffix('.draft').read_text())
            ui.send(":wq\r")
            ui.edit_closed()
            ui.wait("Aster external")
            if width != 80:
                ui.send("h")
            assert not draft.exists(), "Saved editor draft was not cleaned up"
            ui.send("x")
            ui.wait("JSON5 draft")
            ui.send("e")
            ui.wait("draft kept")
            ui.send("s")
            ui.wait("Reopen EDITOR")
            ui.send("e")
            ui.wait("Aster retry")
            ui.send("\x1b")
            ui.wait("Discard this draft?")
            ui.send("\x1b")
            ui.wait("JSON5 draft")
            ui.send("\x1b")
            ui.send("\r")
            ui.edit_closed()
            ui.wait("Aster external")
            assert not Path(script.with_suffix('.draft').read_text()).exists()
            ui.send("j")
            ui.wait("1 visible")
            ui.quit()
        finally:
            ui.close()
    ui = Session(binary, width, env_overrides={"EDITOR": "/no/such/editor", "VISUAL": None})
    try:
        ui.wait("UI playground")
        ui.send("xe")
        ui.wait("Could not start EDITOR")
        ui.send("\x1b")
        ui.wait("24 visible")
        ui.quit()
    finally:
        ui.close()


def form_save_workflow(binary, artifacts, width=120, args=()):
    ui = Session(binary, width, args)
    suffix = f"{width}" + ("-plain" if args else "")
    def button():
        for y, line in enumerate(ui.screen.display):
            if "[ save ]" in line:
                return line.index("[ save ]"), y
        raise AssertionError(ui.text())
    def saved():
        ui.wait("Saved ·")
        assert "Edit record · Form" in ui.text(), ui.text()
    try:
        ui.wait("24 visible")
        for pane_mode in (False, True):
            if pane_mode:
                ui.switch_screen("Pane Mode")
                ui.wait("UI playground / Pane Mode")
            for opening in ("e", "E"):
                ui.send(opening)
                ui.wait("[ save ]")
                x, y = button()
                assert ui.screen.buffer[y][x+2].bold
                assert not ui.screen.buffer[y][x+3].bold
                ui.send("i\x15Written first\r:w\r")
                saved()
                # Discarding a subsequent edit must retain the completed save.
                ui.send("i\x15Discard this later change\r")
                ui.send("h")
                ui.wait("Discard this draft?")
                ui.send("\r")
                ui.edit_closed()
                ui.wait("Written first")
                ui.send(opening)
                ui.wait("[ save ]")
                ui.send("i\x15Written with Enter\rjjjj")
                x, y = button()
                assert ui.screen.buffer[y][x].bg == ("brightwhite" if "--no-color" in args else "2b273f"), ui.text()
                ui.send("k\t")
                x, y = button()
                assert ui.screen.buffer[y][x].bg == ("brightwhite" if "--no-color" in args else "2b273f"), ui.text()
                ui.send("\r")
                saved()
                # Tab wraps to Name; clicking the button also leaves Insert mode.
                ui.send("\ti\x15Written with mouse")
                x, y = button()
                ui.send(f"\x1b[<0;{x+3};{y+1}M\x1b[<0;{x+3};{y+1}m")
                saved()
                assert any(line.strip() == "NORMAL" for line in ui.screen.display[-2:]), ui.text()
                ui.send(f"\x1b[<0;{x+3};{y+1}M\x1b[<0;{x+3};{y+1}m")
                saved()
                ui.screenshot(artifacts, f"save-button-{'floating' if opening == 'e' else 'screen'}-{'pane' if pane_mode else 'screen'}-{suffix}")
                ui.send("\ti\x15Written with hotkey\rs")
                saved()
                ui.send("ji\x150\r:wq\r")
                ui.wait("Pages must be a whole number")
                assert "Edit record · Form" in ui.text(), ui.text()
                ui.send("i\x1542\r:wq\r")
                ui.edit_closed()
                ui.wait("Written with hotkey")
                ui.send(opening)
                ui.wait("[ save ]")
                ui.send("h")
                ui.edit_closed()
        ui.quit()
    finally:
        ui.close()


def pane_footer_workflow(binary, artifacts, width=120, args=()):
    ui = Session(binary, width, args)
    def footer_bottom(pane_mode):
        ui.settle()
        for top, line in enumerate(ui.screen.display):
            if "Edit record ·" not in line or "┌" not in line:
                continue
            left, right = line.index("┌"), line.index("┐")
            bottom = next(y for y in range(top+1, ui.height) if ui.screen.display[y][left] == "└")
            text_rows = [y for y in range(top+1, bottom) if ui.screen.display[y][left+1:right].strip()]
            assert text_rows[-1] == bottom - 1, ui.text()
            assert "Draft only until saved" in " ".join(ui.screen.display[y][left+1:right] for y in text_rows[-3:]), ui.text()
            assert "Enlarge the terminal" not in ui.text(), ui.text()
            return text_rows[-1]
        raise AssertionError(ui.text())
    try:
        ui.wait("24 visible")
        for pane_mode in (False, True):
            if pane_mode:
                ui.switch_screen("Pane Mode")
                ui.wait("UI playground / Pane Mode")
            for action in ("e", "E", "x", "X"):
                ui.send(action)
                ui.wait("Edit record ·")
                baseline = footer_bottom(pane_mode)
                if action.lower() == "e":
                    ui.send("jjji")
                    ui.wait("Enter confirm")
                    assert footer_bottom(pane_mode) == baseline
                    ui.screenshot(artifacts, f"pane-footer-{action.lower()}-{'floating' if action.islower() else 'screen'}-{width}-{'pane' if pane_mode else 'screen'}{'-plain' if args else ''}")
                    ui.send("\x1b")
                else:
                    ui.screenshot(artifacts, f"editor-footer-{width}-{'floating' if action.islower() else 'screen'}")
                ui.send("h")
                ui.edit_closed()
        ui.quit()
    finally:
        ui.close()


def form_controls_workflow(binary, artifacts, width, args=()):
    ui = Session(binary, width, args)
    try:
        ui.wait("24 visible")
        ui.send("/aster\r")
        for opening in ("e", "E"):
            placement = "floating" if opening == "e" else "screen"
            ui.send(opening)
            ui.wait("Edit record · Form")
            ui.wait("Guide ▾")
            ui.send("jji")
            ui.wait("Enter newline")
            # Clear the original text from its initial caret, then type actual newlines.
            ui.send("\x0bFirst line\rSecond line")
            ui.wait("Second line")
            assert "First line" in ui.text() and "Second line" in ui.text(), ui.text()
            ui.send("\x1b[A\x1b[H")
            ui.send("Prefix ")
            ui.wait("Prefix First line")
            ui.screenshot(artifacts, f"textarea-{placement}-{width}-{'plain' if args else 'color'}")
            ui.send("\x1b")
            ui.send("j\rj")
            ui.wait("Enter confirm")
            ui.screenshot(artifacts, f"select-{placement}-{width}-{'plain' if args else 'color'}")
            ui.send("\x1b")
            ui.wait("Guide ▾")
            # Leaving an unconfirmed dropdown also discards just that choice.
            ui.send("ij\t\t")
            ui.wait("Guide ▾")
            ui.send("jjji")
            ui.send("j\r")
            ui.wait("Notes ▾")
            ui.send(":wq\r")
            ui.edit_closed()
            if opening == "E":
                ui.send("h")
            ui.send("e")
            ui.wait("Notes ▾")
            ui.wait("Prefix First line")
            ui.wait("Second line")
            # Test a multiline paste, then discard the whole draft.
            ui.send("jji")
            ui.send("\x1b[200~Paste A\nPaste B\x1b[201~")
            ui.wait("Paste B")
            ui.send("\x1b")
            ui.send("\x1b")
            ui.wait("Discard this draft?")
            ui.send("\r")
            ui.edit_closed()
            # Restore the select so both placements exercise the same initial choice.
            ui.send("ejjjik\r")
            ui.wait("Guide ▾")
            assert "Paste A" not in ui.text() and "Paste B" not in ui.text(), ui.text()
            ui.send(":wq\r")
            ui.edit_closed()
        ui.quit()
    finally:
        ui.close()


def selected_edit_workflow(binary, artifacts, width):
    ui = Session(binary, width)
    def field(name):
        for y, line in enumerate(ui.screen.display):
            start = line.find(f"┌ {name} ")
            if start >= 0:
                return ui.screen.buffer[y][start+2], ui.screen.display[y+1]
        raise AssertionError(f"Missing {name} field:\n{ui.text()}")
    def focused(name):
        assert field(name)[0].fg == "magenta", ui.text()
    try:
        ui.wait("24 visible")
        ui.send(" j /cedar\r")
        ui.wait("2 marked (2 hidden)")
        for action in ("e", "E", "x", "X", ":Form in screen pane\r"):
            ui.send(action)
            ui.wait("Bulk edit unavailable")
            ui.wait("2 selected records.")
            assert any(cell.strip() == "2 selected records." for line in ui.screen.display for cell in line.split("│"))
            assert "Edit record ·" not in ui.text()
            ui.screenshot(artifacts, f"bulk-edit-rejected-{width}")
            ui.send("\r")
            ui.wait("2 marked (2 hidden)")
        ui.send("/\x15\r")
        ui.send("\x1b")
        ui.send("ggj je")
        ui.wait("Edit record · Form")
        assert "Birch field guide" in field("Name")[1], ui.text()
        for keys, name in [("j", "Pages"), ("j", "Description"), ("j", "Type"),
                           ("k", "Description"), ("k", "Pages"), ("kk", "Name")]:
            ui.send(keys)
            focused(name)
        ui.send("ijk")
        focused("Name")
        assert "Birch field guidejk" in field("Name")[1]
        ui.send("\x15Birch marked\r")
        ui.screenshot(artifacts, f"form-fields-{width}")
        ui.send(":wq\r")
        ui.edit_closed()
        ui.table_cell("Cedar patterns", focused=True)
        ui.wait("1 marked")
        ui.send("E")
        ui.wait("UI playground / Screen Mode / Birch marked / Edit record · Form")
        assert "Birch marked" in field("Name")[1]
        ui.send("jk")
        focused("Name")
        ui.send("hh")
        for action in ("x", "X"):
            ui.send(action)
            ui.wait("JSON5 draft")
            assert '\"name\": \"Birch marked\"' in ui.text(), ui.text()
            ui.send("h")
            if action == "X":
                ui.send("h")
        ui.send("\x1b")
        ui.send("ggVje")
        ui.wait("Bulk edit unavailable")
        ui.send("\r")
        ui.wait("VISUAL ROW")
        ui.send("\x1b")
        ui.send("gg j gg\r")
        ui.wait("List")
        ui.send("e")
        assert "Delta sketches" in field("Name")[1], ui.text()
        ui.send("\x1b")
        ui.send("h")
        ui.wait("2 marked")
        ui.quit()
    finally:
        ui.close()


def pane_hotkeys_workflow(binary, artifacts, width=120, args=()):
    ui = Session(binary, width, args)
    def title_style(title, letter):
        for y, row in enumerate(ui.screen.display):
            if title in row and "─" in row:
                start = row.index(title)
                cells = [ui.screen.buffer[y][x] for x in range(start, start + len(title))]
                marked = [cell for cell in cells if cell.bold]
                assert len(marked) == 1 and marked[0].data == letter
                assert not marked[0].dim and marked[0].fg == "default"
                assert not any(cell.underscore for cell in cells)
                return
        raise AssertionError(ui.text())
    def focused(title):
        if args:
            return
        for y, row in enumerate(ui.screen.display):
            if title in row and "─" in row:
                assert ui.screen.buffer[y][row.index(title) - 2].fg == "magenta", ui.text()
                return
        raise AssertionError(ui.text())
    try:
        ui.wait("24 visible")
        ui.wait("\nNORMAL")
        title_style("Table", "T")
        title_style("Text preview", "w")
        ui.send(" j ")
        ui.send("w")
        focused("Text preview")
        ui.wait("2 marked")
        ui.send("t")
        focused("Text preview")
        ui.send("T")
        focused("Table")
        ui.screenshot(artifacts, f"pane-hotkeys-{width}{'-plain' if args else ''}")
        ui.send("/twtzz")
        ui.wait("No matching rows")
        ui.send("\x1b")
        ui.send("w")
        focused("Text preview")
        ui.send("T")
        ui.send("\x1b")
        ui.send("e")
        ui.send("itw")
        assert "Birch field guidetw" in ui.text()
        ui.send("\x1b")
        ui.send("\x1b")
        ui.send("\r")
        ui.edit_closed()
        ui.switch_screen("Pane Mode")
        ui.wait("UI playground / Pane Mode")
        ui.send("w")
        focused("Text preview")
        ui.send(":sort")
        ui.wait("Commands · preview")
        assert "Sort by column" not in ui.text(), ui.text()
        ui.send("\x1b")
        ui.send("T")
        focused("Table")
        ui.send(":sort")
        ui.wait("Sort by column")
        ui.send("\x1b")
        ui.send("h")
        assert ui.screen.display[0].strip() == "UI playground / Pane Mode", ui.text()
        ui.switch_screen("Screen Mode")
        ui.wait("UI playground / Screen Mode")
        ui.quit()
    finally:
        ui.close()


def command_styles_workflow(binary, artifacts, width=120, args=()):
    ui = Session(binary, width, args)
    suffix = f"{width}{'-plain' if args else ''}"
    def input_on_border(title):
        title_y = next(y for y, row in enumerate(ui.screen.display) if title in row and "─" in row)
        y = ui.screen.cursor.y
        x = ui.screen.cursor.x
        assert y > title_y and y < ui.height - 1, ui.text()
        assert ui.screen.display[y][x-2:x] == ": ", ui.text()
        assert "└" in ui.screen.display[y] and "┘" in ui.screen.display[y], "Input must share the bottom border"
        if width >= 105:
            assert (x < width*65//100) == (title == "Table"), ui.text()
    def click_screen(mode):
        ui.switch_screen(mode)
    try:
        ui.wait("UI playground / Screen Mode")
        assert "Pane Mode" in ui.screen.display[1]
        ui.send(" j /Birch\r")
        ui.wait("2 marked (1 hidden)")
        ui.send(":sort")
        ui.wait("Screen commands")
        assert ui.screen.cursor.y == ui.height - 1, ui.text()
        assert ui.screen.display[-1].strip() == ": sort", ui.text()
        ui.screenshot(artifacts, f"screen-mode-commands-{suffix}")
        ui.send("\r/Pages descending\r\r")
        ui.wait("Sort: Pages ↓")
        ui.send("w:sort\r/Name ascending\r\r")
        ui.wait("Sort: Name ↑")
        ui.send("T")
        click_screen("Pane Mode")
        ui.wait("0 marked")
        ui.wait("24 visible")
        ui.screenshot(artifacts, f"pane-mode-idle-{suffix}")
        ui.send(":")
        ui.wait("Commands · table")
        input_on_border("Table")
        ui.send("sort")
        ui.screenshot(artifacts, f"pane-mode-records-{suffix}")
        ui.send("\r/Pages descending\r\r")
        ui.wait("Sort: Pages ↓")
        ui.send("w:")
        ui.wait("Commands · preview")
        input_on_border("Text preview")
        ui.send("sort")
        assert "Sort by column" not in ui.text(), ui.text()
        ui.send("\x15noSuchCommand")
        ui.wait("No matching rows")
        ui.screenshot(artifacts, f"pane-mode-preview-{suffix}")
        ui.send("\r")
        assert "Commands · preview" in ui.text()
        ui.send("\x1b")
        ui.wait("Sort: Pages")
        ui.switch_screen("Screen Mode")
        ui.wait("UI playground / Screen Mode")
        ui.wait("2 marked (1 hidden)")
        ui.wait("Sort: Name")
        ui.switch_screen("Pane Mode")
        ui.wait("UI playground / Pane Mode")
        ui.wait("Sort: Pages")
        click_screen("Screen Mode")
        ui.send("\x1b")
        ui.send("e")
        ui.send("i\x15Birch screen draft")
        ui.send("\x1b")
        ui.send(":wq\r")
        ui.edit_closed()
        click_screen("Pane Mode")
        assert "Birch screen draft" not in ui.text()
        ui.quit()
    finally:
        ui.close()


def input_placement_workflow(binary, artifacts, width=120, args=()):
    ui = Session(binary, width, args)
    suffix = f"{width}{'-plain' if args else ''}"
    def pane_bottom(title):
        for y, line in enumerate(ui.screen.display):
            if title in line and "─" in line:
                x = line.rfind("┌", 0, line.index(title))
                for bottom in range(y+1, ui.height):
                    if ui.screen.display[bottom][x] == "└":
                        right = ui.screen.display[bottom].index("┘", x)
                        return x+2, right-1, bottom
        raise AssertionError(ui.text())
    def prompt(prefix, expected):
        x, right, y = expected
        assert ui.screen.cursor.y == y, ui.text()
        line = ui.screen.display[y][x:right]
        if mode == "pane":
            prompt = " " + prefix + "  "
            assert line == prompt + "─" * (right - x - len(prompt)), ui.text()
        else:
            assert line.strip() == prefix, ui.text()
    try:
        ui.wait("24 visible")
        for mode in ("screen", "pane"):
            if mode == "pane":
                ui.switch_screen("Pane Mode")
                ui.wait("UI playground / Pane Mode")
            area = (0, width, ui.height-1) if mode == "screen" else pane_bottom("Table")
            x, right, y = area
            idle_line = ui.screen.display[y][x:right]
            assert not idle_line.strip("─ "), ui.text()
            borders = [(x,y,c) for y,line in enumerate(ui.screen.display) for x,c in enumerate(line) if c in "┌┐└┘"]
            ui.send("/" + "x" * (width + 20))
            assert ui.screen.cursor.y == y and x < ui.screen.cursor.x < right, ui.text()
            ui.screenshot(artifacts, f"{mode}-long-filter-{suffix}")
            ui.send("\x15d")
            prompt("/ d", area)
            assert all(ui.screen.display[y][x] == c for x,y,c in borders), ui.text()
            ui.screenshot(artifacts, f"{mode}-filter-{suffix}")
            ui.send("\x1b")
            ui.wait("24 visible")
            assert ui.screen.display[y][x:right] == idle_line, ui.text()
            ui.send("/guide\r")
            ui.wait("9 visible")
            assert ui.screen.display[y][x:right] == idle_line, ui.text()
            ui.send("/")
            prompt("/ guide", area)
            ui.send("\x15\r")
            ui.wait("24 visible")
            ui.send("\r")
            ui.wait("List")
            related_area = (0, width, ui.height-1) if mode == "screen" else pane_bottom("List")
            ui.send("/ginkgo")
            prompt("/ ginkgo", related_area)
            ui.send("\x1b")
            ui.send("h")
            ui.wait(f"UI playground / {mode.title()} Mode")
        for query in ("help", "back", "forward", "quit", "focus"):
            ui.send(":"+query)
            ui.wait("No matching rows")
            ui.send("\x1b")
        ui.send("w:scroll")
        ui.wait("Scroll down")
        ui.screenshot(artifacts, f"pane-commands-scoped-{suffix}")
        ui.send("\x1b")
        ui.send("?")
        ui.wait("Contextual help")
        ui.send("\x1b")
        ui.quit()
    finally:
        ui.close()


def command_names_workflow(binary, artifacts, width, args=()):
    ui = Session(binary, width, args)
    suffix = f"{width}" + ("-plain" if args else "")
    try:
        ui.wait("UI playground / Screen Mode")
        ui.send(":")
        ui.wait("clearSelection")
        for y, line in enumerate(ui.screen.display):
            if "editScreen" in line and "Form in screen pane" in line:
                assert not ui.screen.buffer[y][line.index("editScreen")].dim
                assert ui.screen.buffer[y][line.index("Form in screen pane")].dim
                break
        else:
            raise AssertionError(ui.text())
        ui.screenshot(artifacts, f"command-names-screen-{suffix}")
        ui.send("column")
        ui.wait("Sort by column")
        cell = ui.table_cell("Sort by column", focused=True)
        assert (cell.fg == "brightblack") if "--no-color" in args else cell.dim, cell
        ui.screenshot(artifacts, f"command-description-search-{suffix}")
        ui.send("\r/Pages descending\r\r")
        ui.wait("Sort: Pages ↓")
        ui.send(":editScreen\r")
        ui.wait("Edit record · Form")
        assert " / Edit record · Form" in ui.screen.display[0], ui.text()
        ui.send("h")
        ui.wait("UI playground / Screen Mode")
        ui.send(":floatingDetails\r")
        ui.wait("Floating record details")
        ui.send("\x1b")
        ui.switch_screen("Pane Mode")
        ui.wait("UI playground / Pane Mode")
        ui.send(":column")
        ui.wait("Sort by column")
        ui.screenshot(artifacts, f"command-names-pane-{suffix}")
        ui.send("\r/Type ascending\r\r")
        ui.wait("Sort: Type ↑")
        ui.send("w:scroll")
        ui.wait("scrollDown")
        ui.screenshot(artifacts, f"command-names-preview-{suffix}")
        ui.send("\x1b")
        ui.quit()
    finally:
        ui.close()


def contextual_help_workflow(binary, artifacts, width, args=()):
    ui = Session(binary, width, args)
    suffix = f"{width}" + ("-plain" if args else "")
    def chrome(mode, screen="Screen"):
        ui.settle()
        footer = ui.height - (2 if screen == "Screen" else 1)
        assert ui.screen.display[footer].strip() == mode, ui.text()
    def help_area():
        for y, line in enumerate(ui.screen.display):
            if "Contextual help" in line and "┌" in line:
                left, right = line.index("┌"), line.index("┐")
                for bottom in range(y+1, ui.height):
                    if ui.screen.display[bottom][left] == "└":
                        return left, right, y, bottom
        raise AssertionError(ui.text())
    def content():
        left, right, top, bottom = help_area()
        return "\n".join(line[left+1:right] for line in ui.screen.display[top+1:bottom])
    def focused():
        left, _, top, _ = help_area()
        cell = ui.screen.buffer[top][left]
        assert not cell.dim and (cell.fg == "default" if args else cell.fg == "magenta"), cell
    def prompt(value, screen):
        left, right, _, bottom = help_area()
        y = ui.height - 1 if screen == "Screen" else bottom
        line = ui.screen.display[y] if screen == "Screen" else ui.screen.display[y][left+2:right-1]
        if screen == "Pane":
            prompt = " / " + value + "  "
            assert line == prompt + "─" * (len(line) - len(prompt)), ui.text()
        else:
            assert line.strip() == "/ " + value, ui.text()
    try:
        ui.wait("24 visible")
        chrome("NORMAL")
        ui.screenshot(artifacts, f"quiet-chrome-{suffix}")
        for screen in ("Screen", "Pane"):
            if screen == "Pane":
                ui.switch_screen("Pane Mode")
                ui.wait("UI playground / Pane Mode")
            ui.send("/guide\r")
            ui.wait("9 visible")
            ui.send("?")
            ui.wait("Focused pane · Table")
            ui.settle()
            focused()
            top = content()
            for heading in ("Movement", "Selection", "Search & commands", "Display", "Editing"):
                assert heading in top, top
            assert "j / Down" in top, top
            ui.screenshot(artifacts, f"grouped-help-table-{screen.lower()}-{suffix}")
            ui.send("jjjjj")
            assert content() != top, "Row motions did not move help"
            ui.send("kkkkk")
            assert content() == top
            ui.send("\x04")
            assert content() != top, "Half-page scroll did not move help"
            ui.send("\x15")
            assert content() == top
            ui.send("\x1b[B")
            assert content() != top
            ui.send("\x1b[A")
            assert content() == top
            ui.send("G")
            assert "Application controls" in content() and "Quit playground" in content(), content()
            ui.screenshot(artifacts, f"grouped-help-end-{screen.lower()}-{suffix}")
            ui.send("gg")
            assert content() == top
            left, right, y, bottom = help_area()
            ui.send(f"\x1b[<65;{left+5};{y+5}M")
            assert content() != top, "Wheel did not scroll help"
            ui.send(f"\x1b[<64;{left+5};{y+5}M")
            assert content() == top
            ui.send(f"\x1b[<66;{left+5};{y+5}M")
            assert content() == top, "Horizontal wheel changed the view"
            ui.send("jjjjj")
            before_filter = content()
            ui.send("/no-such-action-xyz")
            ui.wait("No matching keybindings")
            focused()
            prompt("no-such-action-xyz", screen)
            ui.screenshot(artifacts, f"help-empty-{screen.lower()}-{suffix}")
            ui.send("\x1b")
            assert content() == before_filter, "Cancelled filter lost scroll position"
            ui.send("/Ctrl-d\r")
            assert "Half-page down" in content() and "Form in floating pane" not in content(), content()
            chrome("NORMAL", screen)
            ui.screenshot(artifacts, f"help-filtered-{screen.lower()}-{suffix}")
            ui.send("/")
            prompt("Ctrl-d", screen)
            ui.send("\x15Movement\r")
            assert "Next row" in content() and "Toggle mark" not in content(), content()
            ui.send("/\x15\r")
            assert content() == top
            ui.send("\x1b")
            ui.wait("9 visible")
            assert "Filter: guide" in ui.text(), "Help filter leaked into the table"
            chrome("NORMAL", screen)
        ui.send("w?")
        ui.wait("Focused pane · Text preview")
        focused()
        assert "Scroll down" in content() and "Next row" not in content(), content()
        ui.screenshot(artifacts, f"grouped-help-preview-{suffix}")
        ui.send("\x1b")
        ui.send("p?")
        ui.wait("Finish pane navigation")
        ui.send("\x1b")
        chrome("PANE", "Pane")
        ui.send("\x1b")
        ui.send("Te?")
        ui.wait("Focused pane · Name")
        assert "Save draft" in content() and "Sort by column" not in content(), content()
        ui.send("/Save draft\r")
        assert "Save draft" in content() and "Next field" not in content(), content()
        ui.send("\x1b")
        ui.wait("Edit record · Form")
        ui.send("\x1b")
        ui.edit_closed()
        ui.quit()
    finally:
        ui.close()


def scrolling_workflow(binary, artifacts, width):
    ui = Session(binary, width, rows=None)
    try:
        ui.wait("500 visible")
        for mode in ("Screen", "Pane"):
            if mode == "Pane":
                ui.switch_screen("Pane Mode")
                ui.wait("UI playground / Pane Mode")
            ui.wait("Row 1/500")
            assert ui.screen.display[1].strip() == "1 Screen Mode   2 Pane Mode"
            ui.send("G")
            ui.wait("Row 500/500")
            ui.table_cell("Sample record 00500", focused=True)
            ui.screenshot(artifacts, f"table-scroll-end-{mode.lower()}-{width}")
            ui.send("gg" + "j" * 250)
            ui.wait("Row 251/500")
            ui.table_cell("Sample record 00251", focused=True)
            ui.send(" ")
            ui.send("jk")
            ui.table_cell("Sample record 00251", focused=True, marked=True)
            ui.send("\x04")
            assert "Row 251/500" not in ui.text(), "Half-page motion did not scroll"
            ui.send("\x15")
            ui.wait("Row 251/500")
            ui.send("\r")
            ui.wait(f"UI playground / {mode} Mode / Sample record 00251")
            ui.wait("List")
            ui.send("h")
            ui.wait("Row 251/500")
            ui.table_cell("Sample record 00251", focused=True, marked=True)
            ui.screenshot(artifacts, f"table-scroll-middle-{mode.lower()}-{width}")
            ui.send("gg")
            ui.table_cell("Aster design notes", focused=True)
        ui.quit()
    finally:
        ui.close()


def wheel_scrolling_workflow(binary, artifacts, width=120, args=()):
    ui = Session(binary, width, args, rows=None)
    def pane(title):
        for top, line in enumerate(ui.screen.display):
            match = re.search(r"┌ " + re.escape(title) + r" [─┐]", line)
            if match:
                left = match.start()
                right = line.index("┐", match.end() - 1)
                for bottom in range(top+1, ui.height):
                    row = ui.screen.display[bottom]
                    if row[left] == "└" and row[right] == "┘":
                        return left, top, right, bottom
        raise AssertionError(f"Missing pane {title}:\n{ui.text()}")
    def content(title):
        left, top, right, bottom = pane(title)
        return "\n".join(row[left+1:right] for row in ui.screen.display[top+1:bottom])
    def wheel(title, direction=65, ticks=1):
        left, top, right, bottom = pane(title)
        ui.send(f"\x1b[<{direction};{left+4};{top+3}M" * ticks)
    def focused(title):
        left, top, _, _ = pane(title)
        if not args:
            assert ui.screen.buffer[top][left].fg == 'magenta', ui.text()
    try:
        ui.wait("500 visible")
        ui.send(" ")
        before = content("Table")
        assert "┃" in before
        wheel("Table", ticks=20)
        assert content("Table") != before
        ui.wait("1 marked")
        focused("Table")
        preview = content("Text preview")
        assert "┃" in preview
        wheel("Text preview", ticks=4)
        assert content("Text preview") != preview
        focused("Table")
        ui.screenshot(artifacts, f"wheel-table-preview-{width}{'-plain' if args else ''}")
        before, header = content("Table"), ui.screen.display[0]
        wheel("Table", 66, 2); wheel("Table", 67, 2)
        assert content("Table") == before and ui.screen.display[0] == header
        ui.send("?")
        ui.wait("Contextual help")
        help_before = content("Contextual help")
        wheel("Contextual help", ticks=3)
        assert content("Contextual help") != help_before
        ui.send("\x1b[<65;1;2M" * 10)
        ui.send("\x1b")
        assert content("Table") == before, 'Wheel reached behind help'
        ui.send("e")
        ui.wait("Description")
        before = content("Description")
        assert "┃" in before
        wheel("Description", ticks=2)
        assert content("Description") != before
        focused("Name")
        ui.screenshot(artifacts, f"wheel-textarea-{width}{'-plain' if args else ''}")
        ui.send("\x1b")
        ui.edit_closed()
        ui.send("f")
        ui.wait("Find records")
        before = content("Results")
        wheel("Results", ticks=8)
        assert content("Results") != before
        ui.wait("INSERT")
        if width >= 120:
            before = content("Preview")
            wheel("Preview", ticks=3)
            assert content("Preview") != before
            focused("Search")
        ui.screenshot(artifacts, f"wheel-picker-{width}{'-plain' if args else ''}")
        ui.send("\x1b"); ui.send("\x1b")
        ui.wait("500 visible")
        ui.send("/aster\r")
        assert "┃" not in content("Table"), 'Fitting table retained a scroll marker'
        ui.quit()
    finally:
        ui.close()


def column_sort_workflow(binary, artifacts, width=120, args=()):
    ui = Session(binary, width, args)
    def choose(query):
        ui.send("s")
        ui.wait("Sort by column")
        ui.send("/" + query + "\r")
        assert "Sort by column" in ui.text(), "Enter should keep the list filter"
        ui.send("\r")
        assert "Sort by column" not in ui.text(), ui.text()
    try:
        ui.wait("24 visible")
        assert "Group:" not in ui.text()
        ui.send(" ")
        ui.send("s")
        ui.wait("Sort by column")
        top = next(y for y,line in enumerate(ui.screen.display) if "Sort by column" in line)
        left = ui.screen.display[top].index("┌")
        right = ui.screen.display[top].index("┐")
        bottom = next(y for y in range(top+1, ui.height) if ui.screen.display[y][left] == "└")
        content = "\n".join(line[left:right+1] for line in ui.screen.display[top:bottom+1])
        assert all(label not in content for label in ("Preview", "Search", "Results", "marked")), content
        assert "NORMAL" in "\n".join(ui.screen.display[-2:]), ui.text()
        ui.table_cell("Name   ↑  ascending", focused=True)
        ui.screenshot(artifacts, f"sort-choices-{width}{'-plain' if args else ''}")
        ui.send("j")
        ui.table_cell("Name   ↓  descending", focused=True)
        ui.send("/no-such-option")
        ui.wait("No matching rows")
        ui.send("\r\r")
        assert "Sort by column" in ui.text(), "No match must not choose an option"
        ui.send("/\x15Pages\rj")
        ui.table_cell("Pages  ↓  descending", focused=True)
        ui.send("/")
        assert "/ Pages" in ui.text(), "Reopening filter lost its query"
        ui.send("no-such-option")
        ui.wait("No matching rows")
        ui.send("\x1b")
        ui.table_cell("Pages  ↓  descending", focused=True)
        ui.send("h")
        ui.wait("Sort: Name ↑")
        ui.table_cell("Aster design notes", focused=True)
        ui.wait("1 marked")
        ui.send("sjl")
        ui.wait("Sort: Name ↓")
        choose("Name ascending")
        current = "Aster design notes"
        for query, label, first in (
            ("Pages descending", "Pages ↓", "Sample record 00020"),
            ("Pages ascending", "Pages ↑", "Aster design notes"),
            ("Type descending", "Type ↓", "Sample record 00021"),
            ("Type ascending", "Type ↑", "Aster design notes"),
            ("Name descending", "Name ↓", "Sample record 00024"),
            ("Name ascending", "Name ↑", "Aster design notes"),
        ):
            choose(query)
            ui.wait("Sort: " + label)
            ui.table_cell(current, focused=True)
            ui.wait("1 marked")
            ui.send("gg")
            ui.table_cell(first, focused=True)
            current = first
        choose("Pages descending")
        ui.send("/guide\r")
        ui.wait("Sort: Pages ↓"); ui.wait("9 visible")
        ui.screenshot(artifacts, f"sorted-filtered-{width}{'-plain' if args else ''}")
        ui.send("/\x15\r")
        choose("Name ascending"); ui.send("ggl")
        ui.wait("List")
        ui.send("s"); ui.wait("Sort by column")
        ui.send("/Pages descending\r\rgg")
        ui.table_cell("Sample record 00019", focused=True)
        ui.screenshot(artifacts, f"sorted-related-{width}{'-plain' if args else ''}")
        ui.send("l"); ui.history_back()
        ui.wait("Sort: Pages ↓")
        ui.table_cell("Sample record 00019", focused=True)
        ui.send("h")
        ui.wait("Sort: Name ↑"); ui.wait("1 marked")
        ui.switch_screen("Pane Mode")
        ui.wait("UI playground / Pane Mode")
        choose("Type descending")
        ui.wait("Sort: Type ↓")
        ui.send("s")
        ui.table_cell("Type   ↓  descending", focused=True)
        ui.send("/Pages")
        ui.screenshot(artifacts, f"sort-filter-pane-{width}{'-plain' if args else ''}")
        ui.send("\x1b")
        ui.table_cell("Type   ↓  descending", focused=True)
        ui.send("\x1b")
        ui.switch_screen("Screen Mode")
        ui.wait("Sort: Name ↑"); ui.wait("1 marked")
        ui.quit()
    finally:
        ui.close()


def width_and_large_list(binary, artifacts, width, plain):
    name = "large" if width == 120 else "monochrome" if plain else "narrow"
    args = ("--rows", "10000") if width == 120 else ("--no-color", "--no-mouse") if plain else ()
    ui = Session(binary, width, args)
    try:
        ui.wait("UI playground")
        ui.send("G")
        ui.screenshot(artifacts, name)
        if name == "large":
            start = time.monotonic()
            ui.send("ggG")
            assert time.monotonic()-start < 2, "Jump navigation blocks on data size"
        ui.send("f")
        ui.wait("Find records")
        ui.screenshot(artifacts, name+"-picker")
        ui.send("\x1b")
        ui.send("\x1b")
        ui.quit()
    finally:
        ui.close()


def word_delete_workflow(binary, artifacts, width=120):
    for mode, backspace in [("Screen Mode", "\x1b\x7f"), ("Pane Mode", "\x1b\x08")]:
        ui = Session(binary, width)
        try:
            ui.wait("24 visible")
            ui.switch_screen(mode)
            ui.send("/Birch extra")
            ui.wait("No matching rows")
            ui.send(backspace)
            ui.wait("1 visible")
            assert "FILTER" in ui.text() and "extra" not in ui.text(), ui.text()
            ui.send("\r/\x17\r")
            ui.wait("24 visible")
            ui.send(":sort extra")
            ui.wait("No matching rows")
            ui.send(backspace)
            ui.wait("Sort by column")
            assert ": sort" in ui.text() and "extra" not in ui.text(), ui.text()
            ui.send("\r")
            ui.wait("Name   ↑  ascending")
            ui.send("\x1b")
            ui.send("ei\x15Renamed extra")
            ui.send(backspace)
            assert "Renamed " in ui.text() and "extra" not in ui.text(), ui.text()
            ui.send("record\rjji\x01\x0bFirst line\rSecond extra")
            ui.wait("Second extra")
            ui.send(backspace)
            ui.send("word")
            assert "First line" in ui.text() and "Second word" in ui.text(), ui.text()
            assert "extra" not in ui.text()
            ui.screenshot(artifacts, f"word-delete-{mode.split()[0].lower()}-{width}")
            ui.send("\x1b")
            ui.send("s")
            ui.wait("Saved ·")
            ui.send("\x1b")
            ui.edit_closed()
            ui.wait("Renamed record")
            ui.quit()
        finally:
            ui.close()



def row_click_workflow(binary, artifacts, width=120):
    ui = Session(binary, width)
    def click_text(text, button=0, wait=True):
        for y, line in enumerate(ui.screen.display):
            if text in line:
                x = line.index(text)
                ui.send(f"\x1b[<{button};{x+1};{y+1}M\x1b[<{button};{x+1};{y+1}m")
                if wait:
                    ui.settle(0.2)
                return
        raise AssertionError(f"Missing click target {text!r}:\n{ui.text()}")
    def page(name=None):
        expected = "UI playground / Screen Mode" + (" / " + name if name else "")
        assert ui.screen.display[0].strip() == expected, ui.text()
    try:
        ui.wait("24 visible")
        click_text("Table")
        click_text("Name")
        page()
        for button in (2, 4, 32):
            click_text("Birch field guide", button)
            page()
        click_text("Birch field guide", wait=False)
        page()
        ui.table_cell("Birch field guide", focused=True)
        ui.wait("UI playground / Screen Mode / Birch field guide")
        ui.settle()
        page("Birch field guide")
        click_text("Elm reference")
        page("Elm reference")
        ui.send("hh")
        page()
        ui.table_cell("Birch field guide", focused=True)
        click_text("Cedar patterns", wait=False)
        ui.send("\x1b")
        ui.settle(0.3)
        page()
        ui.table_cell("Cedar patterns", focused=True)
        click_text("Birch field guide", wait=False)
        ui.send("j")
        ui.settle(0.3)
        page()
        ui.table_cell("Cedar patterns", focused=True)
        ui.send(" ")
        ui.send("/guide")
        click_text("Delta sketches")
        page("Delta sketches")
        ui.screenshot(artifacts, f"row-click-detail-{width}")
        ui.send("h")
        page()
        ui.wait("9 visible")
        ui.wait("1 marked")
        ui.table_cell("Delta sketches", focused=True)
        ui.send("/\x15\rs")
        ui.wait("Sort by column")
        # A modal must not let clicks reach the underlying table.
        ui.send("\x1b[<0;3;7M\x1b[<0;3;7m")
        ui.wait("Sort by column")
        click_text("Pages  ↓")
        ui.wait("Sort: Pages ↓")
        page()
        ui.send("gg")
        click_text("Sample record 00019")
        page("Sample record 00019")
        ui.send("hG")
        click_text("Aster design notes")
        page("Aster design notes")
        ui.send("h:sort")
        click_text("Sort by column")
        ui.wait("Sort by column")
        ui.send("\x1b")
        page()
        ui.screenshot(artifacts, f"row-click-table-{width}")
        ui.quit()
    finally:
        ui.close()
    ui = Session(binary, width, ("--no-mouse",))
    try:
        ui.wait("24 visible")
        click_text("Birch field guide")
        page()
        ui.table_cell("Aster design notes", focused=True)
        ui.quit()
    finally:
        ui.close()



def goto_workflow(binary, artifacts, width=120, args=()):
    ui = Session(binary, width, args)
    suffix = f"{width}" + ("-plain" if args else "")
    def page(name="Screen", title=None):
        ui.settle()
        expected = f"UI playground / {name} Mode" + (f" / {title}" if title else "")
        assert ui.screen.display[0].strip() == expected, ui.text()
        if title and not args:
            assert ui.screen.buffer[1][2].fg != "magenta"
            assert ui.screen.buffer[1][18].fg != "magenta"
    try:
        ui.wait("24 visible")
        ui.send(":goto")
        ui.wait("Go to a screen")
        assert "record <id>" not in ui.text()
        ui.send("\r")
        ui.wait("Goto · destinations")
        ui.wait("record <id>")
        assert "record 18" not in ui.text()
        ui.screenshot(artifacts, f"goto-definitions-{suffix}")
        ui.send("rec\t")
        ui.wait(": goto record")
        ui.send("18")
        ui.wait("record 18")
        ui.screenshot(artifacts, f"goto-record-completion-{suffix}")
        ui.send("\r")
        page(title="Sample record 00018")
        ui.send(":goto record 19\r")
        page(title="Sample record 00019")
        ui.history_back()
        page(title="Sample record 00018")
        for query, error in (("record 999", "Record 999 was not found"), ("record 0", "positive whole number"), ("record abc", "positive whole number"), ("record 18 extra", "Use goto record <id>")):
            ui.send(":goto " + query + "\r")
            ui.wait(error)
            page(title="Sample record 00018")
            ui.screenshot(artifacts, f"goto-error-{suffix}")
            ui.send("\x1b")
        ui.send(":goto record 18\r")
        page(title="Sample record 00018")
        ui.send("h")
        page()
        ui.send(":goto paneMode \r")
        page("Pane")
        ui.send(":goto record Ginkgo\t")
        ui.wait(": goto record 7")
        ui.send("\r")
        page("Pane", "Ginkgo journal")
        ui.send(":goto editRecord 7\r")
        page("Pane", "Ginkgo journal / Edit record · Form")
        ui.send("i\x15Renamed Ginkgo")
        ui.send("\x1b")
        ui.send(":goto screenMode\r")
        page()
        ui.history_back()
        page("Pane", "Ginkgo journal / Edit record · Form")
        ui.wait("Renamed Ginkgo")
        ui.send(":wq\r")
        page("Pane", "Renamed Ginkgo")
        ui.send(":goto record Renamed\t")
        ui.wait(": goto record 7")
        ui.wait("Renamed Ginkgo")
        ui.screenshot(artifacts, f"goto-renamed-record-{suffix}")
        ui.send("\r")
        page("Pane", "Renamed Ginkgo")
        ui.send(":goto screenMode\r:goto record 7\r")
        page("Screen", "Ginkgo journal")
        ui.send("1")
        page()
        ui.history_back()
        page("Screen", "Ginkgo journal")
        ui.send(":goto record 1")
        ui.send("\x1b[B\t")
        ui.wait(": goto record 10")
        ui.send("\r")
        page("Screen", "Juniper manual")
        ui.quit()
    finally:
        ui.close()


def history_workflow(binary, artifacts, width=120, args=()):
    ui = Session(binary, width, args)
    suffix = f"{width}" + ("-plain" if args else "")
    def page(title=None):
        ui.settle()
        expected = "UI playground / Screen Mode" + (f" / {title}" if title else "")
        assert ui.screen.display[0].strip() == expected, ui.text()
    def history(command="h"):
        ui.send(":" + command + "\r")
        ui.wait("History · newest first")
        ui.wait("Current")
        ui.settle()
    def choose(query):
        ui.send("/" + query + "\r")
        ui.send("\r")
    try:
        ui.wait("24 visible")
        history()
        ui.screenshot(artifacts, f"history-root-{suffix}")
        ui.send("\r")
        page()
        ui.send("h")
        page()
        ui.send(":goto record 18\r:goto record 19\r")
        page("Sample record 00019")
        history("history")
        ui.screenshot(artifacts, f"history-visits-{suffix}")
        ui.send("/no such visit\r")
        ui.wait("No matching rows")
        ui.send("\x1b")
        page("Sample record 00019")
        history()
        choose("00018")
        page("Sample record 00018")
        history()
        ui.wait("Sample record 00019")
        ui.screenshot(artifacts, f"history-forward-retained-{suffix}")
        choose("00019")
        page("Sample record 00019")
        ui.send(":goto editRecord 19\ri\x15Draft retained")
        ui.send("\x1b")
        history()
        choose("00018")
        page("Sample record 00018")
        history()
        choose("Edit record")
        page("Sample record 00019 / Edit record · Form")
        ui.wait("Draft retained")
        history()
        choose("00018")
        ui.send(":goto record 20\r")
        ui.wait("unsaved screen")
        ui.screenshot(artifacts, f"history-draft-protected-{suffix}")
        ui.send("\x1b")
        history()
        choose("Edit record")
        ui.send("s")
        history()
        choose("00018")
        ui.send(":goto record 20\r")
        page("Sample record 00020")
        history()
        assert "Sample record 00019" not in ui.text()
        assert "Edit record · Form" not in ui.text()
        ui.send("\x1b")
        for record in range(1, 25):
            ui.send(f":goto record {record}\r")
        history()
        ui.send("G")
        ui.wait("Screen Mode")
        ui.screenshot(artifacts, f"history-scrolled-{suffix}")
        ui.send("/00021\r")
        ui.wait("Sample record 00021")
        if not args:
            y, line = next((y, line) for y, line in enumerate(ui.screen.display) if "Sample record 00021" in line)
            x = line.index("Sample record 00021")
            ui.send(f"\x1b[<0;{x+1};{y+1}M\x1b[<0;{x+1};{y+1}m")
            ui.settle(0.25)
        else:
            ui.send("\r")
        page("Sample record 00021")
        ui.send(":goto paneMode\r:goto record 21\r")
        ui.wait("UI playground / Pane Mode / Sample record 00021")
        history()
        ui.screenshot(artifacts, f"history-cross-screen-{suffix}")
        choose("Screen Mode record 21")
        page("Sample record 00021")
        ui.quit()
    finally:
        ui.close()


def period_workflow(binary, artifacts, width=120, args=()):
    ui = Session(binary, width, args=args)
    try:
        ui.wait("UI playground")
        ui.send(":period\r"); ui.wait("Reference year 2026")
        ui.wait("All history ▾")
        ui.screenshot(artifacts, f"period-compact-{width}-{'plain' if args else 'color'}")
        ui.send("\t\r\x1b[Hj"); ui.wait("2026-08-01 → 2026-08-31")
        ui.screenshot(artifacts, f"period-preset-focus-{width}")
        ui.send("\r"); ui.wait("Last month")
        assert "Applied period" not in ui.text()
        ui.send("a"); ui.wait("Applied period"); ui.wait("2026-08-01 → 2026-08-31")
        ui.send("\x1b"); ui.send(":period\r"); ui.wait("Reference year 2026"); ui.wait("Last month ▾")
        ui.send("\x15Nov - Feb"); ui.wait("Start is after end")
        ui.send("\x1b"); ui.send(":wq\r"); ui.wait("Start is after end")
        ui.send("i")
        ui.screenshot(artifacts, f"period-invalid-{width}")
        ui.send("\x1b"); ui.send("\x1b"); ui.send(":period\r")
        ui.wait("2026-08-01 → 2026-08-31")
        ui.send("\x15Jun - Nov 2025"); ui.wait("2025-06-01 → 2025-11-30")
        ui.send("\x1b"); ui.send(":"); ui.wait("Save and close")
        ui.screenshot(artifacts, f"period-save-command-{width}-{'plain' if args else 'color'}")
        ui.send("w\r"); ui.wait("Reference year 2026")
        assert "Applied period" not in ui.text()
        ui.send("\x1b"); ui.send(":period\r"); ui.wait("2025-06-01 → 2025-11-30")
        ui.send("\x1b"); ui.send(":wq\r"); ui.wait("Applied period")
        ui.send("\x1b"); ui.send(":period\r"); ui.wait("Custom range")
        def click(text):
            y, line = next((y, line) for y, line in enumerate(ui.screen.display) if text in line)
            x = line.index(text) + 1
            ui.send(f"\x1b[<0;{x};{y+1}M\x1b[<0;{x};{y+1}m")
        click("Custom range"); ui.wait("This month")
        ui.send("jjjjj"); ui.wait("Last year")
        click("Last year"); ui.wait("2025-01-01 → 2025-12-31")
        assert "Applied period" not in ui.text()
        click("apply"); ui.wait("Applied period"); ui.wait("2025-01-01 → 2025-12-31")
        ui.send("\x1b"); ui.send(":period\r"); ui.wait("expression")
        ui.send("\x1b"); ui.send("?"); ui.wait("period help"); ui.wait("Apply period")
        ui.send("/preset\r"); ui.wait("Open / next preset")
        ui.screenshot(artifacts, f"period-help-{width}")
        ui.send("\x1b"); ui.send("\x1b"); ui.quit()
    finally:
        ui.close()


def registered_cases():
    result = []
    two_styles = ((120, False), (80, True))
    all_styles = ((80, False), (120, False), (80, True))
    for name, run, variants in [
        ("period", period_workflow, all_styles),        ("history", history_workflow, two_styles), ("goto", goto_workflow, two_styles),
        ("screen-navigation", screen_navigation_workflow, two_styles),
        ("command-names", command_names_workflow, all_styles), ("help", contextual_help_workflow, all_styles),
        ("wheel-scrolling", wheel_scrolling_workflow, two_styles), ("column-sort", column_sort_workflow, two_styles),
        ("form-save", form_save_workflow, ((80, False), (120, False))),
        ("pane-footer", pane_footer_workflow, ((80, False), (120, False))),
        ("form-controls", form_controls_workflow, all_styles), ("pane-hotkeys", pane_hotkeys_workflow, all_styles),
        ("command-styles", command_styles_workflow, all_styles), ("input-placement", input_placement_workflow, all_styles),
    ]:
        result += cases(name, lambda b, a, w, p, run=run: run(b, a, w, ("--no-color",) if p else ()), variants)
    for name, run in [("row-click", row_click_workflow), ("navigation", navigation_workflow),
                      ("panes", pane_workflow), ("editor", editing_workflow),
                      ("selected-edit", selected_edit_workflow), ("scrolling", scrolling_workflow)]:
        result += cases(name, lambda b, a, w, p, run=run: run(b, a, w))
    result += cases("word-delete", lambda b, a, w, p: word_delete_workflow(b, a, w), ((120, False),))
    result += cases("interaction", lambda b, a, w, p: workflow(b, a), ((120, False),))
    result += cases("chart-navigation", lambda b, a, w, p: chart_navigation_workflow(b, a), ((120, False),))
    result += cases("list-size", width_and_large_list, ((80, False), (80, True), (120, False)))
    return result


if __name__ == "__main__":
    run_suite("playground", registered_cases(), "target/debug/examples/playground",
              ["cargo", "build", "--locked", "-p", "myr", "--all-features", "--example", "playground"])
