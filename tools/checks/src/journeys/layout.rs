use super::{Mouse, Session, capture, command};
use anyhow::{Result, ensure};
use std::{fs, path::Path, time::Duration};
use vt100::Color::{self, Default as Terminal, Rgb};

pub(super) fn layout(binary: &Path, output: Option<&Path>) -> Result<()> {
    for width in [80, 120] {
        let mut cmd = command(binary);
        cmd.arg("--rust-defaults");
        if width == 80 {
            cmd.env("NO_COLOR", "1");
        }
        let mut ui = Session::start(&mut cmd, width, 34)?;
        ui.wait("Sample 001")?;
        ui.wait("Layout playground / Overview")?;
        ensure!(ui.text().contains("Application-provided content") == (width >= 100));
        ui.step("jj/012\r", "Filter: 012")?;
        ui.step(":go Table only\r", "Layout playground / Table only")?;
        ui.wait("Sort: Name ↓")?;
        ui.step(":history\r/Overview\r\r", "Layout playground / Overview")?;
        ui.wait("Filter: 012")?;
        ui.step("?", "Contextual help")?;
        ui.send("\x1b")?;
        ui.quit("\x03", Mouse::Click)?;
    }

    let root = tempfile::tempdir()?;
    let config = root.path().join("user.myr");
    fs::write(&config, "app {startScreen:'Spans'}")?;
    let mut ui = Session::start(
        command(binary)
            .arg("--user-config")
            .arg(&config)
            .env("NO_COLOR", "1"),
        60,
        17,
    )?;
    ui.wait("60 columns × 17 rows")?;
    ui.step("/012\r", "1 visible sample")?;
    ui.step(":panes\r/notes\r\r", "Application-provided")?;
    ui.step("iKept ", "Kept")?;
    ui.step("\x1b", "NORMAL")?;
    ui.step("\x1b", "Filter: 012")?;
    ui.absent("Kept")?;
    for (cols, rows) in [(70, 17), (90, 18), (60, 14), (30, 8), (60, 17)] {
        ui.resize(cols, rows)?;
        ui.drain(Duration::from_millis(150))?;
        ui.wait("Sample 012")?;
        ensure!(ui.text().contains("Kept") == (cols >= 70), "{}", ui.text());
    }
    ui.wait("60 columns × 17 rows")?;
    capture::save(&ui, output, "layout-compact")?;
    ui.quit("\x03", Mouse::Click)?;
    reload(binary, &config, output)
}

fn reload(binary: &Path, config: &Path, output: Option<&Path>) -> Result<()> {
    fs::write(
        config,
        "screen Overview [table notes]\nscreen Custom [table]\n",
    )?;
    let mut ui = Session::start(command(binary).arg("--user-config").arg(config), 120, 34)?;
    ui.wait("Layout playground / Overview")?;
    ui.step(&format!("/Sample\r{}", "j".repeat(39)), "Sample 040")?;
    fs::write(
        config,
        "pane table {title:'Live samples',columns:['Value','Name']}\nscreen Overview {title:'Live overview'} [notes table]\nscreen Custom [table]\n",
    )?;
    ui.wait("Layout playground / Live overview")?;
    ui.wait("Live samples")?;
    ui.wait("Filter: Sample")?;
    ui.wait("Sample 040")?;
    fs::write(config, "screen Overview [missing]\n")?;
    ui.wait("Configuration error")?;
    ui.wait("Layout playground / Live overview")?;
    ui.step(":configErrors\r", "Configuration errors")?;
    ui.step("/missing\r", "Filter: missing")?;
    capture::save(&ui, output, "layout-diagnostics")?;
    ui.send("\x1b")?;
    let replacement = config.with_extension("new");
    fs::write(
        &replacement,
        "screen Overview {title:'Recovered'} [table notes]\nscreen Custom [table]\n",
    )?;
    fs::rename(replacement, config)?;
    ui.wait("Layout playground / Recovered")?;
    ui.absent("Configuration error")?;
    ui.wait("Sample 040")?;
    ui.step(":go Custom\r", "Layout playground / Custom")?;
    ui.send("jj")?;
    fs::write(
        config,
        "screen Overview {title:'Updated history'} [table notes]\n",
    )?;
    ui.wait("Custom (removed from config)")?;
    ui.step(
        ":history\r/Updated history\r\r",
        "Layout playground / Updated history",
    )?;
    ui.wait("Sample 040")?;
    ui.wait("Filter: Sample")?;
    ui.quit("\x03", Mouse::Click)?;

    fs::write(config, "app {startScreen:'Floating'}")?;
    let mut ui = Session::start(command(binary).arg("--user-config").arg(config), 120, 34)?;
    ui.wait("Layout playground / Floating")?;
    ui.step("/012\r :panes\r/notes\r\r", "Application-provided content")?;
    ui.step("iRetained draft. ", "INSERT")?;
    for cols in [80, 120] {
        ui.resize(cols, 34)?;
        ui.drain(Duration::from_millis(150))?;
        ui.wait("Retained draft.")?;
        ensure!(ui.text().matches("Application-provided content").count() == 1);
    }
    fs::write(
        config,
        "screen Floating {floating:[],title:'Grid reloaded'} [table notes]",
    )?;
    ui.drain(Duration::from_millis(500))?;
    ensure!(!ui.text().contains("Grid reloaded"));
    ui.step("\x1b", "Grid reloaded")?;
    ui.wait("Retained draft.")?;
    ui.quit("\x03", Mouse::Click)?;

    fs::write(config, "screen Overview {title:'Original'} [table]\n")?;
    let mut ui = Session::start(
        command(binary)
            .arg("--no-watch")
            .arg("--user-config")
            .arg(config),
        120,
        34,
    )?;
    ui.wait("Layout playground / Original")?;
    fs::write(config, "screen Overview {title:'Manual reload'} [table]\n")?;
    ui.drain(Duration::from_millis(700))?;
    ensure!(ui.text().contains("Layout playground / Original"));
    ui.step(":reloadConfig\r", "Layout playground / Manual reload")?;
    ui.quit("\x03", Mouse::Click)
}

