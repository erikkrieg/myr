use super::*;
use std::{os::unix::fs::symlink, process::Command};

#[test]
fn split_terms_and_unsafe_artifacts() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let rules = tmp.path().join("rules");
    fs::write(&rules, "example\n")?;
    let mut scan = Scan::read(&rules)?;
    let dir = tmp.path().join("output");
    fs::create_dir(&dir)?;
    ensure!(scan.artifact(&dir).is_err());
    let file = dir.join("Example");
    let mut contents = vec![0; CHUNK - 1];
    contents.extend("EXAMPLE".encode_utf16().flat_map(u16::to_be_bytes));
    fs::write(&file, &contents)?;
    scan.artifact(&dir)?;
    ensure!(scan.hits["artifact_file"] == 1 && scan.hits["artifact_path"] == 1);
    ensure!(
        scan.contents("file", &mut &contents[..], contents.len() as u64 + 1)
            .is_err()
    );
    symlink(&file, dir.join("unsafe"))?;
    ensure!(scan.artifact(&dir).is_err());
    fs::hard_link(&rules, tmp.path().join("alias"))?;
    ensure!(Scan::read(&rules).is_err());
    Ok(())
}

#[test]
fn deleted_names_and_annotated_tags_are_scanned_without_gitlinks() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let repo = tmp.path().join("repo");
    let rules = tmp.path().join("rules");
    let release = tmp.path().join("release");
    fs::create_dir(&repo)?;
    fs::create_dir(&release)?;
    fs::write(release.join("file"), "public sample")?;
    let git = |args: &[&str]| -> Result<String> {
        let output = Command::new("git")
            .current_dir(&repo)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", tmp.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args([
                "-c",
                "user.name=Demo",
                "-c",
                "user.email=demo@example.invalid",
            ])
            .args(args)
            .output()?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(String::from_utf8(output.stdout)?.trim().to_string())
    };
    git(&["init", "-b", "main"])?;
    fs::create_dir(repo.join("Archive"))?;
    fs::write(repo.join("Archive/Record\none"), "synthetic marker")?;
    git(&["add", "."])?;
    git(&["commit", "-m", "test: create example"])?;
    git(&["rm", "-r", "Archive"])?;
    fs::write(repo.join("clean"), "clean")?;
    git(&["add", "."])?;
    git(&["commit", "-m", "test: replace example"])?;
    git(&["tag", "-a", "v1", "-m", "tagged marker"])?;
    let main = git(&["rev-parse", "HEAD"])?;
    let tag = git(&["rev-parse", "refs/tags/v1"])?;
    let check = |head: &str, tag: &str| {
        scan(
            [
                "--repo".into(),
                repo.display().to_string(),
                "--ref".into(),
                format!("refs/heads/main={head}"),
                "--ref".into(),
                format!("refs/tags/v1={tag}"),
                "--rules".into(),
                rules.display().to_string(),
                "--artifact".into(),
                release.display().to_string(),
            ]
            .into_iter(),
            &mut "test",
        )
    };
    fs::write(&rules, "no match")?;
    ensure!(check(&main, &tag)?.hits.is_empty());
    ensure!(check(&main, &main).is_err());
    fs::write(&rules, "marker\narchive/record")?;
    let hits = check(&main, &tag)?.hits;
    ensure!(hits["blob"] == 1 && hits["git_path"] == 1 && hits["tag"] == 1);
    git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{main},nested"),
    ])?;
    git(&["commit", "-m", "test: add gitlink"])?;
    ensure!(check(&main, &tag).is_err());
    ensure!(check(&git(&["rev-parse", "HEAD"])?, &tag).is_err());
    Ok(())
}
