use anyhow::{Result, ensure};
use std::{fs, io::Write, path::Path, process::Command};
use tempfile::TempDir;

pub(super) struct Project<'a> {
    bin: &'a Path,
    dir: TempDir,
}

impl<'a> Project<'a> {
    pub fn layout(bin: &'a Path, name: &str) -> Result<Self> {
        Self::new(
            bin,
            name,
            "myr",
            "default-features = false\nfeatures = [\"layout-config\"]",
        )
    }

    pub fn new(bin: &'a Path, name: &str, alias: &str, features: &str) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir(root.join("src"))?;
        let path = serde_json::to_string(&fs::canonicalize("crates/myr")?)?;
        fs::write(
            root.join("Cargo.toml"),
            format!(
                r#"[workspace]
[package]
name = "{name}"
version = "0.0.0"
edition = "2024"
publish = false

[dependencies.{alias}]
package = "myr"
path = {path}
{features}
"#
            ),
        )?;
        // Cargo prunes this disposable lock to the consumer's dependencies.
        fs::copy("Cargo.lock", root.join("Cargo.lock"))?;
        Ok(Self { bin, dir })
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn example_dir(&self, name: &str) -> Result<std::path::PathBuf> {
        let mut manifest = fs::OpenOptions::new()
            .append(true)
            .open(self.root().join("Cargo.toml"))?;
        writeln!(
            manifest,
            "\n[[bin]]\nname = \"{name}\"\npath = \"{name}/src/main.rs\""
        )?;
        Ok(self.root().join(name).join("src"))
    }

    pub fn build(&self, source: &str) -> Result<()> {
        fs::write(self.root().join("src/main.rs"), source)?;
        self.cargo("build", &[])
    }

    pub fn cargo(&self, action: &str, args: &[&str]) -> Result<()> {
        let status = Command::new("cargo")
            .current_dir(self.root())
            .env("CARGO_TARGET_DIR", self.bin.parent().unwrap())
            .args([action, "--offline", "--jobs", "2"])
            .args(args)
            .status()?;
        ensure!(status.success(), "{action} failed in example project");
        Ok(())
    }

    pub fn command(&self, name: &str) -> Command {
        let mut cmd = Command::new(self.bin.join(name));
        cmd.current_dir(self.root());
        cmd
    }

    pub fn output(&self, name: &str, args: &[&str]) -> Result<String> {
        let result = self.command(name).args(args).output()?;
        ensure!(
            result.status.success(),
            "{name} {args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(String::from_utf8(result.stdout)?.trim().to_string())
    }
}
