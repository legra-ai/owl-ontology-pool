//! One mapping of a catalog.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// The file a catalog maps an IRI to, and the catalog that says so.
#[derive(Debug, Clone)]
pub(crate) struct CatalogEntry {
    catalog: Arc<Path>,
    file: PathBuf,
}

impl CatalogEntry {
    pub(super) fn new(catalog: &Arc<Path>, file: PathBuf) -> Self {
        Self {
            catalog: Arc::clone(catalog),
            file,
        }
    }

    /// The catalog file holding the entry.
    pub(crate) fn catalog(&self) -> &Path {
        &self.catalog
    }

    /// The file it names.
    pub(crate) fn file(&self) -> &Path {
        &self.file
    }
}
