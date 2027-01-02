use super::{LAYOUT, Project, block, blocks, section};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{fs, path::Path};

fn shell_script<'a>(blocks: impl IntoIterator<Item = &'a str>) -> String {
    blocks
        .into_iter()
        .collect::<String>()
        .replace("\\\r\n", "")
        .replace("\\\n", "")
}

pub(super) fn settings(bin: &Path) -> Result<()> {
    let recipe = fs::read_to_string("crates/myr/docs/recipes/configuration.md")?;
    let typed = section(&recipe, "Bind typed widget settings")?;
    let guide = fs::read_to_string("crates/myr/docs/recipes/input-routing.md")?;
    let navigation = section(&guide, "Configure navigation")?;
    let layout = fs::read_to_string("crates/myr/docs/layout.md")?;
    let layers = section(&layout, "Embedded screens and overrides")?;
    ensure!(block(typed, "toml")? == LAYOUT);
    let [app, user] = pair(typed)?;
    let [embedded, overrides] = pair(layers)?;
    ensure!(app == embedded);
    let name = "profile-settings";
    let project = Project::layout(bin, name)?;
    let root = project.root();
    fs::write(root.join("app.myr"), app)?;
    fs::write(root.join("src/main.rs"), block(typed, "rust")?)?;
    fs::create_dir(root.join("examples"))?;
    fs::write(
        root.join("examples/navigation.rs"),
        block(navigation, "rust")?,
    )?;
    project.cargo("build", &["--bin", name, "--example", "navigation"])?;
    let ui = root.join("ui.myr");
    for (source, expected) in [
        ("", "wrap = true"),
        (user, "wrap = false"),
        (overrides, "wrap = true"),
    ] {
        fs::write(&ui, source)?;
        ensure!(
            project.output(name, &[])? == expected,
            "{source} should produce {expected}"
        );
    }
    for (setting, reason) in [
        ("wrap: 'no'", "boolean"),
        ("wrapLines: true", "unknown field"),
    ] {
        fs::write(&ui, format!("pane profile {{ {setting} }}"))?;
        let invalid = project.command(name).output()?;
        let message = String::from_utf8(invalid.stderr)?;
        ensure!(
            !invalid.status.success() && message.contains("ui.myr") && message.contains(reason),
            "{message}"
        );
    }
    let trace = "examples/navigation";
    let runs = shell_script([block(navigation, "sh")?])
        .lines()
        .map(|line| {
            let words = shell_words::split(line)?;
            ensure!(words.starts_with(&[
                "cargo".into(),
                "run".into(),
                "--example".into(),
                "navigation".into(),
                "--".into()
            ]));
            project.output(
                trace,
                &words[5..].iter().map(String::as_str).collect::<Vec<_>>(),
            )
        })
        .collect::<Result<Vec<_>>>()?;
    let expected = [
        "L b PANE · NORMAL Handled\nJ d PANE · NORMAL Handled\nH c PANE · NORMAL Handled\nK a PANE · NORMAL Handled\nEsc a PANE · NORMAL Action(Parent, 1)",
        "l b SCREEN · NORMAL Handled\nEnter b PANE · NORMAL Handled\nEnter b PANE · NORMAL Message(1)\n/ b PANE · FILTER Handled\nq b PANE · FILTER Handled\nEsc b PANE · NORMAL Handled\nEsc b SCREEN · NORMAL Handled\nh a SCREEN · NORMAL Handled\nSpace a PANE · NORMAL Handled\nEsc a SCREEN · NORMAL Handled\nEsc a SCREEN · NORMAL Action(Parent, 1)",
        "h a NORMAL Action(Parent, 1)\nl a NORMAL Message(1)",
    ];
    ensure!(runs.len() == expected.len());
    for (run, want) in runs.iter().zip(expected) {
        let (events, end) = run.rsplit_once('\n').context("empty trace")?;
        ensure!(
            events == want && end.ends_with("Action(Custom(\"quit\"), 1)"),
            "navigation trace:\n{run}"
        );
    }
    ensure!(
        project
            .output(trace, &[overrides, "Esc"])?
            .contains("Action(Parent, 1)")
    );
    ensure!(
        !project
            .output(trace, &[&overrides.replace("true", "false"), "Esc"])?
            .contains("Parent")
    );
    println!("PASS typed settings and navigation");
    Ok(())
}

