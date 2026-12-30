use super::*;
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Seek},
};

#[derive(Debug)]
pub(super) struct Recovery {
    root: PathBuf,
    lock: File,
    owner: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PreferenceSource {
    path: PathBuf,
    destination: PathBuf,
}

impl ConfigFiles {
    pub(super) fn preference_source(&self) -> Result<Option<PreferenceSource>, Error> {
        let Some(path) = &self.preferences else {
            return Ok(None);
        };
        Ok(Some(PreferenceSource {
            path: path.clone(),
            destination: buffer::destination(path)?,
        }))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    version: u32,
    owner: String,
    directory: PathBuf,
    destination: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    preferences: Option<PreferenceSource>,
    scope: EditScope,
    original: Option<String>,
    synced: String,
    repair: bool,
    pending: Option<Pending>,
}

impl Metadata {
    fn matches(&self, buffer: &EditBuffer) -> bool {
        self.destination == buffer.destination
            && self.scope == buffer.scope
            && self.preferences == buffer.preferences
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    original: Option<String>,
    synced: String,
}
const NAMESPACE: &str = "myr-config-draft-";
const OWNER_LENGTH: usize = 24;
const MAX_METADATA: u64 = 12 * 1024 * 1024;
const RESCUE: &str =
    "Unverified recovery files. Copy ui.myr to safety and use a new, empty recovery directory.";

fn regular(path: &Path) -> io::Result<bool> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() {
        return Err(io::Error::other("Expected a regular recovery file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() != 1 {
            return Err(io::Error::other("Recovery files cannot have other links"));
        }
    }
    Ok(true)
}

fn separate(root: &Path, destination: &Path) -> Result<(), Error> {
    if destination.starts_with(root) || root.starts_with(destination) || destination.is_symlink() {
        return Err(Error::new(
            &Source::rust(root.display().to_string()),
            "Configuration destination and recovery directory must be separate",
        ));
    }
    Ok(())
}

fn open_lock(root: &Path, initialize: bool) -> io::Result<File> {
    let path = root.join("session.lock");
    if regular(&path)? {
        return OpenOptions::new().read(true).write(true).open(path);
    }
    if !initialize || fs::read_dir(root)?.next().is_some() {
        return Err(io::Error::other(RESCUE));
    }

    // Claim only an empty directory. The random marker also binds state.json to this lock.
    let mut marker = tempfile::Builder::new()
        .prefix(NAMESPACE)
        .rand_bytes(OWNER_LENGTH)
        .tempfile_in(root)?;
    let owner = marker.path().file_name().unwrap().to_owned();
    marker.write_all(owner.as_encoded_bytes())?;
    marker.as_file().sync_all()?;
    marker.persist_noclobber(path).map_err(|e| e.error)
}

fn read_owner(mut lock: &File) -> io::Result<String> {
    lock.rewind()?;
    let mut owner = String::new();
    lock.take(128).read_to_string(&mut owner)?;
    if !owner.starts_with(NAMESPACE) || owner.len() != NAMESPACE.len() + OWNER_LENGTH {
        return Err(io::Error::other(RESCUE));
    }
    Ok(owner)
}

impl Drop for Recovery {
    fn drop(&mut self) {
        // A concurrent fork can retain another descriptor until exec, even with close-on-exec.
        let _ = self.lock.unlock();
    }
}

impl Recovery {
    pub(super) fn path(&self) -> PathBuf {
        self.root.join("ui.myr")
    }

