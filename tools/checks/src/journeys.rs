use crate::{
    capture,
    terminal::{Mouse, Session, command},
};
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    path::Path,
    time::{Duration, Instant},
};

mod data;
mod editors;
mod interaction;
mod layout;
mod playground;

pub fn run(bin: &Path, output: Option<&Path>, mut cases: Vec<String>) -> Result<()> {
    let examples = bin.join("examples");
    let available = [
        "docs",
        "text",
        "pointer",
        "flow",
        "kitty",
        "neovim",
        "background",
        "shared-data",
        "directory",
        "layout",
        "themes",
        "editors",
        "playground",
        "driver",
    ];
    if cases.is_empty() {
        cases = available.map(String::from).to_vec();
    }
    for case in cases {
        let start = Instant::now();
        match case.as_str() {
            "docs" => docs(&examples, output),
            "text" => interaction::text(&examples.join("showcase"), output),
            "pointer" => interaction::pointer(),
            "flow" => interaction::flow(&examples.join("flow"), output),
            "kitty" => interaction::kitty(&examples.join("kitty")),
            "neovim" => neovim(output),
            "playground" => playground::run(&examples.join("playground"), output),
            "driver" => playground::driver(),
            "editors" => editors::editors(&examples.join("layout"), output),
            "layout" => layout::layout(&examples.join("layout"), output),
            "themes" => layout::themes(&examples, output),
            "background" => data::background(&examples.join("background"), output),
            "shared-data" => data::shared(&examples.join("shared-data"), output),
            "directory" => data::directory(&examples.join("directory"), output),
            _ => anyhow::bail!("unknown case {case}. Choose from {}", available.join(", ")),
        }
        .with_context(|| format!("terminal case {case}"))?;
        println!("PASS {case} ({:.2?})", start.elapsed());
    }
    Ok(())
}

fn docs(examples: &Path, output: Option<&Path>) -> Result<()> {
    let mut ui = Session::start(&mut command(examples.join("showcase")), 100, 38)?;
    ui.wait("response body")?;
    ui.wait("Retry after 30 seconds")?;
    for label in [
        "PANE · NORMAL · Shift-H/J/K/L switch pane",
        "request settings",
        "[ save ]",
        "diagnostics",
        "latency",
    ] {
        ui.wait(label)?;
    }
    capture::save(&ui, output, "showcase")?;
    ui.step("j", "201 · 87 ms")?;
    ui.step("es", "Saved sandbox profile")?;
    ui.send("d/absent")?;
    ui.step("\x1b", "Retry after 30 seconds")?;
    ui.quit("\x03", Mouse::Click)?;

    let mut ui = Session::start(
        command(examples.join("playground")).args(["--rows", "24"]),
        120,
        34,
    )?;
    for label in [
        "24 visible",
        "UI playground",
        "/ Filter:",
        "s Sort: Name",
        "Row 1/24",
        "0 marked",
    ] {
        ui.wait(label)?;
    }
    capture::save(&ui, output, "playground")?;
    ui.step("?", "Focused pane")?;
    ui.wait("Contextual help")?;
    ui.wait("/ Filter:")?;
    capture::save(&ui, output, "help")?;
    ui.quit("\x03", Mouse::ClickWithFocus)?;
    starter(&examples.join("starter"), output)
}

pub(super) const STARTER_OVERRIDE: &str = "app { theme: 'paper' }\n";

