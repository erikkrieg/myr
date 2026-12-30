use super::*;
use vt100::Color;

fn start(binary: &Path, cols: u16) -> Result<Session> {
    let mut cmd = command(binary);
    if cols == 80 {
        cmd.arg("--no-color");
    }
    Session::start(&mut cmd, cols, 34)
}

pub(super) fn background(binary: &Path, output: Option<&Path>) -> Result<()> {
    for cols in [120, 80] {
        let mut ui = start(binary, cols)?;
        ui.wait("Record list")?;
        ui.step("/birch\r", "Birch")?;
        ui.absent("Aster")?;
        ui.send("/\x15no-match")?;
        ui.step("\x1b", "Birch")?;
        ui.step("\r", "Loading")?;
        let initial = ui.text();
        let title = initial
            .lines()
            .find(|line| line.contains("┌ Record "))
            .context("record title")?;
        let label = ui.cell("Loading")?;
        ensure!(title.contains("Loading") && label.fgcolor() == Color::Default && !label.dim());
        ui.wait_for("animated loading title", |u| !u.text().contains(title))?;
        ui.step("c", "read cancelled")?;
        ui.wait("Context for record 2")?;
        ui.wait("No record loaded")?;
        ui.absent("Saved revision 1")?;
        ui.step(":r\r", "Saved revision 1")?;
        ui.absent("Loading")?;

        let next = if cols == 120 { "pl\r" } else { "pj\r" };
        let prev = if cols == 120 { "ph\r" } else { "pk\r" };
        ui.send(next)?;
        ui.step(":refresh\r", "Refreshing")?;
        ensure!(
            ui.text().matches("Refreshing").count() == 1 && ui.text().contains("Saved revision 1")
        );
        ui.send("c")?;
        ui.absent("Refreshing")?;
        ui.step(":goto record 3\r", "Could not load this record.")?;
        ui.wait("Context for record 3")?;
        let failed = |ui: &Session| -> Result<()> {
            let fg = if cols == 80 {
                Color::Default
            } else {
                Color::Idx(1)
            };
            for text in ["! Failed", "Could not load this record."] {
                let cell = ui.cell(text)?;
                ensure!(cell.fgcolor() == fg && !cell.dim(), "{text}: {cell:?}");
            }
            ensure!(!ui.text().contains("No record loaded"));
            Ok(())
        };
        failed(&ui)?;
        ui.step(":logs\r", "Memory only · synthetic example")?;
        ui.wait("record.load")?;
        ui.send("\x1b")?;
        failed(&ui)?;
        ui.send(next)?;
        failed(&ui)?;
        ui.send(prev)?;
        ui.step(":r\r", "Saved revision 1")?;
        ui.absent("! Failed")?;
        ui.step(":goto record 2\r", "Loading")?;
        ui.step(":goto record 1\r", "Aster")?;
        ui.wait("Context for record 1")?;
        ui.absent("Birch")?;
        ui.absent("Context for record 2")?;
        ui.step(":goto screenRecord 1\r", "Screen commands")?;
        ui.wait("Context for record 1")?;
        ui.step(":r\r", "Refreshing")?;
        ensure!(ui.text().matches("Refreshing").count() == 2 && ui.text().contains("Aster"));
        ui.absent("Refreshing")?;
        ui.step("e", "Edit record")?;
        ui.step(":refresh\r", "No matching command")?;
        ui.send("\x1b")?;
        let edit = |ui: &mut Session, value: &str| -> Result<()> {
            ui.send(&format!("i\x15{value}"))?;
            ui.step("\x1b", "Unsaved changes")
        };
        edit(&mut ui, "")?;
        ui.step("s", "Name is required")?;
        edit(&mut ui, "Aster saved")?;
        ui.step(":failSave\rs", "Simulated save failure")?;
        ui.wait("Unsaved changes")?;
        ui.wait("Aster saved")?;
        capture::save(&ui, output, &format!("save-failed-{cols}"))?;
        ui.step(":logs\r", "record.save")?;
        ui.wait("record.load")?;
        ensure!(ui.find("record.save")?.1 < ui.find("record.load")?.1);
        ui.step("/RECORD.SAVE\r", "Filter: RECORD.SAVE")?;
        ui.absent("record.load")?;
        ui.step("/\x15zzzz", "No matching errors.")?;
        ui.step("\x1b", "Filter: RECORD.SAVE")?;
        ui.step("/\x15could not load\r", "record.load")?;
        ui.absent("record.save")?;
        ui.step("/\x15\r", "record.save")?;
        ui.step("\x1b", "Unsaved changes")?;
        ui.step("ss:goto records\r", "Record list")?;
        ui.step("/\x15\r", "Aster saved")?;
        ui.absent("Saved revision 2")?;
        ui.step(":history\r/Edit(1)\r\r", "Base revision 2")?;
        ui.wait("Saved revision 2")?;
        ui.absent("Unsaved changes")?;
        edit(&mut ui, "Keep this draft")?;
        ui.step(":externalChange\r", "changed remotely")?;
        ui.wait("Keep this draft")?;
        ui.wait("Base revision 2")?;
        ui.step("s", "Revision conflict")?;
        ui.step(":discard\r", "Discard changes?")?;
        ui.step("\r", "Keep this draft")?;
        ui.step(":discard\rj\r", "Draft discarded")?;
        ui.wait("Remote revision 3")?;
        edit(&mut ui, "Recovered")?;
        ui.step("s", "Base revision 4")?;
        ui.step("?", "Keybindings")?;
        ui.step("/save\r", "Save draft")?;
        ui.send("\x1b")?;
        ui.quit("\x03", Mouse::Disabled)?;
    }
    live_logs(binary)
}

