//! Mapping an import IRI to one document.

use std::{io::ErrorKind, path::Path, sync::Arc};

use owl_structural_model::{DocumentLocation, DocumentSource, ImportIri};

use owl_structural_model::OntologyFormat;

use super::{FileLocation, LoaderError, LocalLoader, Substitution, SyntaxSniffer};
use crate::{OntologyLocator, ProjectScan, RegisteredOntology};

impl<F: OntologyFormat, L: OntologyLocator> LocalLoader<F, L> {
    /// A `file:` IRI, then the catalogs, then the projects, then the further
    /// locator.
    pub(super) async fn find(
        &self,
        import: &ImportIri,
    ) -> Result<Option<DocumentSource>, LoaderError> {
        self.substitutions().forget(import);
        let location = DocumentLocation::new(import.iri().clone());
        let file = FileLocation::try_from_location(&location).ok();
        if let Some(file) = &file
            && Self::is_file(file.path()).await?
        {
            return SyntaxSniffer::source_of(file.path()).await;
        }
        for catalog in self.catalogs() {
            if let Some(source) = catalog.source(import).await? {
                return Ok(Some(source));
            }
        }
        let missing = match self.find_declared(import).await {
            Ok(Some(source)) => return Ok(Some(source)),
            Ok(None) => None,
            Err(error @ LoaderError::NotFoundAmongUnreadable { .. }) => Some(error),
            Err(error) => return Err(error),
        };
        // Where a local file is concerns no other place.
        if file.is_none()
            && let Some(source) = self.find_further(import).await?
        {
            if let Some(LoaderError::NotFoundAmongUnreadable { unreadable, .. }) = missing {
                let made = Substitution::new(import, &source, unreadable);
                self.substitutions().add(made);
            }
            return Ok(Some(source));
        }
        missing.map_or(Ok(None), Err)
    }

    /// The single document of the further locator.
    async fn find_further(
        &self,
        import: &ImportIri,
    ) -> Result<Option<DocumentSource>, LoaderError> {
        let found = self.locator().candidates(import).await;
        let found = found.map_err(|error| LoaderError::Locator {
            import: Box::new(import.clone()),
            source: Box::new(error),
        })?;
        // bounded: the documents of one IRI.
        let mut candidates = Vec::new();
        for candidate in &found {
            let file = FileLocation::try_from_location(candidate.source().location())?;
            candidates.push(file.path().to_path_buf());
        }
        match found.as_slice() {
            [] => Ok(None),
            [only] => Ok(Some(only.source().clone())),
            _ => Err(LoaderError::ambiguous(import, candidates)),
        }
    }

    /// The single document for `import` in the projects: one that declares
    /// it or, if none does, one that a catalog of the projects names.
    async fn find_declared(
        &self,
        import: &ImportIri,
    ) -> Result<Option<DocumentSource>, LoaderError> {
        // bounded: one scan per project the caller names.
        let mut scans = Vec::new();
        for project in self.projects() {
            scans.push(project.scan().await?);
        }
        let mut found = Self::merged(&scans, import, ProjectScan::declaring);
        if found.is_empty() {
            found = Self::merged(&scans, import, ProjectScan::catalogued);
        }
        match found.as_slice() {
            [] => LoaderError::not_found(import, scans.iter().map(|scan| &**scan))
                .map_or(Ok(None), Err),
            [only] => Ok(Some(only.source().clone())),
            several => {
                let paths = several.iter().map(|it| it.path().to_path_buf());
                Err(LoaderError::ambiguous(import, paths.collect()))
            }
        }
    }

    /// What `candidates` finds in each scan, or only the scan's own choice
    /// among them. A document is taken once: named folders may overlap.
    fn merged<'a>(
        scans: &'a [Arc<ProjectScan>],
        import: &ImportIri,
        candidates: impl Fn(&'a ProjectScan, &ImportIri) -> Vec<&'a RegisteredOntology>,
    ) -> Vec<&'a RegisteredOntology> {
        // bounded: the documents of one IRI.
        let mut found: Vec<&RegisteredOntology> = Vec::new();
        for scan in scans {
            let mut own = candidates(scan, import);
            if let Some(chosen) = scan.choice(import)
                && own.contains(&chosen)
            {
                own = vec![chosen];
            }
            for ontology in own {
                if !found.iter().any(|known| known.path() == ontology.path()) {
                    found.push(ontology);
                }
            }
        }
        found
    }

    async fn is_file(path: &Path) -> Result<bool, LoaderError> {
        match tokio::fs::metadata(path).await {
            Ok(metadata) => Ok(metadata.is_file()),
            Err(error)
                if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                Ok(false)
            }
            Err(error) => Err(LoaderError::io(path, error)),
        }
    }
}
