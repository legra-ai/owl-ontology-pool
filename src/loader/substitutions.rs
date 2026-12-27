//! Imports taken from elsewhere although a broken local file may hold them.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use owl_structural_model::{DocumentSource, ImportIri};

/// An import that no readable local file declares and that the further
/// locator knew, while some local files could not be read. One of those may
/// hold the ontology, perhaps in another version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Substitution {
    import: ImportIri,
    source: DocumentSource,
    // bounded: one path per file or folder that could not be read.
    unreadable: Vec<PathBuf>,
}

impl Substitution {
    pub(super) fn new(
        import: &ImportIri,
        source: &DocumentSource,
        unreadable: Vec<PathBuf>,
    ) -> Self {
        Self {
            import: import.clone(),
            source: source.clone(),
            unreadable,
        }
    }

    /// The import.
    #[must_use]
    pub fn import(&self) -> &ImportIri {
        &self.import
    }

    /// The document that is used for it.
    #[must_use]
    pub fn source(&self) -> &DocumentSource {
        &self.source
    }

    /// The local files and folders that could not be read, in path order.
    pub fn unreadable(&self) -> impl ExactSizeIterator<Item = &Path> {
        self.unreadable.iter().map(PathBuf::as_path)
    }
}

/// The [`Substitution`]s a loader has made, shared by every clone: keep one
/// clone and read it after loading.
#[derive(Debug, Clone, Default)]
pub struct Substitutions {
    // bounded: at most one per import the loader is asked for.
    made: Arc<Mutex<HashMap<ImportIri, Substitution>>>,
}

impl Substitutions {
    /// Those made so far, in the order of the import IRIs. What counts for an
    /// import is the latest time it was located.
    #[must_use]
    pub fn made(&self) -> Vec<Substitution> {
        let made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        // bounded: at most one per import the loader is asked for.
        let mut made: Vec<_> = made.values().cloned().collect();
        made.sort_unstable_by(|a, b| a.import.iri().as_str().cmp(b.import.iri().as_str()));
        made
    }

    pub(super) fn add(&self, substitution: Substitution) {
        let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        made.insert(substitution.import.clone(), substitution);
    }

    /// Forget an earlier answer for `import`, which is located again.
    pub(super) fn forget(&self, import: &ImportIri) {
        let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        made.remove(import);
    }
}
