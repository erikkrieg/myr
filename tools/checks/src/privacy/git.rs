use super::Scan;
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Pins = BTreeMap<String, String>;

pub(super) fn oid(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub(super) struct Repository(PathBuf);

impl Repository {
    pub fn open(root: &Path) -> Result<Self> {
        let mut dir = root.join(".git");
        if !dir.try_exists()? {
            dir = root.to_owned();
        }
        ensure!(dir.symlink_metadata()?.is_dir());
        for path in ["commondir", "info/grafts", "objects/info/alternates"] {
            ensure!(
                matches!(dir.join(path).symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
            );
        }
        let repo = Self(dir);
        ensure!(repo.read(&["rev-parse", "--is-shallow-repository"])? == b"false\n");
        Ok(repo)
    }

    fn git(&self) -> Command {
        let mut cmd = Command::new("git");
        cmd.current_dir(&self.0)
            .env_clear()
            .env("PATH", env::var_os("PATH").unwrap_or_default())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_TERMINAL_PROMPT", "0")
            .args(["--git-dir=.", "-c", "core.commitGraph=false"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped());
        cmd
    }

    fn read(&self, args: &[&str]) -> Result<Vec<u8>> {
        let output = self.git().args(args).output()?;
        ensure!(output.status.success());
        Ok(output.stdout)
    }

    pub fn verify(&self, pins: &Pins) -> Result<()> {
        for (name, id) in pins {
            ensure!(
                self.read(&["show-ref", "--verify", "--hash", name])?
                    == format!("{id}\n").as_bytes()
            );
        }
        Ok(())
    }

    pub fn history(&self, pins: &Pins, scan: &mut Scan) -> Result<()> {
        self.verify(pins)?;
        for (name, id) in pins {
            self.read(&["check-ref-format", name])?;
            self.read(&["cat-file", "-e", &format!("{id}^{{commit}}")])?;
            scan.name("ref", name.as_bytes());
        }
        let mut objects = self
            .git()
            .args(["rev-list", "--objects", "--no-object-names"])
            .args(pins.values())
            .arg("--")
            .spawn()?;
        let result = (|| -> Result<()> {
            let mut batch = self
                .git()
                .args(["cat-file", "--batch"])
                .stdin(objects.stdout.take().unwrap())
                .spawn()?;
            let outcome = self.inspect(pins, scan, BufReader::new(batch.stdout.take().unwrap()));
            if outcome.is_err() {
                let _ = batch.kill();
            }
            let status = batch.wait()?;
            outcome?;
            ensure!(status.success());
            Ok(())
        })();
        if result.is_err() {
            let _ = objects.kill();
        }
        let status = objects.wait()?;
        result?;
        ensure!(status.success());
        Ok(())
    }

    fn inspect(&self, pins: &Pins, scan: &mut Scan, mut objects: impl BufRead) -> Result<()> {
        let mut pending: BTreeSet<_> = pins.values().map(String::as_str).collect();
        let mut header = String::new();
        while objects.read_line(&mut header)? != 0 {
            let fields = header.split_ascii_whitespace().collect::<Vec<_>>();
            let [id, kind, length] = fields.as_slice() else {
                anyhow::bail!("invalid object")
            };
            ensure!(oid(id) && matches!(*kind, "blob" | "commit" | "tree" | "tag"));
            pending.remove(*id);
            scan.contents(kind, &mut objects, length.parse()?)?;
            let mut end = [0];
            objects.read_exact(&mut end)?;
            ensure!(end == [b'\n']);
            // Reused blobs can have different names in each commit.
            if *kind == "commit" {
                paths(scan, &self.read(&["ls-tree", "-rzt", "--full-tree", id])?)?;
            }
            header.clear();
        }
        ensure!(pending.is_empty());
        ensure!(
            ["commit", "tree", "blob", "git_path"]
                .iter()
                .all(|key| scan.checked.contains_key(*key))
        );
        Ok(())
    }
}

fn paths(scan: &mut Scan, tree: &[u8]) -> Result<()> {
    ensure!(tree.is_empty() || tree.last() == Some(&0));
    for record in tree.split_inclusive(|byte| *byte == 0) {
        let split = record
            .iter()
            .position(|byte| *byte == b'\t')
            .context("tree record")?;
        let path = &record[split + 1..record.len() - 1];
        let header = std::str::from_utf8(&record[..split])?;
        let (kind, id) = header.rsplit_once(' ').context("tree entry")?;
        // Gitlinks require a separate repository review.
        ensure!(matches!(
            kind,
            "040000 tree" | "100644 blob" | "100755 blob" | "120000 blob"
        ));
        ensure!(!path.is_empty() && oid(id));
        scan.name("git_path", path);
    }
    Ok(())
}
