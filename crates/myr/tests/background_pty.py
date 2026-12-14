"""Exercise synthetic workers in a local terminal without network access."""
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
from test_support.terminal import Session
from test_support.runner import cases, run_suite


def assert_failed(ui, plain=False):
    title = next(line for line in ui.screen.display if "┌ Record " in line)
    assert "! Failed" in title and "Loading" not in title
    assert "No record loaded" not in ui.text()
    for text in ("! Failed", "Could not load this record."):
        y = next(y for y, line in enumerate(ui.screen.display) if text in line)
        x = ui.screen.display[y].index(text)
        for column in range(x, x + len(text)):
            cell = ui.screen.buffer[y][column]
            assert cell.fg == ("default" if plain else "red"), cell
            assert not cell.dim, cell


def workflow(binary, artifacts, width=120, plain=False):
    ui = Session(binary, width, ("--no-color",) if plain else (), mouse=False)
    suffix = f"{width}" + ("-plain" if plain else "")

    def capture(name):
        ui.screenshot(artifacts, f"background-{name}-{suffix}")

    def command(value):
        ui.send(":" + value + "\r")

    def edit(value):
        ui.send("i\x15" + value)
        ui.send("\x1b")
        ui.wait("Unsaved changes")

    def history(query):
        command("history")
        ui.wait("History · newest first")
        ui.send("/" + query + "\r")
        ui.send("\r")

    try:
        ui.wait("Record list")
        ui.send("/birch\r")
        ui.wait("Birch")
        assert "Aster" not in ui.text()
        ui.send("/\x15no-match")
        ui.send("\x1b")
        ui.wait("Birch")
        ui.send("\r")
        ui.wait("Loading")
        ui.settle(0.1)
        title = next(line for line in ui.screen.display if "┌ Record " in line)
        assert "Loading" in title
        for y, line in enumerate(ui.screen.display):
            if "Loading" in line:
                label = ui.screen.buffer[y][line.index("Loading")]
                assert label.fg == "default" and not label.dim
        frame = title
        ui.settle(0.33)
        assert next(line for line in ui.screen.display if "┌ Record " in line) != frame
        capture("loading")
        ui.send("c")
        ui.wait("read cancelled")
        ui.wait("Context for record 2")
        assert "No record loaded" in ui.text()
        assert "Saved revision 1" not in ui.text()
        capture("independent-cancel")
        command("r")
        ui.wait("Saved revision 1", seconds=12)
        ui.settle()
        assert "Loading" not in ui.text() and "Loaded" not in ui.text()
        capture("loaded")
        ui.send("pl\r" if width >= 95 else "pj\r")
        command("refresh")
        ui.wait("Refreshing")
        assert sum(line.count("Refreshing") for line in ui.screen.display) == 1
        assert "Saved revision 1" in ui.text()
        ui.send("c")
        ui.settle(1.3)
        assert "Refreshing" not in ui.text()

        command("goto record 3")
        ui.wait("Could not load this record.")
        ui.wait("Context for record 3")
        assert_failed(ui, plain)
        capture("load-failed")
        command("logs")
        ui.wait("Memory only · synthetic example")
        ui.wait("record.load")
        capture("logs")
        ui.send("\x1b")
        assert_failed(ui, plain)
        ui.send("pl\r" if width >= 95 else "pj\r")
        assert_failed(ui, plain)
        ui.send("ph\r" if width >= 95 else "pk\r")
        command("r")
        ui.wait("Saved revision 1")
        assert "Could not load this record." not in ui.text()
        assert "! Failed" not in ui.text()

        command("goto record 2")
        ui.wait("Loading")
        command("goto record 1")
        ui.wait("Aster")
        ui.wait("Context for record 1")
        assert "Birch" not in ui.text()
        assert "Context for record 2" not in ui.text()

        command("goto screenRecord 1")
        ui.wait("Screen commands")
        ui.wait("Context for record 1")
        command("r")
        ui.wait("Refreshing")
        assert sum(line.count("Refreshing") for line in ui.screen.display) == 2
        assert "Aster" in ui.text(), "Refresh retains the previous value"
        capture("screen-refresh")
        ui.settle(1.4)
        assert "Refreshing" not in ui.text() and "Loaded" not in ui.text()
        ui.send("e")
        ui.wait("Edit record")
        command("refresh")
        ui.wait("No matching command")
        ui.send("\x1b")

        edit("")
        ui.send("s")
        ui.wait("Name is required")
        edit("Aster saved")
        command("failSave")
        ui.send("s")
        ui.wait("Simulated save failure")
        assert "Aster saved" in ui.text()
        assert "Unsaved changes" in ui.text()
        capture("save-failed")
        command("logs")
        ui.wait("record.save")
        assert ui.text().index("record.save") < ui.text().index("record.load")
        capture("save-logs")
        ui.send("/RECORD.SAVE\r")
        ui.wait("Filter: RECORD.SAVE")
        assert "record.load" not in ui.text()
        capture("logs-filtered")
        ui.send("/\x15zzzz")
        ui.wait("No matching errors.")
        capture("logs-no-match")
        ui.send("\x1b")
        ui.wait("Filter: RECORD.SAVE")
        assert "record.load" not in ui.text()
        ui.send("/\x15could not load\r")
        ui.wait("record.load")
        assert "record.save" not in ui.text()
        ui.send("/\x15\r")
        ui.wait("record.save")
        ui.wait("record.load")
        ui.send("\x1b")
        ui.wait("Unsaved changes")
        ui.send("ss")
        command("goto records")
        ui.wait("Record list")
        ui.send("/\x15\r")
        ui.wait("Aster saved")
        assert "Saved revision 2" not in ui.text()
        capture("saved-away")
        history("Edit(1)")
        ui.wait("Base revision 2")
        ui.wait("Saved revision 2")
        assert "Unsaved changes" not in ui.text()

        edit("Keep this draft")
        command("externalChange")
        ui.wait("changed remotely")
        assert "Keep this draft" in ui.text()
        assert "Base revision 2" in ui.text()
        ui.send("s")
        ui.wait("Revision conflict")
        capture("conflict")
        command("discard")
        ui.wait("Discard changes?")
        ui.send("\r")
        assert "Keep this draft" in ui.text()
        command("discard")
        ui.send("j\r")
        ui.wait("Draft discarded")
        ui.wait("Remote revision 3")
        edit("Recovered")
        ui.send("s")
        ui.wait("Base revision 4")
        capture("recovered")
        ui.send("?")
        ui.wait("Keybindings")
        ui.send("/save\r")
        ui.wait("Save draft")
        capture("help")
        ui.send("\x1b")
        ui.quit()
    finally:
        ui.close()


