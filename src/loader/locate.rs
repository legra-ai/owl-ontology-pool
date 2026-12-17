//! Mapping an import IRI to one local document.

use std::path::PathBuf;

use owl_structural_model::{DocumentLocation, DocumentSource, ImportIri};

use super::{FileLocation, LoaderError, LocalLoader};

impl LocalLoader {
    /// A `file:` IRI, then the catalogs, then the directory index.
    pub(super) async fn find(
        &self,
        import: &ImportIri,
    ) -> Result<Option<DocumentSource>, LoaderError> {
        if let Some(path) = Self::named_file(import) {
            return Self::source_of(&path).await;
        }
        let catalogued = self.catalogs().find_map(|catalog| catalog.resolve(import));
        if let Some(path) = catalogued {
            return match Self::source_of(path).await? {
                Some(source) => Ok(Some(source)),
                None => Err(LoaderError::UnknownSyntax(path.to_path_buf())),
            };
        }
        self.index().await?.lookup(import)
    }

    fn named_file(import: &ImportIri) -> Option<PathBuf> {
        let location = DocumentLocation::new(import.iri().clone());
        let file = FileLocation::try_from_location(&location).ok()?;
        file.path().is_file().then(|| file.path().to_path_buf())
    }
}
