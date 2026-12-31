use super::{Mouse, Session, capture, command};
use anyhow::{Result, ensure};
use std::{path::Path, time::Duration};

pub(super) fn run(binary: &Path, output: Option<&Path>) -> Result<()> {
    for width in [80, 120] {
        let mut cmd = command(binary);
        cmd.args(["--rows", "24"]);
        if width == 80 {
            cmd.args(["--no-mouse", "--no-color"]);
        }
        let mut ui = Session::start(&mut cmd, width, 34)?;
        ui.wait("24 visible")?;
        ui.step(" j ", "2 marked")?;
        ui.step("Vjj ", "4 marked")?;
        ui.step("\x1b", "0 marked")?;
        ui.step("/Birch extra", "No matching rows")?;
        ui.step("\x1b\x7f", "1 visible")?;
        ui.absent("extra")?;
        ui.step("\r/\x17\r", "24 visible")?;
        ui.step(":", "clearSelection")?;
        ui.step("column", "Sort by column")?;
        ui.step("\r/Pages descending\r\r", "Sort: Pages ↓")?;
        ui.step(":go", "Go to a screen")?;
        ui.step("\r", "Go · destinations")?;
        ui.wait("record <id>")?;
        ui.step("rec\t", ": go record")?;
        ui.step("18\r", "Sample record 00018")?;
        ui.step(":go record 19\r", "Sample record 00019")?;
        ui.step(":history\r", "History · newest first")?;
        ui.step("j\r", "Sample record 00018")?;
        for (query, diagnostic) in [
            ("999", "Record 999 was not found"),
            ("abc", "positive whole number"),
            ("18 extra", "Use go record <id>"),
        ] {
            ui.step(&format!(":go record {query}\r"), diagnostic)?;
            ui.wait("Sample record 00018")?;
            ui.send("\x1b")?;
        }
        ui.step("h", "24 visible")?;
        ui.step("E", "✓  save")?;
        ui.step("i\x15Written first\r:w\r", "Saved ·")?;
        ui.step("i\x15Discard this later change\rh", "Discard this draft?")?;
        ui.step("\r", "Written first")?;
        ui.absent("Edit record · Form")?;
        ui.quit(
            "\x03",
            if width == 80 {
                Mouse::Disabled
            } else {
                Mouse::ClickWithFocus
            },
        )?;
        let mut ui = Session::start(command(binary).args(["--rows", "24"]), width, 34)?;
        ui.wait("24 visible")?;
        ui.step(":period\r", "Reference year 2026")?;
        ui.step("\t", "SELECT")?;
        ui.step("\x1b[Hj", "2026-08-01 → 2026-08-31")?;
        ui.absent("Applied period")?;
        ui.step("\r", "Last month ▾")?;
        ui.absent("Applied period")?;
        ui.step("a", "Applied period")?;
        ui.send("\x1b")?;
        ui.step(":period\r", "Last month ▾")?;
        ui.step("\x15Nov - Feb", "Start is after end")?;
        capture::save(&ui, output, &format!("period-error-{width}"))?;
        ui.send("\x1b")?;
        ui.step(":wq\r", "Start is after end")?;
        ui.send("\x1b")?;
        ui.quit("\x03", Mouse::ClickWithFocus)?;
    }
    let mut ui = Session::start(command(binary).args(["--rows", "10000"]), 120, 34)?;
    ui.wait("10000 visible")?;
    ui.step("G", "Row 10000/10000")?;
    ui.step("gg", "Row 1/10000")?;
    ui.step(" ", "1 marked")?;
    let (x, y) = ui.find("Table")?;
    ui.send(&format!("\x1b[<65;{};{}M", x + 4, y + 3).repeat(5))?;
    ui.wait("1 marked")?;
    ui.wait_for("table scrolled", |ui| {
        !ui.text().contains("Birch field guide")
    })?;
    ui.step("gg", "Birch field guide")?;
    ui.click("Cedar patterns")?;
    ui.send("\x1b[O")?;
    ui.wait("Row 3/10000")?;
    // Let the 200 ms row activation deadline pass while the terminal lacks focus.
    ui.drain(Duration::from_millis(350))?;
    ensure!(
        ui.text().contains("Row 3/10000"),
        "focus loss opened a pending row"
    );
    ui.send("\x1b[I")?;
    ui.click("Birch field guide")?;
    ui.wait("UI playground / Screen Mode / Birch field guide")?;
    ui.step("h", "10000 visible")?;
    ui.step("f", "Find records")?;
    ui.send("\x1b")?;
    ui.send("\x1b")?;
    ui.absent("Find records")?;
    ui.step("?", "Contextual help")?;
    ui.send("\x1b")?;
    ui.absent("Contextual help")?;
    ui.quit("q", Mouse::ClickWithFocus)
}

pub(super) fn driver() -> Result<()> {
    for (script, expected) in [
        (
            "stty -echo; echo ready; read -r x",
            "terminal settings were not restored",
        ),
        ("echo ready; read -r x; exit 8", "exit status: 8"),
    ] {
        let mut ui = Session::start(command("sh").args(["-c", script]), 60, 12)?;
        ui.wait("ready")?;
        let err = ui
            .quit("done\r", Mouse::Editor)
            .expect_err("a broken child passed");
        ensure!(format!("{err:#}").contains(expected), "{err}");
    }
    let mut interrupted = Session::start(
        command("sh").args(["-c", "echo ready; read -r x; exec yes drawing"]),
        60,
        12,
    )?;
    interrupted.wait("ready")?;
    let pid = interrupted.pid();
    interrupted.send("start\r")?;
    std::thread::sleep(Duration::from_millis(20));
    drop(interrupted);
    ensure!(
        nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid as i32), None)
            == Err(nix::errno::Errno::ESRCH),
        "interrupted child still alive"
    );
    Ok(())
}