def live_logs_workflow(binary, artifacts, width=120, plain=False):
    ui = Session(binary, width, ("--no-color",) if plain else (), mouse=False)
    suffix = f"{width}" + ("-plain" if plain else "")
    try:
        ui.wait("Record list")
        ui.send(":goto record 3\r:logs\r/record.load")
        ui.wait("No background errors recorded.")
        assert "Filter: record.load" in ui.text()
        ui.wait("Could not load this record.")
        assert "Filter: record.load" in ui.text()
        assert ui.text().rstrip().endswith("FILTER"), ui.text()
        ui.screenshot(artifacts, f"live-logs-filtering-{suffix}")
        ui.send("\r")
        ui.send("\x1b")
        ui.send(":goto record 1\r")
        ui.wait("Saved revision 1")
        ui.send("ei\x15Live log draft")
        ui.send("\x1b")
        ui.send(":failSave\r")
        ui.send("s:logs\r/record.load\r")
        ui.wait("Filter: record.load")
        ui.settle(0.6)
        assert "record.save" not in ui.text()
        ui.screenshot(artifacts, f"live-logs-filtered-{suffix}")
        ui.send("/\x15\r")
        ui.wait("record.save")
        ui.wait("Simulated save failure")
        assert ui.text().index("record.save") < ui.text().index("record.load")
        ui.screenshot(artifacts, f"live-logs-updated-{suffix}")
        ui.send("\x1b")
        ui.send("s")
        ui.wait("Base revision 2")
        ui.quit()
    finally:
        ui.close()


def registered_cases():
    variants = ((120, False), (80, True))
    return cases("background", workflow, variants) + cases("live-logs", live_logs_workflow, variants)


if __name__ == "__main__":
    run_suite("background", registered_cases(), "target/debug/examples/background",
              ["cargo", "build", "--locked", "-p", "myr", "--all-features", "--example", "background"])
