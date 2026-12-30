use crate::journeys;
use anyhow::{Context, Result, ensure};
use std::{fs, path::Path, process::Command};

mod config;
mod project;
use project::Project;

const LAYOUT: &str = r#"[dependencies.myr]
git = "https://github.com/erikkrieg/myr.git"
branch = "main"
default-features = false
features = ["layout-config"]
"#;

fn section<'a>(page: &'a str, title: &str) -> Result<&'a str> {
    let (_, body) = page
        .split_once(&format!("\n## {title}\n"))
        .with_context(|| format!("missing {title}"))?;
    Ok(body.split("\n## ").next().unwrap())
}

fn blocks<'a>(page: &'a str, language: &str) -> Vec<&'a str> {
    let mut blocks = Vec::new();
    let mut start = None;
    let mut offset = 0;
    for line in page.split_inclusive('\n') {
        if let Some(marker) = line.strip_prefix("```") {
            if let Some(begin) = start {
                if marker.trim().is_empty() {
                    blocks.push(&page[begin..offset]);
                    start = None;
                }
            } else if marker.trim() == language {
                start = Some(offset + line.len());
            }
        }
        offset += line.len();
    }
    blocks
}

fn block<'a>(page: &'a str, language: &str) -> Result<&'a str> {
    let blocks = blocks(page, language);
    ensure!(
        blocks.len() == 1,
        "expected one {language} block, found {}",
        blocks.len()
    );
    Ok(blocks[0])
}

pub fn snippets(bin: &Path) -> Result<()> {
    let project = Project::new(
        bin,
        "myr-docs",
        "myr",
        r#"features = ["layout-config","derive"]"#,
    )?;
    let paths = Command::new("git")
        .args(["ls-files", "-z", "--", "*.md"])
        .output()?;
    ensure!(paths.status.success(), "git ls-files failed");
    let mut count = 0;
    for path in std::str::from_utf8(&paths.stdout)?.split_terminator('\0') {
        let page = fs::read_to_string(path)?;
        for body in blocks(&page, "rust").into_iter().chain(blocks(&page, "rs")) {
            count += 1;
            let name = format!("myr_block_{count}");
            let preceding = page.split_once(body).unwrap().0;
            println!("{name}: {path}:{}", preceding.lines().count() + 1);
            let dir = project.example_dir(&name)?;
            fs::create_dir_all(&dir)?;
            let source = if body
                .lines()
                .any(|line| line.trim_start().starts_with("fn main("))
            {
                body.to_string()
            } else {
                format!("fn main()->Result<(),Box<dyn std::error::Error>>{{\n{body}\nOk(())\n}}\n")
            };
            fs::write(dir.join("main.rs"), source)?;
            if body.contains("include_str!(\"app.myr\")")
                || body.contains("include_str!(\"../app.myr\")")
            {
                let app = blocks(preceding, "text")
                    .into_iter()
                    .rev()
                    .find(|text| text.lines().any(|l| l.starts_with("screen ")))
                    .context("missing embedded screen")?;
                let layout = if body.contains("\"../app.myr\"") {
                    dir.parent().unwrap()
                } else {
                    &dir
                };
                fs::write(layout.join("app.myr"), app)?;
            }
        }
    }
    ensure!(count > 0, "no standalone Rust examples found");
    project.cargo("check", &["--bins", "--keep-going"])?;
    println!("PASS {count} standalone Rust examples");
    Ok(())
}

pub fn consumers(bin: &Path) -> Result<()> {
    for (name, source, dependency, features) in [
        ("myr-consumer", "tools/consumer.rs", "myr", ""),
        (
            "myr-macro-consumer",
            "tools/macro_consumer.rs",
            "ui",
            r#"features = ["derive"]"#,
        ),
    ] {
        let project = Project::new(bin, name, dependency, features)?;
        project.build(&fs::read_to_string(source)?)?;
        project.output(name, &[])?;
        println!("PASS {name}");
    }
    Ok(())
}

pub fn run(bin: &Path) -> Result<()> {
    quickstart(bin)?;
    config::settings(bin)?;
    config::catalog(bin)
}

fn quickstart(bin: &Path) -> Result<()> {
    let example = fs::read_to_string("crates/myr/examples/starter/main.rs")?;
    let (source, _) = example
        .split_once("\n#[cfg(test)]")
        .context("starter tests")?;
    for path in ["README.md", "crates/myr/docs/getting-started.md"] {
        let page = fs::read_to_string(path)?;
        ensure!(block(&page, "toml")? == LAYOUT, "{path} dependency differs");
        ensure!(
            block(&page, "rust")? == source,
            "{path} differs from the starter"
        );
        ensure!(
            block(&page, "text")? == journeys::STARTER_OVERRIDE,
            "{path} differs from the starter theme override"
        );
    }
    let name = "myr-first-app";
    let project = Project::layout(bin, name)?;
    project.build(source)?;
    journeys::starter(&bin.join(name), None)?;
    println!("PASS README and getting started");
    Ok(())
}