fn pair(text: &str) -> Result<[&str; 2]> {
    blocks(text, "text")
        .try_into()
        .map_err(|_| anyhow::anyhow!("expected an embedded layout and user override"))
}

pub(super) fn catalog(bin: &Path) -> Result<()> {
    let guide = fs::read_to_string("docs/catalogs.md")?;
    let export = section(&guide, "Export from your app")?;
    let settings = section(&guide, "Describe application settings")?;
    let explain = section(&guide, "Explain an override")?;
    ensure!(block(export, "toml")? == LAYOUT);
    let name = "banner-catalog";
    let project = Project::layout(bin, name)?;
    let embedded = project.root().join("app.myr");
    let ui = project.root().join("ui.myr");
    fs::write(&embedded, block(export, "text")?)?;
    fs::write(&ui, "")?;
    project.build(block(settings, "rust")?)?;
    let script = shell_script(
        blocks(settings, "sh")
            .into_iter()
            .chain(blocks(explain, "sh")),
    );
    let commands = script
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let [first, check, banner, title, second, events] = commands.as_slice() else {
        anyhow::bail!("expected six catalog commands")
    };
    let run = |words: &[&str]| match words {
        ["cargo", "run", "--quiet", "--", args @ ..] => project.output(name, args),
        ["myr-config", args @ ..] => project.output("myr-config", args),
        _ => anyhow::bail!("unexpected catalog command {words:?}"),
    };
    let describe = |args: &[&str]| -> Result<Value> { Ok(serde_json::from_str(&run(args)?)?) };
    run(first)?;
    run(check)?;
    let default = describe(banner)?;
    ensure!(
        default["value"] == "\"Activity\""
            && default["layer"] == "Application"
            && default["source"]["name"] == "app.myr"
            && default["description"] == "Heading above the logs",
        "{default}"
    );
    fs::write(&ui, block(explain, "text")?)?;
    run(check)?;
    ensure!(describe(banner)? == serde_json::from_str::<Value>(block(explain, "json")?)?);
    ensure!(describe(title)?["value"] == "\"Logs\"");
    let layout = fs::read_to_string("crates/myr/docs/layout.md")?;
    let settings = section(&layout, "Application settings")?;
    let table = settings
        .split("\n\n")
        .find(|p| p.starts_with("| Myr key |"))
        .context("reserved keys")?;
    let mut keys = table
        .lines()
        .skip(2)
        .map(|row| {
            row.split('|')
                .nth(1)
                .unwrap_or_default()
                .trim()
                .trim_matches('`')
        })
        .collect::<Vec<_>>();
    keys.sort();
    ensure!(
        keys == [
            "background",
            "backgroundImage",
            "floatingOverlay",
            "graphics",
            "navigationKeys",
            "startScreen",
            "style",
            "theme",
            "themes"
        ]
    );
    for key in keys {
        let path = format!("/{key}");
        let mut args = banner.clone();
        *args.last_mut().context("missing setting")? = &path;
        let info = describe(&args)?;
        let description = info["description"]
            .as_str()
            .context("missing description")?;
        ensure!(!description.is_empty());
        let expected = match key {
            "background" => ("\"default\"", "gradient"),
            "backgroundImage" => ("null", "PNG"),
            "graphics" => ("\"text\"", "kitty"),
            "navigationKeys" => ("\"shiftHjkl\"", "shiftHjkl (default)"),
            "style" => ("\"classic\"", "tiles"),
            _ => continue,
        };
        ensure!(
            info["value"] == expected.0 && description.contains(expected.1),
            "{key}: {info}"
        );
    }
    fs::write(ui, "")?;
    fs::write(
        embedded,
        block(export, "text")?.replace("Activity", "Events"),
    )?;
    ensure!(describe(banner)? == default);
    project.cargo("build", &["--locked"])?;
    run(second)?;
    ensure!(describe(banner)? == default);
    ensure!(describe(events)?["value"] == "\"Events\"");
    println!("PASS catalog snapshots and CLI overrides");
    Ok(())
}
