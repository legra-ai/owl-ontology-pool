//! `catalog-v001.xml`: ontology IRIs mapped to local files.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use owl_structural_model::ImportIri;

use super::{CatalogEntry, CatalogFiles};
use crate::LoaderError;

/// The most `nextCatalog` hops followed from one catalog.
const MAX_CATALOG_DEPTH: usize = 16;

/// An OASIS XML catalog: `<uri name="ontology IRI" uri="file"/>` entries,
/// where `file` is relative to the catalog or a `file:` URI, plus the entries of
/// every `<nextCatalog catalog=".."/>` it chains to.
///
/// Earlier entries win over later ones and over chained catalogs, as in the
/// OASIS resolution order.
#[derive(Debug, Clone, Default)]
pub struct XmlCatalog {
    // bounded: one entry per ontology document the catalog lists.
    entries: HashMap<String, CatalogEntry>,
}

impl XmlCatalog {
    /// Read a catalog file and the catalogs it chains to.
    ///
    /// # Errors
    ///
    /// Returns [`LoaderError::Io`] when a catalog cannot be read,
    /// [`LoaderError::NotARegularFile`] when it is a folder, a named pipe or
    /// a device, [`LoaderError::CatalogTooLarge`] when it is larger than
    /// 16 MiB and [`LoaderError::Catalog`] when it is not well-formed XML or chains
    /// deeper than 16 catalogs.
    pub async fn load(path: &Path) -> Result<Self, LoaderError> {
        let mut problem = None;
        let catalog = Self::load_readable(path, &mut CatalogFiles::default(), |error| {
            problem.get_or_insert(error);
        })
        .await;
        match problem {
            Some(error) => Err(error),
            None => Ok(catalog),
        }
    }

    /// The entries of what can be read of a catalog file and the catalogs it
    /// chains to, taken from `files` if they were read before; each file that
    /// cannot be read goes to `report`, once per `files`.
    pub(crate) async fn load_readable(
        path: &Path,
        files: &mut CatalogFiles,
        mut report: impl FnMut(LoaderError),
    ) -> Self {
        let mut catalog = Self::default();
        // bounded: one path per catalog file of the chain.
        let mut seen = HashSet::new();
        // bounded: the chain of catalogs still to read, at most 16 deep.
        let mut pending = vec![(path.to_path_buf(), 0)];
        while let Some((path, depth)) = pending.pop() {
            if !seen.insert(path.clone()) {
                continue;
            }
            if depth > MAX_CATALOG_DEPTH {
                report(LoaderError::catalog(&path, "nextCatalog chain is too deep"));
                continue;
            }
            let Some(file) = files.get(&path, &mut report).await else {
                continue;
            };
            for (name, entry) in file.entries() {
                if !catalog.entries.contains_key(name) {
                    catalog.entries.insert(name.clone(), entry.clone());
                }
            }
            pending.extend(file.next().rev().map(|next| (next.clone(), depth + 1)));
        }
        catalog
    }

    /// Each mapped name with its entry, in the order of the names.
    pub(crate) fn into_entries(self) -> impl Iterator<Item = (String, CatalogEntry)> {
        // bounded: one entry per ontology document the catalog lists.
        let mut entries: Vec<_> = self.entries.into_iter().collect();
        entries.sort_unstable_by(|(a, _), (b, _)| a.cmp(b));
        entries.into_iter()
    }

    /// The local file an import IRI is mapped to.
    #[must_use]
    pub fn resolve(&self, import: &ImportIri) -> Option<&Path> {
        self.entries
            .get(import.iri().as_str())
            .map(CatalogEntry::file)
    }

    /// The number of mapped IRIs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when the catalog maps nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
