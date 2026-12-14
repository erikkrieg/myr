"""Configured geometry composed with native panes, input, goto and history."""
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
from test_support.terminal import Session
from test_support.runner import cases, run_suite


def spans_workflow(binary, artifacts, width=120, plain=False):
    import fcntl
    import os
    import shlex
    import signal
    import struct
    import termios

    with TemporaryDirectory(prefix="layout-spans-") as directory:
        root = Path(directory)
        config = root / "user.myr"
        untouched = "// Keep this pane override.\npane table {title:'records'}\n"
        config.write_text("app {startScreen:'Spans'}\n" + untouched)
        editor = root / "editor.py"
        editor.write_text('''from pathlib import Path
import sys
buffer = Path(sys.argv[-1])
text = buffer.read_text()
assert '"table" "table" "notes"' in text
assert 'rows < 18' in text
text = text.replace('"title": "Spans"', '"title": "Edited spans"')
text = text.replace('"table" "table" "notes"', '"table" "notes" "notes"')
text = text.replace('"table" "table" "summary"', '"table" "summary" "summary"')
buffer.write_text(text)
''')
        env = {"TUI_EDITOR_MODE": "suspend", "EDITOR": shlex.join([sys.executable, str(editor)]),
               "NO_COLOR": "1" if plain else None}
        ui = Session(binary, width, ("--user-config", str(config)), env_overrides=env)
        try:
            ui.wait("Layout playground / Spans")
            ui.send(":panes\r/table\r\r/012\r")
            ui.wait("Filter: 012")
            ui.send(":panes\r/notes\r\r")
            ui.send("iRetained draft. \x1b")
            ui.wait("Retained draft.")
            ui.wait("NORMAL")
            ui.screenshot(artifacts, f"layout-spans-before-{width}", scale=2)
            ui.send(":editScreenConfig\r")
            ui.wait("Layout playground / Edited spans")
            ui.wait("Filter: 012")
            ui.wait("Retained draft.")
            assert untouched in config.read_text()
            assert '"table" "notes" "notes"' in config.read_text()
            assert 'rows < 18' in config.read_text()
            # Insert still reaches the focused note after the layout is replaced.
            ui.send("iKept. \x1b")
            ui.wait("Kept.")
            ui.screenshot(artifacts, f"layout-spans-edited-{width}", scale=2)
            ui.width = 80
            ui.screen.resize(lines=ui.height, columns=80)
            fcntl.ioctl(ui.slave, termios.TIOCSWINSZ, struct.pack("HHHH", ui.height, 80, 0, 0))
            os.killpg(ui.process.pid, signal.SIGWINCH)
            ui.settle()
            assert "Retained draft." not in ui.text()
            ui.send(":panes\r")
            ui.wait("Omitted · opens floating")
            ui.send("/notes\r\r")
            ui.wait("Kept.")
            ui.screenshot(artifacts, f"layout-spans-omitted-{width}", scale=2)
            ui.send("\x1b")
            ui.settle()
            ui.send(":history\r")
            ui.wait("History")
            ui.settle()
            assert sum("Edited spans" in line for line in ui.screen.display) == 2, ui.text()
            ui.send("\x1b")
            ui.quit()
        finally:
            ui.close()


def workflow(binary, artifacts, width=120, plain=False):
    ui = Session(binary, width, ("--rust-defaults",), env_overrides={"NO_COLOR": "1" if plain else None})
    try:
        ui.wait("Layout playground / Overview")
        ui.wait("Sample 001")
        assert ("Application-provided content" in ui.text()) == (width >= 100)
        ui.screenshot(artifacts, f"layout-rust-{width}-{'plain' if plain else 'color'}")
        ui.send("jj/012\r")
        ui.wait("Filter: 012")
        ui.send(":goto Table only\r")
        ui.wait("Layout playground / Table only")
        ui.wait("Sort: Name ↓")
        ui.send(":history\r/Overview\r\r")
        ui.wait("Layout playground / Overview")
        ui.wait("Filter: 012")
        ui.send("?")
        ui.wait("Contextual help")
        ui.send("\x1b")
        ui.quit()
    finally:
        ui.close()



def resize(ui, cols, rows=None):
    import fcntl
    import os
    import signal
    import struct
    import termios

    ui.width, ui.height = cols, rows or ui.height
    ui.screen.resize(lines=ui.height, columns=cols)
    fcntl.ioctl(ui.slave, termios.TIOCSWINSZ, struct.pack("HHHH", ui.height, cols, 0, 0))
    os.killpg(ui.process.pid, signal.SIGWINCH)
    ui.settle()


