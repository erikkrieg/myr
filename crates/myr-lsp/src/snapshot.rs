use myr_language::{Document, Error, Source, catalog::Catalog};
use myr_layout::Configuration;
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
}

impl CatalogFile {
    pub fn open(path: &Path) -> Result<Self, Error> {
        let file = Dependency::new(path);
        let catalog = Arc::new(Catalog::read(path)?);
        Ok(Self {
            file,
            catalog: Some(catalog),
        })
    }

    pub fn refresh(&mut self) -> bool {
        if !self.file.changed() {
            return false;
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
        let mut palette = None;
        let result = catalog
            .resolve_tracking(document, |path| palette = Some(Dependency::new(path)))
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