pub fn starter(binary: &Path, output: Option<&Path>) -> Result<()> {
    use vt100::Color::{Default, Idx, Rgb};

    let root = tempfile::tempdir()?;
    let config = root.path().join("ui.myr");
    fs::write(&config, "")?;
    let mut ui = Session::start(
        command(binary)
            .env("XDG_CONFIG_HOME", root.path())
            .arg("--config")
            .arg(&config),
        60,
        14,
    )?;
    ui.wait("Saved: Ada · platform")?;
    ui.wait("NORMAL")?;
    ui.step("?", "Contextual help")?;
    ui.send("\x1b")?;
    ui.absent("Contextual help")?;
    ui.step("jkji", "INSERT")?;
    ui.step("\x15jupiterq", "jupiterq")?;
    ui.send("\x7f")?;
    ui.absent("jupiterq")?;
    for label in [
        "INSERT",
        "team",
        "jupiter",
        "[ apply ]",
        "Saved: Ada · platform",
    ] {
        ui.wait(label)?;
    }
    capture::save(&ui, output, "starter")?;
    ui.step("\x1b", "NORMAL")?;
    let draft = ui.text();
    let focused_team = |ui: &Session| {
        ui.cell("team *")
            .map(|cell| (cell.fgcolor(), cell.bgcolor()))
    };
    let terminal = (Idx(5), Default);
    let paper = (Rgb(0x6e, 0x43, 0xa3), Rgb(0xf5, 0xf1, 0xe9));
    ensure!(
        focused_team(&ui)? == terminal,
        "expected team focus\n{draft}"
    );
    for (source, colors) in [(STARTER_OVERRIDE, paper), ("", terminal)] {
        fs::write(&config, source)?;
        ui.wait_for(&format!("focused team with colors {colors:?}"), |ui| {
            focused_team(ui).is_ok_and(|actual| actual == colors)
        })?;
        let text = ui.text();
        ensure!(
            text.lines()
                .map(str::trim_end)
                .eq(draft.lines().map(str::trim_end)),
            "reload changed the draft or layout\n{draft}\n{text}"
        );
    }
    ui.step(":w", "COMMAND")?;
    ui.step("\r", "Saved: Ada · jupiter")?;
    ui.send("i\x15orbit")?;
    ui.send("\x1b")?;
    ui.step("a", "Saved: Ada · orbit")?;
    ui.send("i\x15platform")?;
    ui.send("\x1b")?;
    ui.step("j\r", "Saved: Ada · platform")?;
    ui.quit("q", Mouse::Click)
}

fn neovim(output: Option<&Path>) -> Result<()> {
    let runtime = env::var_os("MYR_NVIM_RUNTIME").unwrap_or_else(|| "editors/neovim".into());
    let runtime = fs::canonicalize(runtime)?;
    let fixture = fs::canonicalize("editors/neovim/tests/example.myr")?;
    let mut ui = Session::start(
        command("nvim")
            .env("MYR_NVIM_RUNTIME", runtime)
            .args([
                "-u",
                "NONE",
                "-i",
                "NONE",
                "-n",
                "--cmd",
                "lua vim.opt.rtp:prepend(vim.env.MYR_NVIM_RUNTIME)",
                "--cmd",
                "filetype on",
                "--cmd",
                "syntax enable",
                "+set number termguicolors",
            ])
            .arg(fixture),
        120,
        34,
    )?;
    ui.wait("Synthetic layout")?;
    ui.drain(Duration::from_millis(100))?;
    ensure!(
        !ui.text().contains("E484") && !ui.text().contains("E410"),
        "{}",
        ui.text()
    );
    let style = |word| -> Result<_> {
        let cell = ui.cell(word)?;
        Ok((cell.fgcolor(), cell.bold()))
    };
    for (a, b) in [
        ("pane", "'café'"),
        ("custom-key", "0x2A"),
        ("account/history", "Synthetic layout"),
    ] {
        ensure!(style(a)? != style(b)?, "{a} and {b} have the same style");
    }
    capture::save(&ui, output, "neovim-layout")?;
    ui.quit(":qa!\r", Mouse::Editor)
}

pub fn demos(bin: &Path) -> Result<()> {
    for (name, ready, keys, expected, mouse) in [
        (
            "showcase",
            "Retry after 30 seconds",
            "j",
            "201 · 87 ms",
            Mouse::Click,
        ),
        (
            "playground",
            "500 visible",
            " j ",
            "2 marked",
            Mouse::ClickWithFocus,
        ),
        (
            "layout",
            "Layout playground / Overview",
            ":go Table only\r",
            "Layout playground / Table only",
            Mouse::Click,
        ),
        (
            "background",
            "Record list",
            "\r",
            "Saved revision 1",
            Mouse::Disabled,
        ),
        (
            "shared-data",
            "1640 hours planned",
            "/Project 01\r",
            "Filter: Project 01",
            Mouse::Disabled,
        ),
    ] {
        let (cols, rows) = if name == "showcase" {
            (100, 38)
        } else {
            (120, 34)
        };
        let mut ui = Session::start(&mut command(bin.join(format!("myr-{name}"))), cols, rows)?;
        ui.wait(ready)?;
        ui.step(keys, expected)?;
        ui.quit("q", mouse)?;
        println!("PASS myr-{name}");
    }
    Ok(())
}