def compact_spans_workflow(binary, artifacts, width=60, plain=True):
    with TemporaryDirectory(prefix="layout-compact-") as directory:
        config = Path(directory) / "user.myr"
        config.write_text("app {startScreen:'Spans'}")
        for origin, args in (("rust", ("--rust-defaults",)), ("embedded", ())):
            ui = Session(binary, width, (*args, "--user-config", str(config)), height=17,
                         env_overrides={"NO_COLOR": "1" if plain else None})
            try:
                ui.wait("60 columns × 17 rows")
                ui.wait("Sample 001")
                ui.send("/012\r")
                ui.wait("Filter: 012")
                ui.table_cell("Sample 012", focused=True)
                ui.wait("1 visible sample")
                ui.screenshot(artifacts, f"compact-spans-{origin}-{width}")
                ui.send(":panes\r/notes\r\r")
                ui.wait("Application-provided")
                ui.send("iKept ")
                ui.wait("Kept")
                ui.send("\x1b")
                ui.wait("NORMAL")
                ui.send("\x1b")
                ui.wait("Filter: 012")
                assert "Kept" not in ui.text(), ui.text()
                for cols, rows in [(70, 17), (90, 18), (60, 14), (30, 8), (60, 17)]:
                    resize(ui, cols, rows)
                    ui.wait("Sample 012")
                    ui.table_cell("Sample 012", focused=True)
                    assert ("Kept" in ui.text()) == (cols >= 70), ui.text()
                ui.wait("60 columns × 17 rows")
                ui.quit()
            finally:
                ui.close()


def pane_access_workflow(binary, artifacts, width=120, plain=False):
    for origin, args in (("rust", ("--rust-defaults",)), ("embedded", ("--no-user-config",))):
        ui = Session(binary, width, args, env_overrides={"NO_COLOR": "1" if plain else None})
        try:
            ui.wait("Layout playground / Overview")
            ui.send("/012\r")
            ui.wait("Filter: 012")
            resize(ui, 80)
            ui.send(":panes\r")
            ui.wait("Omitted · opens floating")
            ui.screenshot(artifacts, f"panes-chooser-{origin}-{'plain' if plain else 'color'}", scale=2)
            ui.send("/notes\r\r")
            ui.wait("Application-provided content")
            ui.send("iDraft retained. ")
            ui.wait("Draft retained.")
            ui.wait("INSERT")
            resize(ui, 120)
            ui.wait("Draft retained.")
            assert ui.text().count("Application-provided content") == 1
            ui.screenshot(artifacts, f"panes-floating-{origin}-{'plain' if plain else 'color'}", scale=2)
            ui.send("\x1b")
            ui.wait("NORMAL")
            ui.send("\x1b")
            ui.settle()
            ui.wait("Filter: 012")
            assert "Draft retained." in ui.text()
            resize(ui, 80)
            assert "Draft retained." not in ui.text()
            ui.send(":panes\r/notes\r\r")
            ui.wait("Draft retained.")
            ui.send("\x1b")
            ui.settle()
            ui.send(":history\r")
            ui.wait("History")
            ui.settle()
            assert sum("Overview" in line for line in ui.screen.display) == 2, ui.text()
            ui.send("\x1b")
            ui.quit()
        finally:
            ui.close()