fn live_logs(binary: &Path) -> Result<()> {
    let mut ui = start(binary, 120)?;
    ui.wait("Record list")?;
    ui.step(
        ":goto record 3\r:logs\r/record.load",
        "No background errors recorded.",
    )?;
    ui.wait("Could not load this record.")?;
    ensure!(ui.text().contains("Filter: record.load") && ui.text().trim_end().ends_with("FILTER"));
    ui.send("\r\x1b")?;
    ui.step(":goto record 1\r", "Saved revision 1")?;
    ui.send("ei\x15Live log draft")?;
    ui.send("\x1b")?;
    ui.step(":failSave\rs:logs\r/record.load\r", "Filter: record.load")?;
    ui.absent("record.save")?;
    ui.step("/\x15\r", "record.save")?;
    ui.wait("Simulated save failure")?;
    ensure!(ui.find("record.save")?.1 < ui.find("record.load")?.1);
    ui.send("\x1b")?;
    ui.step("s", "Base revision 2")?;
    ui.quit("\x03", Mouse::Disabled)
}

pub(super) fn shared(binary: &Path, output: Option<&Path>) -> Result<()> {
    for cols in [120, 80] {
        let mut ui = start(binary, cols)?;
        ui.wait("Waiting for projects")?;
        ensure!(ui.text().matches("Loading").count() == 2);
        ui.step("r\tr", "1 queries started")?;
        ui.wait("1640 hours planned")?;
        ui.step("jjj\t/Project 01\r", "Filter: Project 01")?;
        ui.step("r\tr", "2 queries started")?;
        ui.wait_for("two refreshing panes", |u| {
            u.text().matches("Refreshing").count() == 2
        })?;
        ui.absent("Refreshing")?;
        ui.wait("Filter: Project 01")?;
        ui.step("\te", "edit project 1")?;
        ui.send("i\x15Shared title")?;
        ui.step("\x1b", "Unsaved changes")?;
        ui.step("s2", "Priority projects")?;
        ui.wait("800 hours planned")?;
        ui.wait("Shared title")?;
        ui.absent("edit project")?;
        ui.step("b", "All projects")?;
        ui.step("e", "Saved revision 2")?;
        ui.wait("Shared title")?;
        ui.absent("Unsaved changes")?;
        ui.send("\x1b")?;
        ui.step("?", "Both panes read one app-owned report.")?;
        ui.send("\x1b")?;
        ui.step("2", "800 hours planned")?;
        ui.send("ei\x15Priority title")?;
        ui.step("\x1b", "Unsaved changes")?;
        ui.step("b2", "Draft protected · f Forward")?;
        ui.wait("40 projects · snapshot 2")?;
        ui.step("f", "Priority title")?;
        ui.wait("Unsaved changes")?;
        ui.send("i\x15")?;
        ui.send("\x1b")?;
        ui.step("sb2", "Draft protected · f Forward")?;
        ui.step("f", "Name is required. Draft retained.")?;
        ui.wait("Unsaved changes")?;
        capture::save(&ui, output, &format!("shared-recovered-{cols}"))?;
        ui.step("Db2", "800 hours planned")?;
        ui.absent("Draft protected")?;
        ui.absent("edit project")?;
        ui.quit("\x03", Mouse::Disabled)?;
    }
    Ok(())
}

pub(super) fn directory(binary: &Path, output: Option<&Path>) -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("directory.myr");
    let mut ui = Session::start(command(binary).arg("--config").arg(&path), 80, 20)?;
    ui.wait("Note for Ada")?;
    ui.step("j", "Check the icons")?;
    ui.step("/zzz", "No matching person")?;
    ui.step("\x1b", "Check the icons")?;
    ui.send("/design\r")?;
    ui.copy("Bo\tdesign")?;
    ui.step(" j ", "Note for Cy")?;
    ui.copy_with(":ya\t\r", "Bo\tdesign\nCy\tdesign")?;
    ui.send("\x1b")?;
    ui.step("Li", "INSERT")?;
    ui.send("\x15queue prints")?;
    ui.step("\x1b", "Note for Cy *")?;
    ui.step("Hk", "Check the icons")?;
    ui.step("j\r", "queue prints")?;
    fs::write(
        &path,
        "app {theme:'paper'}\npane details {title:'Handoff'}\n",
    )?;
    ui.wait("Handoff")?;
    let bg = |u: &Session| u.screen().cell(0, 0).unwrap().bgcolor();
    ensure!(bg(&ui) == Color::Rgb(245, 241, 233));
    fs::write(&path, "app {theme:'slate'}\nscreen home [people typo]\n")?;
    ui.wait("Config error")?;
    ui.wait("typo")?;
    ensure!(bg(&ui) == Color::Rgb(245, 241, 233));
    for label in ["Handoff", "Note for Cy *", "queue prints"] {
        ui.wait(label)?;
    }
    capture::save(&ui, output, "directory-rejected")?;
    fs::write(&path, "app {theme:'slate'}\npane details {title:'Ready'}\n")?;
    ui.wait("Ready")?;
    ui.wait("NORMAL")?;
    ensure!(bg(&ui) == Color::Rgb(23, 33, 45));
    ui.absent("Config error")?;
    ui.wait("Note for Cy *")?;
    ui.send(":w\r")?;
    ui.absent("Note for Cy *")?;
    ui.wait("queue prints")?;
    ui.step(":q", "Quit")?;
    ui.absent("Save and close")?;
    ui.quit("\r", Mouse::Click)
}
