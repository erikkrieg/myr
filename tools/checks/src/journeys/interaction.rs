use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::collections::BTreeSet;

pub(super) fn pointer() -> Result<()> {
    let bin = env::var_os("MYR_POINTER_FIXTURE")
        .context("build the pointer fixture with just test-ui pointer")?;
    let mut ui = Session::start(
        command(bin).args([
            "pointer::pointer_terminal_fixture",
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ]),
        80,
        24,
    )?;
    ui.wait("pointer fixture")?;
    let start = "\x1b[<0;3;3M";
    ui.send(start)?;
    ui.step("\x1b[<32;71;4M", "moves 1 releases 0 cancels 0")?;
    ui.step("\x1b[<0;71;4m", "moves 1 releases 1 cancels 0")?;
    ui.step("\x1b[<32;4;4M", "moves 1 releases 1 cancels 0")?;
    ui.send(start)?;
    ui.step("\x1b[O", "cancels 1")?;
    ui.send(start)?;
    ui.resize(90, 26)?;
    ui.wait("cancels 2")?;
    ui.send(start)?;
    ui.step("s", "cancels 3")?;
    let raw = String::from_utf8_lossy(&ui.raw);
    ensure!(raw.contains("POINTER_SUSPEND"));
    for mode in [1002, 1004] {
        ensure!(
            raw.matches(&format!("\x1b[?{mode}h")).count() == 2,
            "terminal mode {mode} did not resume"
        );
    }
    ui.send("\x1b[<2;3;3M")?;
    ui.step("\x1b[<34;71;4M", "moves 2 releases 1 cancels 3")?;
    ui.step("\x1b[<2;71;4m", "moves 2 releases 2 cancels 3")?;
    ui.quit("\x03", Mouse::Drag)
}

pub(super) fn text(binary: &Path, output: Option<&Path>) -> Result<()> {
    for (cols, plain) in [(80, true), (120, false)] {
        let mut program = command(binary);
        if plain {
            program.env("NO_COLOR", "1");
        }
        let mut ui = Session::start(&mut program, cols, 38)?;
        ui.wait("response body")?;
        ui.step("o/re", "[1/3]")?;
        ui.step("\rn", "/re [2/3]")?;
        ensure!(ui.cell("region:")?.inverse(), "missing current match");
        ensure!(ui.cell("res: [")?.underline(), "missing secondary match");
        capture::save(&ui, output, &format!("text-search-{cols}"))?;
        ui.step("N", "/re [1/3]")?;
        ui.send("\x1b")?;
        ui.absent("/re [1/3]")?;
        ui.quit("\x03", Mouse::Click)?;
    }
    Ok(())
}

