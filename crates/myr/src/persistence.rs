//! Stage a local file and check for external edits before replacing the destination.

use std::{
    fs::{self, File, Metadata},
    io,
    path::{Path, PathBuf},
};

/// A completed write waiting for the application to publish or discard it.
///
/// Capture the original revision when you open a file. Stage the new contents,
/// check any application-specific preconditions and call [`Self::commit`].
/// Dropping the staged file leaves the destination unchanged.
///
/// ```
/// use myr::persistence::StagedFile;
/// use std::{fs, io::{self, Write}, path::Path};
///
/// fn save(path: &Path, original: Option<&String>, draft: &str) -> io::Result<()> {
///     let staged = StagedFile::write(path, |file| file.write_all(draft.as_bytes()))?;
///     staged.commit(original, |path| fs::read_to_string(path).map(Some))?;
///     Ok(())
/// }
/// ```
#[must_use = "commit the staged file to publish the change"]
#[derive(Debug)]
pub struct StagedFile {
    destination: PathBuf,
    file: tempfile::NamedTempFile,
    metadata: Metadata,
}

impl StagedFile {
    /// Write and sync a temporary file in the destination directory.
    /// The writer can set permissions. Run slow I/O off the UI thread.
    pub fn write(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<Self> {
        let destination = std::path::absolute(path)?;
        let parent = destination.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "Expected a file destination")
        })?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        write(file.as_file_mut())?;
        file.as_file().sync_all()?;
        let metadata = file.as_file().metadata()?;
        Ok(Self {
            destination,
            file,
            metadata,
        })
    }

    /// Metadata captured after syncing and before replacing the destination.
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    /// Publish only if the current revision matches the one you opened.
    /// Pass `None` for a new file. Creation never overwrites an existing path
    /// and skips the revision callback. Replacement requires a regular file.
    ///
    /// A mismatch returns [`io::ErrorKind::AlreadyExists`]. Keep the draft
    /// and decide how to reconcile it. The check and rename are separate.
    /// To serialize writers, have every writer hold the same exclusive lock
    /// across this call. Writers that ignore the lock can still race it.
    pub fn commit<R: PartialEq>(
        self,
        expected: Option<&R>,
        revision: impl FnOnce(&Path) -> io::Result<Option<R>>,
    ) -> io::Result<Metadata> {
        let path = &self.destination;
        if let Some(expected) = expected {
            let current = match fs::symlink_metadata(path) {
                Ok(meta) if meta.is_file() => revision(path)?,
                Ok(_) => None,
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            };
            if current.as_ref() != Some(expected) {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "File changed on disk. Review the latest version before saving.",
                ));
            }
            self.file.persist(path)
        } else {
            self.file.persist_noclobber(path)
        }
        .map_err(|error| error.error)?;
        Ok(self.metadata)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
        fs::read(path).map(Some)
    }

    #[test]
    fn a_failed_or_abandoned_write_never_publishes_partial_data() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("document");
        let initial = StagedFile::write(&path, |f| f.write_all(b"one"))?.commit(None, read)?;
        assert_eq!(initial.len(), 3);
        let error = StagedFile::write(&path, |f| {
            f.write_all(b"draft")?;
            Err(io::Error::other("write failed"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "write failed");
        let draft = StagedFile::write(&path, |f| f.write_all(b"draft"))?;
        assert_eq!(draft.metadata().len(), 5);
        drop(draft);
        assert_eq!(fs::read(&path)?, b"one");
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn creation_and_replacement_keep_intervening_writes() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("document");
        for expected in [None, Some(b"one".to_vec())] {
            if let Some(old) = &expected {
                fs::write(&path, old)?;
            }
            let staged = StagedFile::write(&path, |f| f.write_all(b"mine"))?;
            fs::write(&path, b"two")?;
            let error = staged.commit(expected.as_ref(), read).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
            assert_eq!(fs::read(&path)?, b"two");
        }
        let original = read(&path)?;
        StagedFile::write(&path, |f| f.write_all(b"done"))?.commit(original.as_ref(), read)?;
        assert_eq!(fs::read(&path)?, b"done");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_the_same_bytes_cannot_be_replaced() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("document");
        fs::write(&path, b"original")?;
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&path, &link)?;
        let staged = StagedFile::write(&link, |f| f.write_all(b"oops"))?;
        let error = staged.commit(read(&path)?.as_ref(), read).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_link(link)?, path);
        assert_eq!(fs::read(path)?, b"original");
        Ok(())
    }
}