def screen_floating_workflow(binary, artifacts, width=120, plain=False):
    import fcntl
    import os
    import signal
    import struct
    import termios

    for origin, args in (("rust", ("--rust-defaults",)), ("embedded", ())):
        with TemporaryDirectory(prefix="layout-floating-") as directory:
            config = Path(directory) / "user.myr"
            config.write_text("app {startScreen:'Floating'}")
            ui = Session(binary, width, (*args, "--user-config", str(config)),
                         env_overrides={"NO_COLOR": "1" if plain else None})
            try:
                ui.wait("Layout playground / Floating")
                assert "Application-provided content" not in ui.text()
                ui.send("/012\r ")
                ui.wait("Filter: 012")
                ui.send(":panes\r")
                ui.wait("Floating")
                ui.send("/notes\r\r")
                ui.wait("Application-provided content")
                ui.send("iRetained draft. ")
                ui.wait("INSERT")
                for cols in (80, 120):
                    ui.width = cols
                    ui.screen.resize(lines=ui.height, columns=cols)
                    fcntl.ioctl(ui.slave, termios.TIOCSWINSZ, struct.pack("HHHH", ui.height, cols, 0, 0))
                    os.killpg(ui.process.pid, signal.SIGWINCH)
                    ui.settle()
                    ui.wait("Retained draft.")
                    assert ui.text().count("Application-provided content") == 1
                ui.screenshot(artifacts, f"screen-floating-{origin}-{width}", scale=2)
                config.write_text("screen Floating {floating:[], title:'Grid reloaded'} [table notes]")
                ui.settle(.4)
                assert "Grid reloaded" not in ui.text()
                ui.send("\x1b")
                ui.wait("Grid reloaded")
                ui.wait("Retained draft.")
                assert ui.text().count("Application-provided content") == 1
                ui.send("\x1b")
                ui.settle()
                ui.wait("Retained draft.")
                ui.wait("Filter: 012")
                ui.screenshot(artifacts, f"screen-floating-to-grid-{origin}-{width}", scale=2)
                config.write_text("screen Floating {title:'Float reloaded'}")
                ui.wait("Float reloaded")
                ui.settle()
                assert "Retained draft." not in ui.text()
                ui.send(":panes\r/notes\r\r")
                ui.wait("Retained draft.")
                config.write_text("screen Floating {floating:['table']}")
                ui.wait("Configuration error")
                ui.wait("Retained draft.")
                config.write_text("screen Floating {title:'Recovered'}")
                ui.wait("Layout playground / Recovered")
                ui.wait("Retained draft.")
                ui.send("\x1b")
                ui.settle()
                ui.wait("Filter: 012")
                ui.send(":history\r")
                ui.wait("History")
                ui.settle()
                assert sum("Recovered" in line for line in ui.screen.display) == 2, ui.text()
                ui.send("\x1b")
                ui.quit()
            finally:
                ui.close()


def application_workflow(binary, artifacts, width=120, plain=False):
    import shlex
    import time
    with TemporaryDirectory(prefix="layout-app-") as directory:
        root = Path(directory)
        config = root / "user.myr"
        sibling = "\n// unchanged pane override\npane table {title:'my records'}\n"
        config.write_text("app {startScreen:'Spans', banner:'Initial workspace'}" + sibling)
        editor = root / "editor.py"
        editor.write_text("""from pathlib import Path
import sys
buffer = Path(sys.argv[-1])
text = buffer.read_text()
assert 'app {' in text and 'screen ' not in text and 'pane ' not in text
buffer.write_text(text.replace('Live workspace', 'Edited workspace'))
""")
        env = {"NO_COLOR": "1" if plain else None, "TUI_EDITOR_MODE": "suspend",
               "EDITOR": shlex.join([sys.executable, str(editor)])}
        ui = Session(binary, width, ("--user-config", str(config)), env_overrides=env)
        try:
            ui.wait("Initial workspace / Spans")
            ui.send("/012\r")
            ui.wait("Filter: 012")
            config.write_text("app {startScreen:'Table only', banner:'Live workspace'}" + sibling)
            ui.wait("Live workspace / Spans")
            ui.wait("Filter: 012")
            for invalid in ("app {startScreen:'missing', banner:'Wrong'}", "app {banner:42}"):
                config.write_text(invalid + sibling)
                ui.wait("Configuration error")
                assert "Live workspace / Spans" in ui.text()
                assert "Filter: 012" in ui.text()
                config.write_text("app {startScreen:'Table only', banner:'Live workspace'}" + sibling)
                deadline = time.monotonic() + 5
                while "Configuration error" in ui.text():
                    assert time.monotonic() < deadline, ui.text()
                    ui.pump()
            ui.send(":editAppConfig\r")
            ui.wait("Edited workspace / Spans")
            ui.wait("Filter: 012")
            assert config.read_text().endswith(sibling)
            ui.screenshot(artifacts, f"layout-app-{width}", scale=2)
            ui.quit()
        finally:
            ui.close()
        ui = Session(binary, width, ("--user-config", str(config)), env_overrides=env)
        try:
            ui.wait("Edited workspace / Table only")
            ui.wait("Sort: Name ↓")
            ui.quit()
        finally:
            ui.close()


def help_workflow(binary, artifacts, width=120, plain=False):
    with TemporaryDirectory(prefix="layout-help-") as directory:
        ui = Session(binary, width, ("--no-watch", "--user-config", str(Path(directory) / "ui.myr")),
                     env_overrides={"NO_COLOR": "1" if plain else None})
        try:
            ui.wait("Sample 001")
            ui.send("?")
            ui.wait("Contextual help")
            ui.send("/Configuration\r")
            ui.wait("Focused pane")
            ui.wait(":editPaneConfig")
            ui.screenshot(artifacts, f"layout-config-help-{width}")
            ui.send("G")
            ui.wait(":discardConfig")
            ui.send("\x1b")
            ui.wait("Sample 001")
            ui.quit()
        finally:
            ui.close()