fn background(ui: &mut Session, color: Color) -> Result<()> {
    ui.wait_for(&format!("background {color:?}"), |ui| {
        ui.screen().cell(0, 0).unwrap().bgcolor() == color
    })
}

pub(super) fn themes(examples: &Path, output: Option<&Path>) -> Result<()> {
    let root = tempfile::tempdir()?;
    let config = root.path().join("user.myr");
    let slate = Rgb(0x17, 0x21, 0x2d);
    let lavender = Rgb(0x18, 0x16, 0x22);
    let paper = Rgb(0xf5, 0xf1, 0xe9);
    for (name, color) in [
        ("terminal", Terminal),
        ("lavender", lavender),
        ("slate", slate),
        ("paper", paper),
        ("catppuccin-mocha", Rgb(0x1e, 0x1e, 0x2e)),
        ("catppuccin-latte", Rgb(0xef, 0xf1, 0xf5)),
        ("dracula", Rgb(0x28, 0x2a, 0x36)),
        ("no-color", Terminal),
    ] {
        let mut cmd = command(examples.join("showcase"));
        cmd.arg("--user-config").arg(&config);
        if name == "no-color" {
            cmd.env("NO_COLOR", "1");
        } else {
            fs::write(&config, format!("app {{theme:'{name}'}}"))?;
        }
        let mut ui = Session::start(&mut cmd, 100, 38)?;
        ui.wait("Retry after 30 seconds")?;
        background(&mut ui, color)?;
        ui.wait_for(&format!("full {name} frame"), |ui| {
            ui.screen().cell(37, 99).unwrap().bgcolor() == color
        })?;
        if name == "no-color" {
            ensure!(!ui.raw.windows(5).any(|v| v == b"38;2;" || v == b"48;2;"));
        }
        capture::save(&ui, output, &format!("theme-{name}"))?;
        ui.quit("\x03", Mouse::Click)?;
    }
    let palette = root.path().join("dusk.json5");
    let original = "app {theme:'dusk',themes:{dusk:{file:'dusk.json5'}}}";
    fs::write(&config, original)?;
    fs::write(&palette, "{base:'slate'}")?;
    let layout = examples.join("layout");
    let mut ui = Session::start(command(&layout).arg("--user-config").arg(&config), 120, 34)?;
    ui.wait("Layout playground / Overview")?;
    background(&mut ui, slate)?;
    ui.step(
        "/012\r:panes\r/notes\r\riRetained draft. \x1b",
        "Retained draft.",
    )?;
    fs::write(&palette, "{base:'paper'}")?;
    background(&mut ui, paper)?;
    ui.wait("Filter: 012")?;
    ui.step("?", "Contextual help")?;
    capture::save(&ui, output, "theme-paper-help")?;
    ui.send("\x1b")?;
    fs::write(&palette, "{colors:{accent:'broken'}}")?;
    ui.wait("Expected #RRGGBB")?;
    background(&mut ui, paper)?;
    fs::write(&palette, "{base:'lavender'}")?;
    background(&mut ui, lavender)?;
    ui.wait("Retained draft.")?;
    ui.step(":theme\r", "Themes")?;
    ui.send("/paper")?;
    background(&mut ui, paper)?;
    ui.send("\x1b")?;
    background(&mut ui, lavender)?;
    ui.send("\x1b")?;
    ui.absent("Themes")?;
    ensure!(fs::read_to_string(&config)? == original);
    ui.step(":theme\r/paper\r\r", "Retained draft.")?;
    ui.absent("Themes")?;
    background(&mut ui, paper)?;
    ui.quit("\x03", Mouse::Click)?;
    let mut ui = Session::start(command(layout).arg("--user-config").arg(config), 120, 34)?;
    ui.wait("Sample 001")?;
    background(&mut ui, paper)?;
    ui.quit("\x03", Mouse::Click)
}