    fn open(root: &Path, initialize: bool) -> Result<Self, Error> {
        let source = Source::rust(root.display().to_string());
        let error = |e: io::Error| Error::new(&source, e.to_string());
        if initialize && !root.try_exists().map_err(error)? {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(root).map_err(error)?;
        }
        let directory = fs::symlink_metadata(root).map_err(error)?;
        if !directory.is_dir() {
            return Err(Error::new(
                &source,
                "Recovery requires a private directory. Links are unsupported.",
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if directory.permissions().mode() & 0o077 != 0 {
                return Err(Error::new(
                    &source,
                    "Recovery directory must be private (mode 0700)",
                ));
            }
        }
        let root = fs::canonicalize(root).map_err(error)?;
        let lock = open_lock(&root, initialize).map_err(error)?;
        lock.try_lock().map_err(|e| {
            Error::new(
                &source,
                format!("Configuration draft is in use by another app: {e}"),
            )
        })?;
        let owner = read_owner(&lock).map_err(error)?;
        Ok(Self { root, lock, owner })
    }

    fn verify_lock(&self) -> io::Result<()> {
        let path = self.root.join("session.lock");
        if !regular(&path)?
            || fs::canonicalize(&self.root)? != self.root
            || read_owner(&self.lock)? != self.owner
        {
            return Err(io::Error::other(RESCUE));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let held = self.lock.metadata()?;
            let current = fs::symlink_metadata(path)?;
            if (held.dev(), held.ino()) != (current.dev(), current.ino()) {
                return Err(io::Error::other(RESCUE));
            }
        }
        Ok(())
    }

    pub(super) fn verify_draft(&self) -> Result<(), Error> {
        let source = Source::rust(self.path().display().to_string());
        self.verify_lock()
            .map_err(|e| Error::new(&source, e.to_string()))?;
        if !regular(&self.path()).map_err(|e| Error::new(&source, e.to_string()))? {
            return Err(Error::new(&source, RESCUE));
        }
        Ok(())
    }

    fn read(&self) -> Result<Option<Metadata>, Error> {
        // A shared link may have been redirected into an already-open recovery directory.
        if let Some(shared) = ConfigFiles::shared_path() {
            separate(&self.root, &buffer::destination(&shared)?)?;
        }
        let path = self.root.join("state.json");
        let source = Source::rust(path.display().to_string());
        let error = |e: io::Error| Error::new(&source, e.to_string());
        self.verify_lock().map_err(error)?;
        match (
            regular(&path).map_err(error)?,
            regular(&self.path()).map_err(error)?,
        ) {
            (false, false) => return Ok(None),
            (true, true) => (),
            _ => return Err(Error::new(&source, RESCUE)),
        }
        let file = File::open(&path).map_err(error)?;
        let mut bytes = vec![];
        file.take(MAX_METADATA + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| Error::new(&source, e.to_string()))?;
        if bytes.len() as u64 > MAX_METADATA {
            return Err(Error::new(&source, "Recovery metadata exceeds 12 MiB"));
        }
        let metadata: Metadata = serde_json::from_slice(&bytes)
            .map_err(|e| Error::new(&source, format!("{RESCUE} Invalid metadata: {e}")))?;
        if metadata.version != 2
            || metadata.owner != self.owner
            || metadata.directory != self.root
            || !metadata.destination.is_absolute()
            || buffer::destination(&metadata.destination)? != metadata.destination
        {
            return Err(Error::new(&source, RESCUE));
        }
        separate(&self.root, &metadata.destination)?;
        Ok(Some(metadata))
    }
    fn write(
        &self,
        buffer: &EditBuffer,
        pending: Option<Pending>,
        initial: Option<tempfile::NamedTempFile>,
    ) -> Result<(), Error> {
        let source = Source::rust(self.root.display().to_string());
        let error = |e: io::Error| Error::new(&source, e.to_string());
        let mut temporary = tempfile::NamedTempFile::new_in(&self.root).map_err(error)?;
        serde_json::to_writer(&mut temporary, &buffer.metadata(self, pending))
            .map_err(|e| Error::new(&source, e.to_string()))?;
        if temporary.as_file().metadata().map_err(error)?.len() > MAX_METADATA {
            return Err(Error::new(&source, "Recovery metadata exceeds 12 MiB"));
        }
        temporary.as_file().sync_all().map_err(error)?;
        let path = self.root.join("state.json");
        if let Some(draft) = initial {
            self.verify_lock().map_err(error)?;
            draft
                .persist_noclobber(self.path())
                .map_err(|e| error(e.error))?;
            temporary
                .persist_noclobber(path)
                .map_err(|e| error(e.error))?;
        } else {
            let previous = self.read()?.ok_or_else(|| Error::new(&source, RESCUE))?;
            if !previous.matches(buffer) {
                return Err(Error::new(&source, RESCUE));
            }
            temporary.persist(path).map_err(|e| error(e.error))?;
        }
        Ok(())
    }

    fn clear(&self, buffer: Option<&EditBuffer>) -> Result<(), Error> {
        let Some(state) = self.read()? else {
            return Ok(());
        };
        let source = Source::rust(self.root.display().to_string());
        if let Some(buffer) = buffer
            && !state.matches(buffer)
        {
            return Err(Error::new(&source, RESCUE));
        }
        // Keep the lock inode. Never traverse unrelated files or editor directories.
        fs::remove_file(self.path())
            .and_then(|_| fs::remove_file(self.root.join("state.json")))
            .map_err(|e| Error::new(&source, e.to_string()))
    }
}
impl EditBuffer {
    pub(super) fn verify_preferences(&self) -> Result<(), Error> {
        if self.preferences != self.files.preference_source()? {
            return Err(Error::new(
                &Source::rust(self.path().display().to_string()),
                "Preferences destination changed. Restore it to resume this draft.",
            ));
        }
        Ok(())
    }

    pub(super) fn verify_session(&self) -> Result<(), Error> {
        self.verify_preferences()?;
        if let Some(recovery) = &self.recovery
            && !recovery.read()?.is_some_and(|state| state.matches(self))
        {
            let source = Source::rust(self.path().display().to_string());
            return Err(Error::new(&source, RESCUE));
        }
        Ok(())
    }

    fn metadata(&self, recovery: &Recovery, pending: Option<Pending>) -> Metadata {
        Metadata {
            version: 2,
            owner: recovery.owner.clone(),
            directory: recovery.root.clone(),
            destination: self.destination.clone(),
            preferences: self.preferences.clone(),
            scope: self.scope.clone(),
            original: self.original.clone(),
            synced: self.synced.clone(),
            repair: self.repair,
            pending,
        }
    }

    pub(super) fn checkpoint(
        &self,
        pending: Option<(Option<String>, String)>,
    ) -> Result<(), Error> {
        if let Some(recovery) = &self.recovery {
            let pending = pending.map(|(original, synced)| Pending { original, synced });
            recovery.write(self, pending, None)?;
        }
        Ok(())
    }
    pub(super) fn clear_recovery(&self) -> Result<(), Error> {
        if let Some(recovery) = &self.recovery {
            recovery.clear(Some(self))?;
        }
        Ok(())
    }
}
impl ApplicationDefinition {
    /// Reopen a retained draft or prepare one in a host-selected private directory.
    /// Reopening requires the same scope, app destination, preferences path and target.
    /// Only one app may edit that directory at a time. Dropping the buffer retains it.
    pub fn prepare_recoverable_buffer(
        &self,
        files: impl Into<ConfigFiles>,
        scope: EditScope,
        context: Option<&str>,
        root: impl AsRef<Path>,
    ) -> Result<EditBuffer, Error> {
        let files = files.into().absolute()?;
        let destination = files.edit_destination()?;
        let directory = buffer::destination(root.as_ref())?;
        separate(&directory, &destination)?;
        for shared in files.protected_preferences() {
            separate(&directory, &buffer::destination(&shared)?)?;
        }
        let recovery = Recovery::open(root.as_ref(), true)?;
        separate(&recovery.root, &destination)?;
        let source = Source::rust(root.as_ref().display().to_string());
        if let Some(mut state) = recovery.read()? {
            if state.preferences != files.preference_source()? {
                return Err(Error::new(
                    &source,
                    "Retained draft uses different preferences. Restore the original selection or use :discardConfig.",
                ));
            }
            if state.destination != destination || state.scope != scope {
                return Err(Error::new(
                    &source,
                    format!(
                        "Retained draft for {:?} in {}; reopen that scope or use :discardConfig",
                        state.scope,
                        state.destination.display()
                    ),
                ));
            }
            let text = parser::read_text(&recovery.path())?;
            let interrupted = state.pending.is_some();
            if let Some(pending) = state.pending.take() {
                let current = match fs::metadata(&destination) {
                    Ok(_) => Some(parser::read_text(&destination)?),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                    Err(e) => return Err(Error::new(&source, e.to_string())),
                };
                if current == pending.original {
                    state.original = pending.original;
                    state.synced = pending.synced;
                    state.repair = false;
                }
            }
            let buffer = EditBuffer {
                temporary: buffer::temporary().map_err(|e| Error::new(&source, e.to_string()))?,
                recovery: Some(recovery),
                files,
                destination,
                preferences: state.preferences,
                scope,
                original: state.original,
                synced: state.synced,
                repair: state.repair,
                seen: text,
                next_poll: std::time::Instant::now(),
                pending: None,
            };
            if interrupted {
                buffer.checkpoint(None)?;
            }
            return Ok(buffer);
        }
        let mut buffer = self.new_edit_buffer(files, destination, scope, context)?;
        separate(&recovery.root, &buffer.destination)?;
        let mut file = tempfile::NamedTempFile::new_in(&recovery.root)
            .map_err(|e| Error::new(&source, e.to_string()))?;
        file.write_all(buffer.synced.as_bytes())
            .and_then(|_| file.as_file().sync_all())
            .map_err(|e| Error::new(&source, e.to_string()))?;
        recovery.write(&buffer, None, Some(file))?;
        buffer.recovery = Some(recovery);
        Ok(buffer)
    }
}
pub(super) fn discard(root: &Path) -> Result<(), Error> {
    let source = Source::rust(root.display().to_string());
    if root
        .try_exists()
        .map_err(|e| Error::new(&source, e.to_string()))?
    {
        Recovery::open(root, false)?.clear(None)?;
    }
    Ok(())
}

pub(super) fn retained_path(root: &Path) -> Option<PathBuf> {
    let draft = root.join("ui.myr");
    let lock = root.join("session.lock");
    if !fs::symlink_metadata(root).ok()?.is_dir()
        || !regular(&draft).ok()?
        || !regular(&lock).ok()?
    {
        return None;
    }
    read_owner(&File::open(lock).ok()?).ok()?;
    Some(draft)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unowned_directory_and_overlapping_destinations_are_never_claimed_or_cleared() {
        let app = super::super::tests::application();
        let dir = buffer::temporary().unwrap();
        let root = dir.path();
        let config = root.join("ui.myr");
        let mut editor = ConfigEditor::with_recovery(root);
        assert!(
            app.prepare_recoverable_buffer(&config, EditScope::File, None, root)
                .is_err()
        );
        assert!(fs::read_dir(root).unwrap().next().is_none());
        let nested = config.join("recovery");
        assert!(
            app.prepare_recoverable_buffer(&config, EditScope::File, None, nested)
                .is_err()
        );
        assert!(!config.exists());

        fs::create_dir(root.join("neovim")).unwrap();
        let files = [
            ("ui.myr", "app {startScreen:'Overview'}"),
            ("state.json", "{}"),
            ("neovim/marker.txt", "unrelated"),
            ("keep.txt", "other data"),
        ];
        for (name, contents) in files {
            fs::write(root.join(name), contents).unwrap();
        }
        assert!(editor.recovery_path().is_none());
        assert!(editor.discard().is_err());
        assert!(!root.join("session.lock").exists());
        fs::write(root.join("session.lock"), "unrelated lock").unwrap();
        assert!(editor.discard().is_err());
        assert_eq!(
            fs::read_to_string(root.join("session.lock")).unwrap(),
            "unrelated lock"
        );
        for (name, contents) in files {
            assert_eq!(fs::read_to_string(root.join(name)).unwrap(), contents);
        }
    }

    #[test]
    fn legacy_lock_survives_reopen_and_discard_with_or_without_a_draft() {
        let app = super::super::tests::application();
        let dir = buffer::temporary().unwrap();
        let destination = dir.path().join("user.myr");
        let recovery = buffer::temporary().unwrap();
        let root = recovery.path();
        let lock = root.join("session.lock");
        let draft = root.join("ui.myr");
        let state = root.join("state.json");
        fs::write(&lock, []).unwrap();
        let open =
            || app.prepare_recoverable_buffer(&destination, EditScope::Application, None, root);
        let mut editor = ConfigEditor::with_recovery(root);
        assert!(open().is_err());
        assert!(editor.discard().is_err());
        assert!(!draft.exists() && !state.exists());
        assert!(fs::read(&lock).unwrap().is_empty());

        let text = "app {startScreen:'Overview'}";
        let metadata = serde_json::json!({
            "version": 1, "destination": destination, "scope": EditScope::Application,
            "original": null, "synced": text, "repair": false, "pending": null,
        });
        let bytes = serde_json::to_vec(&metadata).unwrap();
        fs::write(&state, &bytes).unwrap();
        fs::write(&draft, text).unwrap();
        assert_eq!(editor.recovery_path(), None);
        assert!(open().unwrap_err().message.contains("Copy ui.myr"));
        assert!(editor.discard().is_err());
        assert!(fs::read(&lock).unwrap().is_empty());
        assert_eq!(fs::read(&state).unwrap(), bytes);
        assert_eq!(fs::read_to_string(&draft).unwrap(), text);
        assert!(!destination.exists());
    }

    #[test]
    fn malformed_foreign_and_orphaned_drafts_survive_reopen_and_discard() {
        let app = super::super::tests::application();
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("user.myr");
        let root = dir.path().join("recovery");
        let open =
            || app.prepare_recoverable_buffer(&destination, EditScope::Application, None, &root);
        let buffer = open().unwrap();
        let path = buffer.path();
        let draft = "app {startScreen:'Overview'}";
        fs::write(&path, draft).unwrap();
        let state = root.join("state.json");
        let original = fs::read(&state).unwrap();
        fs::write(&state, "{").unwrap();
        assert!(buffer.clear_recovery().is_err());
        drop(buffer);

        let mut editor = ConfigEditor::with_recovery(&root);
        let mut foreign: Metadata = serde_json::from_slice(&original).unwrap();
        foreign.owner.push('x');
        let mut overlap: Metadata = serde_json::from_slice(&original).unwrap();
        overlap.destination = path.clone();
        let mut future: Metadata = serde_json::from_slice(&original).unwrap();
        future.version = 3;
        for bytes in [
            serde_json::to_vec(&future).unwrap(),
            b"{".to_vec(),
            serde_json::to_vec(&foreign).unwrap(),
            serde_json::to_vec(&overlap).unwrap(),
        ] {
            fs::write(&state, &bytes).unwrap();
            assert!(open().is_err());
            assert!(editor.discard().is_err());
            assert_eq!(fs::read(&state).unwrap(), bytes);
            assert_eq!(fs::read_to_string(&path).unwrap(), draft);
        }
        fs::remove_file(&state).unwrap();
        assert!(open().unwrap_err().message.contains("Copy ui.myr"));
        assert!(editor.discard().is_err());
        assert!(!state.exists());
        let rescued = dir.path().join("rescued.myr");
        fs::copy(&path, &rescued).unwrap();
        app.validate_file(&rescued).unwrap();
        assert_eq!(fs::read_to_string(rescued).unwrap(), draft);
        assert_eq!(fs::read_to_string(&path).unwrap(), draft);
        assert!(!destination.exists());
    }

    #[test]
    fn recovery_unlocks_on_drop_even_with_a_duplicate_descriptor() {
        let app = super::super::tests::application();
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("user.myr");
        let root = dir.path().join("recovery");
        let open =
            || app.prepare_recoverable_buffer(&destination, EditScope::Application, None, &root);
        let buffer = open().unwrap();
        let duplicate = buffer.recovery.as_ref().unwrap().lock.try_clone().unwrap();
        let path = buffer.path();
        let draft = "app {startScreen:'Overview'}";
        fs::write(&path, draft).unwrap();
        let mut contender = ConfigEditor::with_recovery(&root);
        assert!(open().unwrap_err().message.contains("in use"));
        assert!(contender.discard().unwrap_err().message.contains("in use"));
        drop(buffer);
        let reopened = open().unwrap();
        assert_eq!(fs::read_to_string(reopened.path()).unwrap(), draft);
        assert!(contender.discard().is_err());
        drop(duplicate);
        assert!(open().is_err());
        drop(reopened);
        fs::write(root.join("keep.txt"), "preserved").unwrap();
        fs::create_dir(root.join("neovim")).unwrap();
        fs::write(root.join("neovim/marker.txt"), "preserved").unwrap();
        contender.discard().unwrap();
        assert!(!path.exists());
        assert!(!root.join("state.json").exists());
        assert!(!destination.exists());
        for name in ["keep.txt", "neovim/marker.txt"] {
            assert_eq!(fs::read_to_string(root.join(name)).unwrap(), "preserved");
        }
        let fresh = open().unwrap();
        assert!(!fresh.has_unsynced_changes());
        assert_ne!(fs::read_to_string(fresh.path()).unwrap(), draft);
    }

    #[test]
    fn failed_publication_rolls_back_the_journal_and_keeps_the_competing_save() {
        let app = super::super::tests::application();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.myr");
        let root = dir.path().join("recovery");
        let original = "// keep\npane table {title:'Original'}\n";
        let external = "// keep\npane table {title:'External'}\n";
        let edit = "pane table {title:'Draft'}";
        fs::write(&path, original).unwrap();
        let open =
            || app.prepare_recoverable_buffer(&path, EditScope::Pane("table".into()), None, &root);
        let mut buffer = open().unwrap();
        let metadata = root.join("state.json");
        let baseline = fs::read(&metadata).unwrap();
        fs::write(buffer.path(), edit).unwrap();
        fs::write(&path, external).unwrap();
        assert!(buffer.sync(&app).is_err());
        drop(buffer);
        assert_eq!(fs::read(&metadata).unwrap(), baseline);
        let mut reopened = open().unwrap();
        assert_eq!(fs::read_to_string(reopened.path()).unwrap(), edit);
        assert!(reopened.sync(&app).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), external);
        fs::write(&path, original).unwrap();
        assert!(reopened.sync(&app).unwrap());
        drop(reopened);
        let mut saved = open().unwrap();
        assert!(!saved.sync(&app).unwrap());
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "// keep\npane table {title:\"Draft\"}\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn recovery_rejects_replaced_links_before_sync_annotation_or_cleanup() {
        use std::os::unix::fs::symlink;

        let app = super::super::tests::application();
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("user.myr");
        let root = dir.path().join("recovery");
        let dangling = dir.path().join("alias.myr");
        symlink(root.join("ui.myr"), &dangling).unwrap();
        assert!(
            app.prepare_recoverable_buffer(&dangling, EditScope::Application, None, &root)
                .is_err()
        );
        assert!(!root.exists());
        let original = "app {startScreen:'Overview'}";
        fs::write(&destination, original).unwrap();
        let mut buffer = app
            .prepare_recoverable_buffer(&destination, EditScope::Application, None, &root)
            .unwrap();
        let draft = buffer.path();
        fs::remove_file(&draft).unwrap();
        symlink(&destination, &draft).unwrap();
        let error = buffer.sync(&app).unwrap_err();
        assert!(buffer.annotate_error(&error).is_err());
        assert!(buffer.clear_recovery().is_err());
        assert!(draft.is_symlink());
        fs::remove_file(&draft).unwrap();
        fs::hard_link(&destination, &draft).unwrap();
        drop(buffer);
        assert!(ConfigEditor::with_recovery(&root).discard().is_err());
        assert_eq!(fs::read_to_string(&draft).unwrap(), original);
        assert_eq!(fs::read_to_string(destination).unwrap(), original);
        assert!(root.join("state.json").exists());
    }

    #[test]
    fn drafts_survive_restart_in_all_scopes_and_conflicts_do_not_overwrite() {
        let app = super::super::tests::application();
        for scope in [
            EditScope::File,
            EditScope::Pane("table".into()),
            EditScope::Screen("Overview".into()),
            EditScope::ScreenPane {
                screen: "Overview".into(),
                pane: "table".into(),
            },
        ] {
            let dir = tempfile::tempdir().unwrap();
            let destination = dir.path().join("user.myr");
            let root = dir.path().join("recovery");
            let buffer = app
                .prepare_recoverable_buffer(&destination, scope.clone(), None, &root)
                .unwrap();
            let path = buffer.path();
            let original = fs::read_to_string(&path).unwrap();
            fs::write(&path, "pane broken {").unwrap();
            assert!(
                app.prepare_recoverable_buffer(&destination, scope.clone(), None, &root)
                    .is_err()
            );
            drop(buffer);
            let mut reopened = app
                .prepare_recoverable_buffer(&destination, scope.clone(), None, &root)
                .unwrap();
            assert_eq!(reopened.path(), path);
            assert!(reopened.sync(&app).is_err());
            assert!(!destination.exists());
            fs::write(&path, original.replace("App default", "Recovered")).unwrap();
            fs::write(
                &destination,
                "// external edit\npane table {title:'External'}",
            )
            .unwrap();
            assert!(reopened.sync(&app).is_err());
            assert!(
                fs::read_to_string(&destination)
                    .unwrap()
                    .contains("External")
            );
            drop(reopened);
            fs::remove_file(&destination).unwrap();
            let mut reopened = app
                .prepare_recoverable_buffer(&destination, scope, None, &root)
                .unwrap();
            assert!(reopened.sync(&app).unwrap());
            assert!(
                fs::read_to_string(&destination)
                    .unwrap()
                    .contains("Recovered")
            );
            reopened.clear_recovery().unwrap();
            assert!(!path.exists());
        }
    }
    #[test]
    fn interrupted_commit_recovers_new_baseline_without_reverting_saved_values() {
        let app = super::super::tests::application();
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("user.myr");
        let root = dir.path().join("recovery");
        let scope = EditScope::Pane("table".into());
        let buffer = app
            .prepare_recoverable_buffer(&destination, scope.clone(), None, &root)
            .unwrap();
        let saved = "pane table {title:'Saved'}";
        buffer
            .checkpoint(Some((Some(saved.into()), saved.into())))
            .unwrap();
        fs::write(&destination, saved).unwrap();
        fs::write(buffer.path(), "pane table {title:'Saved',border:false}").unwrap();
        drop(buffer);
        let mut reopened = app
            .prepare_recoverable_buffer(&destination, scope, None, &root)
            .unwrap();
        assert!(reopened.sync(&app).unwrap());
        let result = fs::read_to_string(&destination).unwrap();
        assert!(result.contains("Saved") && result.contains("false"));
        drop(reopened);
        let mut editor = ConfigEditor::with_recovery(&root);
        assert!(editor.recovery_path().is_some());
        editor.discard().unwrap();
        assert!(editor.recovery_path().is_none());
        assert_eq!(fs::read_to_string(destination).unwrap(), result);
    }
}