pub(super) fn flow(binary: &Path, output: Option<&Path>) -> Result<()> {
    for (cols, plain) in [(80, true), (120, false), (80, false), (120, true)] {
        let mut program = command(binary);
        if plain {
            program.env("NO_COLOR", "1");
        }
        let variant = if plain { "plain" } else { "color" };
        let mut ui = Session::start(&mut program, cols, 28)?;
        ui.wait("External backlog")?;
        ui.click("Web requests")?;
        ui.wait("Console")?;
        capture::save(&ui, output, &format!("flow-expanded-{cols}-{variant}"))?;
        ui.click("900 jobs")?;
        ui.wait("▸ Web requests")?;
        ensure!(!ui.text().contains("Console") && !ui.text().contains("Opened web"));
        ui.step(" ", "Console")?;
        ui.step("j\r", "Opened api")?;
        ui.copy("API\t650 jobs")?;
        ui.step("\x1b", "Back remains an application action")?;
        ui.send("\x1b[D")?;
        ui.step("\x1b[D", "▸ Web requests")?;
        ui.click("▸ Web requests")?;
        ui.wait("Console")?;
        ui.click("Console")?;
        ui.wait("Opened console")?;
        ui.step("G\r", "Opened failed")?;
        ui.wait("0 jobs")?;
        ui.send("gg")?;
        ui.step("\x1b[D", "▸ Web requests")?;
        ui.step("j\r", "Opened rejected")?;
        ui.wait("1,140 jobs")?;
        ui.copy("Rejected\t60 jobs")?;
        ui.quit("\x03", Mouse::Click)?;

        if (cols, plain) == (80, false) || (cols, plain) == (120, true) {
            continue;
        }
        let mut program = command(binary);
        if plain {
            program.env("NO_COLOR", "1");
        }
        let mut ui = Session::start(program.arg("--irrigation"), cols, 34)?;
        ui.wait("Rain tank")?;
        ui.wait("Reservoir")?;
        ui.click("Nursery")?;
        ensure!(!ui.text().contains("Misters") && !ui.text().contains("Reading Nursery"));
        ui.step("\r", "Reading Nursery")?;
        ui.click("Nursery")?;
        ui.wait("Misters")?;
        ui.send("gg")?;
        ui.step(" ", "East pump")?;
        ui.step("j\r", "Reading Pump(1)")?;
        ui.copy("East pump\t6.25 L/s")?;
        ui.click("Standby")?;
        ui.wait("Reading Standby")?;
        ui.copy("Standby\t0 L/s")?;
        ui.click("Rain tank")?;
        ui.wait("Reading Tank")?;
        ui.wait("offline")?;
        ui.wait("0 L/s")?;
        ensure!(
            !plain || ui.cell("Rain tank")?.inverse(),
            "rain {:?} {:?}\n{}",
            ui.find("Rain tank")?,
            ui.cell("Rain tank")?,
            ui.text()
        );
        ui.copy("Rain tank\toffline")?;
        ui.quit("\x03", Mouse::Click)?;
    }
    Ok(())
}

pub(super) fn kitty(binary: &Path) -> Result<()> {
    for (cols, terminal, plain) in [
        (80, "rex", false),
        (80, "rex", true),
        (120, "unknown", false),
    ] {
        let mut program = command(binary);
        program.env("TERM_PROGRAM", terminal);
        if plain {
            program.env("NO_COLOR", "1");
        }
        let mut ui = Session::start(&mut program, cols, 34)?;
        ui.wait("Signal colors")?;
        ui.send("v")?;
        for label in ["Coral", "Amber", "Jade"] {
            ui.wait(label)?;
            ensure!(ui.find(label)?.1 == 2);
        }
        ui.quit("q", Mouse::Disabled)?;
        let frames = String::from_utf8_lossy(&ui.raw);
        let raw = frames
            .split_once("\x1b[?1049l")
            .context("leave alternate screen")?
            .0;
        if terminal != "rex" || plain {
            ensure!(!raw.contains("\x1b_G"));
            continue;
        }
        let mut uploads = BTreeSet::new();
        let mut placements = BTreeSet::new();
        let mut deletions = BTreeSet::new();
        let mut colors = BTreeSet::new();
        for packet in raw.split("\x1b_G").skip(1) {
            let command = packet
                .split_once("\x1b\\")
                .context("unterminated Kitty packet")?
                .0;
            let (header, data) = command.split_once(';').context("Kitty header")?;
            let mut fields = header.split(',');
            ensure!(fields.clone().any(|part| part == "q=2"));
            let id = fields
                .find_map(|field| field.strip_prefix("i="))
                .context("image id")?;
            if header.starts_with("a=t,") {
                ensure!(uploads.insert(id));
                colors.insert(STANDARD.decode(data)?);
            } else if header.starts_with("a=p,") {
                ensure!(placements.insert(id));
            } else if header.starts_with("a=d,d=I,") {
                ensure!(deletions.insert(id));
            }
        }
        ensure!(
            uploads.len() == 3 && uploads == placements && placements == deletions,
            "Kitty uploads {uploads:?} placements {placements:?} deletions {deletions:?}"
        );
        ensure!(
            colors == BTreeSet::from([vec![244, 106, 104], vec![247, 192, 86], vec![48, 193, 157]])
        );
    }
    Ok(())
}
