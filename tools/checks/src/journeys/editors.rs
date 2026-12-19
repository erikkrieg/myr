use super::{Mouse, Session, capture, command};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{env, fs, os::unix::fs::PermissionsExt, path::Path};

pub(super) fn editors(binary: &Path, output: Option<&Path>) -> Result<()> {
    recovery(binary, output)?;
    for mode in ["enabled", "disabled", "custom-filetype"] {
        neovim(binary, mode, output).with_context(|| format!("Neovim {mode}"))?;
    }
    for backend in ["rex", "zellij", "fallback"] {
        floating(binary, backend, output).with_context(|| format!("host {backend}"))?;
    }
    Ok(())
}

fn recovery(binary: &Path, output: Option<&Path>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = dir.path().join("ui.myr");
    let draft = config.with_extension("myr-draft").join("ui.myr");
    let editor = dir.path().join("edit.sh");
    fs::write(
        &editor,
        r#"set -eu
for last do :; done
printf '%s\n' "$EDITOR_PLAN" > "$last"
"#,
    )?;
    let start = |plan: &str| {
        Session::start(
            command(binary)
                .args(["--no-watch", "--user-config"])
                .arg(&config)
                .env("TUI_EDITOR_MODE", "suspend")
                .env(
                    "EDITOR",
                    shell_words::join(["sh", editor.to_str().unwrap()]),
                )
                .env("EDITOR_PLAN", plan),
            120,
            34,
        )
    };
    let mut ui = start("pane table {")?;
    ui.wait("Sample 001")?;
    ui.step(":editPaneConfig\r", "Configuration error")?;
    ensure!(!config.exists());
    ui.quit("\x03", Mouse::Click)?;
    ensure!(fs::read_to_string(&draft)?.contains("pane table {"));
    let mut ui = start("pane table {title:'recovered table'}")?;
    ui.wait("Draft retained")?;
    ui.wait(":discardConfig")?;
    capture::save(&ui, output, "layout-draft")?;
    ui.step(":editPaneConfig\r", "recovered table")?;
    ensure!(fs::read_to_string(config)?.contains("recovered table"));
    ensure!(!draft.exists());
    ui.quit("\x03", Mouse::Click)
}

fn neovim(binary: &Path, mode: &str, output: Option<&Path>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = dir.path().join("user.myr");
    let init = dir.path().join("user init.lua");
    let seen = dir.path().join("seen.json");
    let fixture = fs::read("editors/neovim/tests/session.lua")?;
    fs::write(&init, &fixture)?;
    let mut cmd = command(binary);
    cmd.args(["--no-watch", "--user-config"])
        .arg(&config)
        .env("TUI_EDITOR_MODE", "suspend")
        .env("NVIM_TEST_MODE", mode)
        .env("NVIM_TEST_SEEN", &seen)
        .env(
            "EDITOR",
            shell_words::join([
                "nvim",
                "--noplugin",
                "-u",
                init.to_str().unwrap(),
                "-i",
                "NONE",
                "-n",
            ]),
        );
    if mode == "disabled" {
        cmd.env("TUI_EDITOR_HIGHLIGHT", "0");
    }
    let mut ui = Session::start(&mut cmd, 120, 34)?;
    ui.wait("Sample 001")?;
    ui.step(":editConfig\r", "NVIM-CONFIG-READY")?;
    ui.wait_for("Neovim syntax report", |_| {
        fs::read(&seen).is_ok_and(|data| serde_json::from_slice::<Value>(&data).is_ok())
    })?;
    let info: Value = serde_json::from_slice(&fs::read(seen)?)?;
    ensure!(
        info["number"] == true && info["color"] == 0xd0a0f0,
        "{info}"
    );
    match mode {
        "enabled" => {
            ensure!(
                info["filetype"] == "myr" && info["syntax"] == "myr",
                "{info}"
            );
            ensure!(
                info["groups"]
                    == json!({"declaration":"myrDeclaration","key":"json5Key","grid":"myrQuotedReference","variant":"myrDimension"}),
                "{info}"
            );
        }
        "disabled" => ensure!(
            info["filetype"] != "myr" && info["runtime"].is_null(),
            "{info}"
        ),
        _ => ensure!(info["filetype"] == "json5", "{info}"),
    }
    capture::save(&ui, output, &format!("layout-neovim-{mode}"))?;
    ui.step(
        ":%s/\"title\": \"table\"/\"title\": \"nvim edited\"/g\r:wq\r",
        "Layout playground / Overview",
    )?;
    ui.wait("nvim edited")?;
    ensure!(fs::read_to_string(config)?.contains("nvim edited"));
    for name in ["buffer", "runtime"] {
        if let Some(file) = info[name].as_str() {
            ensure!(!Path::new(file).exists(), "leaked {name}");
        }
    }
    ensure!(fs::read(init)? == fixture);
    ui.quit("\x03", Mouse::Editor)
}

