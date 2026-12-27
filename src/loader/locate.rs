//! Mapping an import IRI to one local document.

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use owl_structural_model::{DocumentLocation, DocumentSource, ImportIri};

use super::{FileLocation, LoaderError, LocalLoader};
use crate::{ProjectDiagnostic, RegisteredOntology};

impl LocalLoader {
    /// A `file:` IRI, then the catalogs, then the projects.
    pub(super) async fn find(
        &self,
        import: &ImportIri,
    ) -> Result<Option<DocumentSource>, LoaderError> {
        if let Some(path) = Self::named_file(import).await? {
            return Self::source_of(&path).await;
        }
        let catalogued = self.catalogs().find_map(|catalog| catalog.resolve(import));
        if let Some(path) = catalogued {
            return match Self::source_of(path).await? {
                Some(source) => Ok(Some(source)),
                None => Err(LoaderError::UnknownSyntax(path.to_path_buf())),
            };
        }
        self.find_declared(import).await
    }

    /// The single document of the projects that declares `import`.
    async fn find_declared(
        &self,
        import: &ImportIri,
    ) -> Result<Option<DocumentSource>, LoaderError> {
        // bounded: the documents that declare one IRI.
        let mut found: Vec<RegisteredOntology> = Vec::new();
        // bounded: one path per file or folder that could not be read.
        let mut unreadable: Vec<PathBuf> = Vec::new();
        for project in self.projects() {
            let scan = project.scan().await?;
            for ontology in scan.candidates(import) {
                // Folders the caller named may overlap.
                if !found.iter().any(|known| known.path() == ontology.path()) {
                    found.push(ontology.clone());
                }
            }
            unreadable.extend(
                scan.diagnostics()
                    .filter(|diagnostic| diagnostic.may_hide_ontology())
                    .filter_map(ProjectDiagnostic::path)
                    .map(Path::to_path_buf),
            );
        }
        match found.as_slice() {
            [] if unreadable.is_empty() => Ok(None),
            [] => {
                unreadable.sort_unstable();
                unreadable.dedup();
                Err(LoaderError::NotFoundAmongUnreadable {
                    import: Box::new(import.clone()),
                    unreadable,
                })
            }
            [only] => Ok(Some(only.source().clone())),
            several => {
                let mut candidates: Vec<_> =
                    several.iter().map(|it| it.path().to_path_buf()).collect();
                candidates.sort_unstable();
                Err(LoaderError::AmbiguousImport {
                    import: Box::new(import.clone()),
                    candidates,
                })
            }
        }
    }

    /// The existing file a `file:` IRI names.
    async fn named_file(import: &ImportIri) -> Result<Option<PathBuf>, LoaderError> {
        let location = DocumentLocation::new(import.iri().clone());
        let Ok(file) = FileLocation::try_from_location(&location) else {
            return Ok(None);
        };
        match tokio::fs::metadata(file.path()).await {
            Ok(metadata) => Ok(metadata.is_file().then(|| file.path().to_path_buf())),
            Err(error)
                if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                Ok(None)
            }
            Err(error) => Err(LoaderError::io(file.path(), error)),
        }
    }
}
