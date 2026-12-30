use myr_language::{
    Document, Error, Source,
    catalog::{Catalog, read_preferences},
};
use myr_layout::{Configuration, Preferences};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::SystemTime,
};

#[derive(PartialEq)]
struct Stamp {
    length: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

impl Stamp {
    fn read(path: &Path) -> Option<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        let metadata = path.metadata().ok()?;
        Some(Self {
            length: metadata.len(),
            modified: metadata.modified().ok(),
            #[cfg(unix)]
            identity: (
                metadata.dev(),
                metadata.ino(),
                metadata.ctime(),
                metadata.ctime_nsec(),
            ),
        })
    }
}

struct Dependency {
    path: PathBuf,
    stamp: Option<Stamp>,
}

impl Dependency {
    fn new(path: &Path) -> Self {
        Self {
            path: path.to_owned(),
            stamp: Stamp::read(path),
        }
    }

    fn changed(&self) -> bool {
        Stamp::read(&self.path) != self.stamp
    }
}

pub struct CatalogFile {
    file: Dependency,
    pub catalog: Option<Arc<Catalog>>,
    preferences: Option<Arc<PreferenceFile>>,
}

struct PreferenceFile {
    file: Dependency,
    values: Result<Preferences, Error>,
}

impl PreferenceFile {
    fn open(path: &Path) -> Self {
        Self {
            file: Dependency::new(path),
            values: read_preferences(path),
        }
    }
}

impl CatalogFile {
    pub fn open(path: &Path, preferences: Option<&Path>) -> Result<Self, Error> {
        let file = Dependency::new(path);
        let catalog = Arc::new(Catalog::read(path)?);
        Ok(Self {
            file,
            catalog: Some(catalog),
            preferences: preferences.map(|path| Arc::new(PreferenceFile::open(path))),
        })
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            preferences: self.preferences.clone(),
            ..Default::default()
        }
    }

    pub fn refresh(&mut self) -> bool {
        let mut changed = false;
        if let Some(preferences) = &self.preferences
            && preferences.file.changed()
        {
            self.preferences = Some(Arc::new(PreferenceFile::open(&preferences.file.path)));
            changed = true;
        }
        if !self.file.changed() {
            return changed;
        }
        self.file = Dependency::new(&self.file.path);
        self.catalog = match Catalog::read(&self.file.path) {
            Ok(catalog) if !self.file.changed() => Some(Arc::new(catalog)),
            Ok(_) => None,
            Err(error) => {
                eprintln!("myr-lsp: catalog unavailable: {error}");
                None
            }
        };
        true
    }
}

struct Resolution {
    palette: Option<Dependency>,
    result: Result<Rc<Configuration>, Error>,
}

#[derive(Default)]
pub struct Snapshot {
    preferences: Option<Arc<PreferenceFile>>,
    cached: RefCell<Option<Resolution>>,
    #[cfg(test)]
    pub resolutions: std::cell::Cell<usize>,
}

impl Snapshot {
    pub fn resolve(
        &self,
        catalog: &Catalog,
        document: &Document,
    ) -> Result<Rc<Configuration>, Error> {
        let mut cached = self.cached.borrow_mut();
        if let Some(entry) = &*cached
            && !entry.palette.as_ref().is_some_and(Dependency::changed)
        {
            return entry.result.clone();
        }
        #[cfg(test)]
        self.resolutions.set(self.resolutions.get() + 1);
        let empty = Preferences::default();
        let preferences = match &self.preferences {
            Some(source) => source.values.as_ref().map_err(Clone::clone)?,
            None => &empty,
        };
        let mut palette = None;
        let result = catalog
            .resolve_tracking_with_preferences(document, preferences, |path| {
                palette = Some(Dependency::new(path))
            })
            .map(Rc::new);
        if palette.as_ref().is_some_and(Dependency::changed) {
            *cached = None;
            return Err(Error::new(
                &Source::rust(&document.source),
                "Palette changed while resolving settings",
            ));
        }
        *cached = Some(Resolution {
            palette,
            result: result.clone(),
        });
        result
    }
}