def mouse_workflow(binary, artifacts, width=120, plain=False):
    ui = Session(binary, width, ("--rust-defaults",))
    try:
        ui.wait("Sample 001")
        ui.send("\x1b[<0;66;5M\x1b[<0;66;5m/")
        assert "FILTER" not in ui.text()
        ui.send("\x1b[<0;6;7M\x1b[<0;6;7m/")
        ui.wait("FILTER")
        ui.send("012\r")
        ui.wait("Filter: 012")
        ui.screenshot(artifacts, "layout-mouse")
        ui.quit()
    finally:
        ui.close()



def configured_workflow(binary, artifacts, width=120, plain=False):
    fixture = Path(__file__).resolve().parents[1] / "examples/layout/example.myr"
    with TemporaryDirectory(prefix="layout-file-") as directory:
        config = Path(directory) / fixture.name
        config.write_bytes(fixture.read_bytes())
        check_configured_layout(binary, artifacts, width, plain, config)
        assert config.read_bytes() == fixture.read_bytes()


def check_configured_layout(binary, artifacts, width, plain, config):
    ui = Session(binary, width, ("--config", str(config)),
                 env_overrides={"NO_COLOR":"1" if plain else None})
    try:
        ui.wait("Layout playground / Configured overview")
        ui.wait("Sort: Value ↓")
        ui.send(":goto My overview\r")
        ui.wait("Layout playground / My overview")
        ui.wait("samples")
        ui.wait("Sort: Value ↑")
        ui.send("gg")
        ui.wait("Sample 100")
        ui.screenshot(artifacts, f"layout-configured-{width}-{'plain' if plain else 'color'}")
        ui.send("/042\r:goto Table only\r")
        ui.wait("Layout playground / Table only")
        ui.wait("Sort: Value ↓")
        ui.send(":history\r/My overview\r\r")
        ui.wait("Layout playground / My overview")
        ui.wait("Filter: 042")
        ui.quit()
    finally:
        ui.close()



def layered_workflow(binary, artifacts, width=120, plain=False):
    with TemporaryDirectory(prefix="layout-layers-") as directory:
        user_path=Path(directory)/"user.myr"
        user_path.write_text("pane table {sort:{direction:'ascending'}}\nscreen Overview {title:'User title'}\n")
        args=("--user-config",str(user_path))
        for phase in ("before", "after"):
            ui=Session(binary,width,args,env_overrides={"NO_COLOR":"1" if plain else None})
            try:
                ui.wait("Layout playground / " + ("User title" if phase=="before" else "Edited user title"))
                ui.wait("Sort: Name ↑")
                assert ("Application-provided content" in ui.text()) == (phase=="before")
                ui.screenshot(artifacts,f"layout-layers-{phase}-{width}")
                ui.quit()
            finally:
                ui.close()
            user_path.write_text("pane table {sort:{direction:'ascending'}}\nscreen Overview {title:'Edited user title'} [table]\n")


