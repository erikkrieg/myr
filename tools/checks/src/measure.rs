use crate::terminal::{Mouse, Session, command};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    env::consts,
    fs,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

fn output(cmd: &mut Command) -> Result<String> {
    let result = cmd.output()?;
    ensure!(
        result.status.success(),
        "{cmd:?} failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(String::from_utf8(result.stdout)?)
}

fn sample(pid: &str) -> Result<(f64, u64)> {
    let row = output(Command::new("ps").args(["-p", pid, "-o", "time=,rss="]))?;
    let mut columns = row.split_whitespace();
    let cpu = columns
        .next()
        .context("CPU time")?
        .split(':')
        .try_fold(0., |seconds, part| {
            part.parse::<f64>().map(|n| seconds * 60. + n)
        })?;
    Ok((cpu, columns.next().context("RSS")?.parse()?))
}

pub fn run(examples: &Path) -> Result<()> {
    let core: Value = serde_json::from_str(&output(&mut Command::new(examples.join("measure")))?)?;
    let dir = tempfile::tempdir()?;
    let config = dir.path().join("ui.myr");
    fs::write(&config, "")?;
    let mut ui = Session::start(
        command(examples.join("layout"))
            .arg("--user-config")
            .arg(&config),
        120,
        34,
    )?;
    ui.wait("Sample 001")?;
    ui.drain(Duration::from_millis(200))?;
    let child = output(Command::new("pgrep").arg("-P").arg(ui.pid().to_string()))?;
    let pid = child.trim();
    ensure!(pid.parse::<u32>().is_ok(), "expected one app child");
    let (cpu, rss) = sample(pid)?;
    let bytes = ui.raw.len();
    let started = Instant::now();
    ui.drain(Duration::from_secs(2))?;
    let elapsed = started.elapsed();
    let idle = ui.raw.len() - bytes;
    let (after, after_rss) = sample(pid)?;
    let mut reloads = Vec::new();
    for i in 0..3 {
        let next = config.with_extension("next");
        fs::write(&next, format!("screen Overview {{title:'Measured {i}'}}"))?;
        let start = Instant::now();
        fs::rename(next, &config)?;
        ui.wait(&format!("Layout playground / Measured {i}"))?;
        reloads.push(start.elapsed().as_secs_f64() * 1000.);
    }
    ui.quit("\x03", Mouse::Click)?;
    let summary = json!({"host": consts::OS, "machine": consts::ARCH, "core": core, "terminal":{
        "idle_wall_seconds":elapsed.as_secs_f64(),"idle_cpu_seconds":after-cpu,
        "idle_output_bytes":idle,"rss_kib":rss.max(after_rss),"reload_ms":reloads,
    }});
    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(())
}
