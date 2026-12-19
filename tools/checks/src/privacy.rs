use anyhow::{Context, Result, bail, ensure};
use memchr::memmem;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};

mod git;
#[cfg(test)]
mod tests;

const CHUNK: usize = 64 * 1024;
type Counts = BTreeMap<String, usize>;

struct Scan {
    patterns: Vec<Vec<u8>>,
    overlap: usize,
    checked: Counts,
    hits: Counts,
}

impl Scan {
    fn read(path: &Path) -> Result<Self> {
        let file = regular(path)?;
        let mut data = String::new();
        file.take(CHUNK as u64 + 1).read_to_string(&mut data)?;
        let text = data.trim_start_matches('\u{feff}');
        ensure!(!text.is_empty() && data.len() <= CHUNK && !text.contains('\0'));
        let mut terms = BTreeSet::new();
        for line in text.lines() {
            ensure!(!line.trim().is_empty());
            terms.insert(line.as_bytes().to_ascii_lowercase());
            for bytes in [u16::to_le_bytes, u16::to_be_bytes] {
                let encoded: Vec<u8> = line.encode_utf16().flat_map(bytes).collect();
                terms.insert(encoded.to_ascii_lowercase());
            }
        }
        Ok(Self {
            overlap: terms.iter().map(Vec::len).max().context("empty rules")? - 1,
            patterns: terms.into_iter().collect(),
            checked: Counts::new(),
            hits: Counts::new(),
        })
    }

    fn record(&mut self, kind: &str, matched: bool) {
        *self.checked.entry(kind.into()).or_default() += 1;
        if matched {
            *self.hits.entry(kind.into()).or_default() += 1;
        }
    }

    fn matches(&self, data: &[u8]) -> bool {
        self.patterns
            .iter()
            .any(|term| memmem::find(data, term).is_some())
    }

    fn name(&mut self, kind: &str, data: &[u8]) {
        self.record(kind, self.matches(&data.to_ascii_lowercase()));
    }

    fn contents(&mut self, kind: &str, reader: &mut impl Read, mut size: u64) -> Result<()> {
        let mut buffer = vec![0; CHUNK + self.overlap];
        let mut kept = 0;
        let mut matched = false;
        while size > 0 {
            let take = size.min(CHUNK as u64) as usize;
            let end = kept + take;
            reader.read_exact(&mut buffer[kept..end])?;
            size -= take as u64;
            if !matched {
                buffer[kept..end].make_ascii_lowercase();
                matched = self.matches(&buffer[..end]);
                kept = end.min(self.overlap);
                buffer.copy_within(end - kept..end, 0);
            }
        }
        self.record(kind, matched);
        Ok(())
    }

    fn artifact(&mut self, root: &Path) -> Result<()> {
        let mut pending = vec![root.to_owned()];
        let mut files = 0;
        while let Some(dir) = pending.pop() {
            for child in fs::read_dir(dir)? {
                let child = child?;
                let path = child.path();
                ensure!(!child.file_name().as_bytes().eq_ignore_ascii_case(b".git"));
                self.name(
                    "artifact_path",
                    path.strip_prefix(root)?.as_os_str().as_bytes(),
                );
                if child.file_type()?.is_dir() {
                    pending.push(path);
                } else {
                    let mut file = regular(&path)?;
                    let size = file.metadata()?.len();
                    self.contents("artifact_file", &mut file, size)?;
                    ensure!(file.read(&mut [0])? == 0);
                    files += 1;
                }
            }
        }
        ensure!(files > 0);
        Ok(())
    }
}

fn regular(path: &Path) -> Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let meta = path.symlink_metadata()?;
    ensure!(meta.is_file() && meta.nlink() == 1);
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(path)?;
    let actual = file.metadata()?;
    ensure!(
        actual.is_file()
            && actual.nlink() == 1
            && actual.ino() == meta.ino()
            && actual.dev() == meta.dev()
    );
    Ok(file)
}

fn scan(mut args: impl Iterator<Item = String>, stage: &mut &'static str) -> Result<Scan> {
    let mut repo = None;
    let mut rules = None;
    let mut pins = BTreeMap::new();
    let mut artifacts = Vec::new();
    while let Some(flag) = args.next() {
        let arg = args.next().context("missing argument")?;
        match flag.as_str() {
            "--repo" if repo.is_none() => repo = Some(PathBuf::from(arg)),
            "--rules" if rules.is_none() => rules = Some(PathBuf::from(arg)),
            "--artifact" => artifacts.push(PathBuf::from(arg)),
            "--ref" => {
                let (name, oid) = arg.rsplit_once('=').context("invalid pin")?;
                ensure!(name.starts_with("refs/heads/") || name.starts_with("refs/tags/"));
                ensure!(git::oid(oid) && pins.insert(name.to_owned(), oid.to_owned()).is_none());
            }
            _ => bail!("invalid arguments"),
        }
    }
    ensure!(!pins.is_empty() && !artifacts.is_empty());
    let rules = rules.context("rules")?;
    let location = rules.canonicalize()?;
    let mut roots: Vec<PathBuf> = Vec::new();
    for path in std::iter::once(repo.context("repository")?).chain(artifacts) {
        ensure!(path.symlink_metadata()?.is_dir());
        let root = path.canonicalize()?;
        ensure!(!location.starts_with(&root));
        ensure!(
            roots
                .iter()
                .all(|other| !root.starts_with(other) && !other.starts_with(&root))
        );
        roots.push(root);
    }
    let mut scan = Scan::read(&rules)?;
    *stage = "history";
    let repo = git::Repository::open(&roots[0])?;
    repo.history(&pins, &mut scan)?;
    *stage = "artifacts";
    for root in &roots[1..] {
        scan.artifact(root)?;
    }
    *stage = "final ref check";
    repo.verify(&pins)?;
    Ok(scan)
}

pub fn run(args: impl Iterator<Item = String>) -> i32 {
    // Even errors and Git diagnostics may contain a private path or rule.
    let mut stage = "inputs";
    match scan(args, &mut stage) {
        Ok(scan) => {
            println!(
                "{}",
                serde_json::json!({"checked":scan.checked,"hits":scan.hits})
            );
            eprintln!(
                "Literal scan only. Review images, encoded content and credentials separately."
            );
            i32::from(!scan.hits.is_empty())
        }
        Err(_) => {
            eprintln!("Privacy check incomplete ({stage}).");
            2
        }
    }
}