def live_workflow(binary, artifacts, width=120, plain=False):
    def selected(ui, label):
        if plain:
            assert any(label in line and "▐" in line for line in ui.screen.display), ui.text()
        else:
            ui.table_cell(label, focused=True)

    with TemporaryDirectory(prefix="layout-live-") as directory:
        user_path = Path(directory) / "user.myr"
        user_path.write_text("screen Overview [table notes]\nscreen Custom [table]\n")
        ui = Session(binary, width, ("--user-config", str(user_path)),
                     env_overrides={"NO_COLOR": "1" if plain else None})
        try:
            ui.wait("Layout playground / Overview")
            ui.send("/Sample\r" + "j" * 39)
            selected(ui, "Sample 040")
            ui.screenshot(artifacts, f"layout-live-before-{width}")
            user_path.write_text("pane table {title:'Live samples',columns:['Value','Name']}\nscreen Overview {title:'Live overview'} [notes table]\nscreen Custom [table]\n")
            ui.wait("Layout playground / Live overview")
            ui.settle()
            ui.wait("Live samples")
            selected(ui, "Sample 040")
            ui.wait("Filter: Sample")
            ui.screenshot(artifacts, f"layout-live-after-{width}")
            user_path.write_text("screen Overview [missing]\n")
            ui.wait("Configuration error")
            ui.wait("missing")
            ui.wait("Layout playground / Live overview")
            ui.settle()
            ui.screenshot(artifacts, f"layout-live-invalid-{width}")
            ui.send(":configErrors\r")
            ui.wait("Configuration errors")
            ui.send("/missing\r")
            ui.wait("Filter: missing")
            ui.screenshot(artifacts, f"layout-live-diagnostics-{width}")
            ui.send("\x1b")
            replacement = Path(directory) / "replacement"
            replacement.write_text("screen Overview {title:'Recovered'} [table notes]\nscreen Custom [table]\n")
            replacement.replace(user_path)
            ui.wait("Layout playground / Recovered")
            ui.settle()
            assert "Configuration error" not in ui.text()
            selected(ui, "Sample 040")
            ui.send(":goto Custom\r")
            ui.wait("Layout playground / Custom")
            ui.send("jj")
            user_path.write_text("screen Overview {title:'Updated history'} [table notes]\n")
            ui.wait("Custom (removed from config)")
            ui.settle()
            selected(ui, "Sample 003")
            ui.send(":history\r/Updated history\r\r")
            ui.wait("Layout playground / Updated history")
            ui.wait("Filter: Sample")
            selected(ui, "Sample 040")
            ui.send("/042")
            user_path.write_text("screen Overview {title:'Deferred'} [table]\n")
            ui.settle(0.7)
            assert "Layout playground / Deferred" not in ui.text()
            ui.send("\x1b")
            ui.wait("Layout playground / Deferred")
            ui.settle()
            ui.wait("Filter: Sample")
            selected(ui, "Sample 040")
            ui.quit()
        finally:
            if ui.process.poll() is None:
                ui.send("\x03")
            ui.close()


def manual_reload_workflow(binary, artifacts, width=120, plain=False):
    with TemporaryDirectory(prefix="layout-manual-") as directory:
        user_path = Path(directory) / "user.myr"
        user_path.write_text("screen Overview {title:'Original'} [table]\n")
        ui = Session(binary, width, ("--user-config", str(user_path), "--no-watch"))
        try:
            ui.wait("Layout playground / Original")
            ui.settle(0.2)
            user_path.write_text("screen Overview {title:'Manual reload'} [table]\n")
            ui.settle(0.7)
            assert "Manual reload" not in ui.text()
            ui.send(":reloadConfig\r")
            ui.wait("Layout playground / Manual reload")
            ui.quit()
        finally:
            ui.close()