fn floating(binary: &Path, backend: &str, output: Option<&Path>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cli = root.join("multiplexer");
    let host = env::var("MYR_HOST_FIXTURE")
        .context("use just test-ui editors to build the editor host")?;
    let wrapper = fs::read_to_string("crates/myr/src/editor/external/fake_mux.sh")?;
    fs::write(
        &cli,
        format!(
            "#!/bin/sh\ntest_binary={}\n{wrapper}",
            shell_words::quote(&host)
        ),
    )?;
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o700))?;
    let fallback = backend == "fallback";
    if fallback {
        fs::write(root.join("reject"), "")?;
    }
    let config = root.join("user.myr");
    let editor = root.join("edit.sh");
    fs::write(
        &editor,
        r#"set -eu
root=$1
for last do :; done
echo started >> "$root/starts"
printf "screen Overview {title:'Live floating edit'}\n" > "$last"
printf '%s' "$last" > "$root/buffer"
echo "MUST NOT OVERWRITE"
echo "MUST NOT OVERWRITE" >&2
i=0
while [ -d "$root" ] && [ ! -e "$root/release" ] && [ "$i" -lt 300 ]; do
    sleep .05
    i=$((i + 1))
done
exit 7
"#,
    )?;
    let mut cmd = command(binary);
    cmd.arg("--user-config")
        .arg(&config)
        .env("TUI_EDITOR_MODE", "auto")
        .env("TUI_ZELLIJ", &cli)
        .env("TUI_REX", &cli)
        .env(
            "EDITOR",
            shell_words::join(["sh", editor.to_str().unwrap(), root.to_str().unwrap()]),
        );
    if backend == "rex" {
        cmd.env("REX_SESSION", "session:test")
            .env("REX_BLOCK", "block:origin");
    } else {
        cmd.env("ZELLIJ_SESSION_NAME", "test")
            .env("ZELLIJ_PANE_ID", "3");
    }
    let mut ui = Session::start(&mut cmd, 120, 34)?;
    ui.wait("Layout playground / Overview")?;
    ui.step("/012\r", "Filter: 012")?;
    let exits = |ui: &Session| ui.raw.windows(8).filter(|s| *s == b"\x1b[?1049l").count();
    let before = exits(&ui);
    ui.send(":editScreenConfig\r")?;
    ui.wait_for("editor launch", |_| root.join("buffer").exists())?;
    if fallback {
        ui.wait_for("terminal suspension", |ui| exits(ui) > before)?;
    } else {
        ui.wait("Layout playground / Live floating edit")?;
        ui.wait("Filter: 012")?;
        ensure!(Path::new(&fs::read_to_string(root.join("buffer"))?) != config);
        ensure!(fs::read_to_string(&config)?.contains("Live floating edit"));
        ensure!(exits(&ui) == before && !ui.text().contains("MUST NOT OVERWRITE"));
        capture::save(&ui, output, &format!("layout-{backend}"))?;
        ui.step(":editConfig\r", "An external editor is already open")?;
    }
    fs::write(root.join("release"), "")?;
    ui.wait("Layout playground / Live floating edit")?;
    ui.wait("EDITOR exited")?;
    ui.wait("Filter: 012")?;
    ensure!(fs::read_to_string(root.join("starts"))? == "started\n");
    ensure!(fallback || root.join("closed").exists());
    ui.quit("\x03", Mouse::Click)
}