def editor_workflow(binary, artifacts, width=120, plain=False):
    import json
    import shlex
    with TemporaryDirectory(prefix="layout-editor-") as directory:
        root = Path(directory)
        path = root / "user config.myr"
        plan = root / "plan.json"
        seen = root / "seen.json"
        editor = root / "editor.py"
        editor.write_text("""import json, os, sys, termios
from pathlib import Path
plan = json.loads(Path(os.environ['EDITOR_PLAN']).read_text())
path = Path(sys.argv[-1])
line = int(sys.argv[-2][1:])
assert sys.stdin.isatty() and sys.stdout.isatty()
flags = termios.tcgetattr(sys.stdin.fileno())[3]
assert flags & termios.ECHO and flags & termios.ICANON
text = path.read_text()
assert plan['target'] in text, (line, text)
Path(os.environ['EDITOR_SEEN']).write_text(json.dumps({'line':line,'path':str(path),'before':text}))
for old, new in plan.get('replace', []):
    assert old in text, old
    text = text.replace(old, new, 1)
path.write_text(plan.get('text', text))
print('EDITOR OUTPUT MUST NOT REMAIN IN THE TUI')
sys.exit(plan.get('exit', 0))
""")
        path.write_text("// keep this comment\n")
        ui = Session(binary, width, ("--no-watch", "--user-config", str(path)),
            env_overrides={"TUI_EDITOR_MODE":"suspend", "EDITOR": shlex.join([sys.executable, str(editor)]), "EDITOR_PLAN":str(plan), "EDITOR_SEEN":str(seen), "NO_COLOR":"1" if plain else None})
        try:
            ui.wait("Layout playground / Overview")
            assert path.read_text() == "// keep this comment\n"
            ui.send("jj/012\r")
            ui.wait("Filter: 012")
            good = "// keep this comment\npane table {title:'edited table'}\nscreen Overview {title:'Edited overview'}\n"
            plan.write_text(json.dumps({'target':'Active configuration', 'replace':[['"title": "table"', '"title": "edited table"'], ['"title": "Overview"', '"title": "Edited overview"']]}))
            ui.send(":editConfig\r")
            ui.wait("Layout playground / Edited overview")
            ui.wait("edited table")
            ui.wait("Filter: 012")
            opened = json.loads(seen.read_text())
            assert Path(opened['path']) != path
            assert 'cols < 100' in opened['before']
            assert '\n  "floating": {\n    "height":' in opened['before']
            assert '// "title"' not in opened['before']
            assert 'floating' not in path.read_text() and 'columns' not in path.read_text()
            if artifacts:
                artifacts.mkdir(parents=True, exist_ok=True)
                (artifacts / 'active-layout-buffer.myr').write_text(opened['before'])
            assert 'EDITOR OUTPUT MUST NOT REMAIN' not in ui.text()
            plan.write_text(json.dumps({'target':'pane "table"', 'text':"pane table {title:'global table'}"}))
            ui.send(":editPaneConfig\r")
            ui.wait("global table")
            assert 'Edited overview' in ui.text()
            assert 'keep this comment' in path.read_text()
            plan.write_text(json.dumps({'target':'"panes": {', 'text':"screen Overview {panes:{table:{title:'local table'}}}"}))
            ui.send(":editScreenPaneConfig\r")
            ui.wait("local table")
            assert 'global table' in path.read_text()
            saved = path.read_text()
            plan.write_text(json.dumps({'target':'screen "Overview"', 'text':"screen Overview [unknown]"}))
            ui.send(":editScreenConfig\r")
            ui.wait("Configuration error")
            ui.wait("Unknown pane")
            assert path.read_text() == saved
            invalid_path = json.loads(seen.read_text())['path']
            ui.send(":editConfig\r")
            ui.wait("Unsynced configuration draft")
            plan.write_text(json.dumps({'target':'config-error:', 'text':"screen Overview {title:'Repaired overview'}", 'exit':1}))
            ui.send(":editScreenConfig\r")
            ui.wait("Layout playground / Repaired overview")
            ui.wait("EDITOR exited")
            ui.wait("Filter: 012")
            assert json.loads(seen.read_text())['path'] == invalid_path
            plan.write_text(json.dumps({'target':'pane "table"', 'text':"pane table {"}))
            ui.send(":editPaneConfig\r")
            ui.wait("Configuration error")
            ui.send(":discardConfig\r")
            ui.settle()
            assert 'Configuration error' not in ui.text()
            plan.write_text(json.dumps({'target':'Active configuration', 'text':good.replace('Edited overview','Done')}))
            ui.send(":editConfig\r")
            ui.wait("Layout playground / Done")
            ui.screenshot(artifacts, f"layout-scoped-editor-{width}")
            ui.quit()
        finally:
            ui.close()


def recovery_workflow(binary, artifacts, width=120, plain=False):
    import shlex
    with TemporaryDirectory(prefix="layout-recovery-") as directory:
        root = Path(directory)
        path = root / "ui.myr"
        plan = root / "plan.myr"
        editor = root / "editor.py"
        editor.write_text("import os,sys\nfrom pathlib import Path\nPath(sys.argv[-1]).write_text(Path(os.environ['EDITOR_PLAN']).read_text())\n")
        env = {"TUI_EDITOR_MODE":"suspend", "EDITOR":shlex.join([sys.executable,str(editor)]), "EDITOR_PLAN":str(plan)}
        args = ("--no-watch","--user-config",str(path))
        plan.write_text("pane table {")
        ui = Session(binary,width,args,env_overrides=env)
        try:
            ui.wait("Sample 001")
            ui.send(":editPaneConfig\r")
            ui.wait("Configuration error")
            assert not path.exists()
            ui.quit()
        finally:
            ui.close()
        draft = path.with_suffix(".myr-draft") / "ui.myr"
        assert "pane table {" in draft.read_text()
        plan.write_text("pane table {title:'recovered table'}")
        ui = Session(binary,width,args,env_overrides=env)
        try:
            ui.wait("Draft retained")
            ui.wait(":discardConfig")
            ui.screenshot(artifacts,"layout-recovery-retained")
            ui.send(":editPaneConfig\r")
            ui.wait("recovered table")
            assert "recovered table" in path.read_text()
            assert not draft.exists()
            ui.quit()
        finally:
            ui.close()


def neovim_editor_workflow(binary, artifacts, width=120, plain=False):
    import json
    import shlex
    import shutil
    import time
    nvim = shutil.which("nvim")
    assert nvim, "Neovim is required; run inside nix develop"
    for mode in ("enabled", "disabled", "custom-filetype"):
        with TemporaryDirectory(prefix="layout-nvim-") as directory:
            root = Path(directory)
            path = root / "user.myr"
            init = root / "user init.lua"
            seen = root / "seen.json"
            init.write_text("""vim.opt.number = true
vim.opt.termguicolors = true
vim.opt.laststatus = 2
vim.opt.statusline = 'NVIM-CONFIG-READY'
vim.cmd('highlight myrDeclaration guifg=#d0a0f0')
if vim.env.NVIM_TEST_MODE == 'custom-filetype' then
  vim.api.nvim_create_autocmd('BufRead', { pattern = '*.myr', callback = function()
    vim.bo.filetype = 'json5'
  end })
end
vim.api.nvim_create_autocmd('VimEnter', { once = true, callback = function()
  local groups = {}
  for row, line in ipairs(vim.api.nvim_buf_get_lines(0, 0, -1, false)) do
    for key, needle in pairs({declaration = '^pane ', key = '"title"', grid = '^  "table"', variant = 'rows < 18'}) do
      local column = line:find(needle)
      if column then
        if key == 'grid' then column = column + 2 end
        groups[key] = vim.fn.synIDattr(vim.fn.synID(row, column, 1), 'name')
      end
    end
  end
  vim.fn.writefile({vim.json.encode({filetype = vim.bo.filetype,
    syntax = vim.b.current_syntax, number = vim.wo.number, groups = groups,
    color = vim.api.nvim_get_hl(0, {name = 'myrDeclaration'}).fg,
    runtime = vim.env.TUI_LAYOUT_NVIM_RUNTIME,
    buffer = vim.api.nvim_buf_get_name(0)})}, vim.env.NVIM_TEST_SEEN)
end })
""")
            original_init = init.read_text()
            ui = Session(binary, width, ("--no-watch", "--user-config", str(path)),
                env_overrides={"TUI_EDITOR_MODE": "suspend", "TUI_EDITOR_HIGHLIGHT": "0" if mode == "disabled" else None,
                    "TUI_LAYOUT_NVIM_RUNTIME": None, "NVIM_TEST_MODE": mode, "NVIM_TEST_SEEN": str(seen),
                    "EDITOR": shlex.join([nvim, "--noplugin", "-u", str(init), "-i", "NONE", "-n"])})
            try:
                ui.wait("Sample 001")
                ui.send(":editConfig\r")
                ui.wait("NVIM-CONFIG-READY")
                deadline = time.monotonic() + 5
                while not seen.exists() and time.monotonic() < deadline:
                    ui.pump()
                state = json.loads(seen.read_text())
                assert state['number'] and state['color'] == 0xd0a0f0, state
                if mode == "enabled":
                    assert state['filetype'] == state['syntax'] == 'myr', state
                    assert state['groups'] == {'declaration':'myrDeclaration', 'key':'json5Key', 'grid':'myrQuotedReference', 'variant':'myrDimension'}, state
                elif mode == "disabled":
                    assert state['filetype'] != 'myr' and not state.get('runtime'), state
                else:
                    assert state['filetype'] == 'json5', state
                ui.screenshot(artifacts, f"layout-neovim-{mode}")
                ui.send(':%s/"title": "table"/"title": "nvim edited"/g\r:wq\r')
                ui.wait("Layout playground / Overview")
                ui.wait("nvim edited")
                assert 'nvim edited' in path.read_text()
                assert not Path(state['buffer']).exists()
                if state.get('runtime'):
                    assert not Path(state['runtime']).exists()
                assert init.read_text() == original_init
                # Neovim owns its mouse protocol while the framework is suspended.
                ui.send("\x03")
                deadline = time.monotonic() + 3
                while ui.process.poll() is None and time.monotonic() < deadline:
                    ui.pump()
                ui.settle()
                assert ui.process.poll() == 0, ui.text()
                assert b"TERMINAL_RESTORED=1" in ui.raw
            finally:
                ui.close()


def floating_editor_workflow(binary, artifacts, width=120, plain=False):
    import shlex
    import subprocess
    import time
    python = [sys.executable, "-I", "-B", "-S"]
    fixture = Path(__file__).resolve().parents[1] / "src/editor/external/fake_mux.py"
    for backend in ("zellij", "rex", "fallback"):
        with TemporaryDirectory(prefix="layout-floating-") as directory:
            root = Path(directory)
            cli = root / "multiplexer"
            subprocess.run([*python, fixture, "--install", cli], check=True)
            if backend == "fallback":
                (root / "reject").touch()
            config = root / "user.myr"
            release = root / "release"
            started = root / "started"
            editor = root / "editor.py"
            editor.write_text("""from pathlib import Path
import sys, time
root = Path(sys.argv[1])
with (root / 'starts').open('a') as out: out.write('started\\n')
Path(sys.argv[-1]).write_text("screen Overview {title:'Live floating edit'}\\n")
(root / 'buffer-path').write_text(sys.argv[-1])
(root / 'started').touch()
print('EDITOR STDOUT MUST NOT OVERWRITE TUI', flush=True)
print('EDITOR STDERR MUST NOT OVERWRITE TUI', file=sys.stderr, flush=True)
deadline = time.monotonic() + 15
while not (root / 'release').exists() and time.monotonic() < deadline: time.sleep(0.05)
sys.exit(7)
""")
            env = {"TUI_EDITOR_MODE":"auto", "TUI_ZELLIJ":str(cli), "TUI_REX":str(cli),
                   "TMUX":None, "ZELLIJ_SESSION_NAME":None, "ZELLIJ_PANE_ID":None,
                   "REX_SESSION":None, "REX_BLOCK":None,
                   "EDITOR":shlex.join([*python, str(editor), str(root)])}
            if backend == "rex":
                env.update(REX_SESSION="session:test", REX_BLOCK="block:origin")
            else:
                env.update(ZELLIJ_SESSION_NAME="test", ZELLIJ_PANE_ID="3")
            ui = Session(binary, width, ("--user-config", str(config)), env_overrides=env)
            try:
                ui.wait("Layout playground / Overview")
                ui.send("/012\r")
                ui.wait("Filter: 012")
                before = ui.raw.count(b"\x1b[?1049l")
                ui.screenshot(artifacts, f"layout-{backend}-editor-before")
                ui.send(":editScreenConfig\r")
                deadline = time.monotonic() + 6
                while not started.exists() and time.monotonic() < deadline: ui.pump()
                assert started.exists(), ui.text()
                if backend == "fallback":
                    ui.settle()
                    assert ui.raw.count(b"\x1b[?1049l") > before, "Failed launch must suspend"
                else:
                    ui.wait("Layout playground / Live floating edit")
                    ui.wait("Filter: 012")
                    assert Path((root / "buffer-path").read_text()) != config
                    assert "Live floating edit" in config.read_text()
                    assert ui.raw.count(b"\x1b[?1049l") == before, "Floating edits must not suspend"
                    assert "MUST NOT OVERWRITE" not in ui.text()
                    ui.screenshot(artifacts, f"layout-{backend}-editor-live")
                    ui.send(":editConfig\r")
                    ui.wait("An external editor is already open")
                release.touch()
                ui.wait("Layout playground / Live floating edit")
                ui.wait("EDITOR exited")
                ui.wait("Filter: 012")
                assert (root / "starts").read_text().splitlines() == ["started"]
                if backend != "fallback": assert (root / "closed").exists()
                ui.screenshot(artifacts, f"layout-{backend}-editor-return")
                ui.quit()
            finally:
                release.touch()
                ui.close()


if __name__ == "__main__":
    run_suite("layout", cases("compact-spans", compact_spans_workflow, ((60,True),)) + cases("spans", spans_workflow, ((120,False),)) + cases("screen-floating", screen_floating_workflow, ((120,False),(80,True))) + cases("panes", pane_access_workflow, ((120,False),(80,True))) + cases("application", application_workflow, ((120,False),(80,True))) + cases("help", help_workflow, ((120,False),(80,True))) + cases("rust", workflow, ((120,False),(80,True))) + cases("file", configured_workflow, ((120,False),(80,True))) + cases("layers", layered_workflow, ((120,False),)) + cases("mouse", mouse_workflow, ((120,False),)) + cases("live", live_workflow, ((120,False),(80,True))) + cases("manual", manual_reload_workflow, ((120,False),)) + cases("recovery", recovery_workflow, ((120,False),)) + cases("editor", editor_workflow, ((120,False),(80,True))) + cases("neovim-editor", neovim_editor_workflow, ((120,False),)) + cases("floating-editor", floating_editor_workflow, ((120,False),)),
              "target/debug/examples/layout",
              ["cargo","build","--locked","-p","myr","--all-features","--example","layout"])
