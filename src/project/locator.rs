//! A project as a place to look for ontologies.

use std::fmt::Debug;

use owl_structural_model::ImportIri;

use owl_structural_model::OntologyFormat;

use super::{ProjectOntologies, RegisteredOntology};
use crate::{LoaderError, OntologyCandidate, OntologyLocator};

impl RegisteredOntology {
    fn candidate(&self) -> OntologyCandidate {
        let candidate = OntologyCandidate::new(self.source().clone());
        match self.id().version_iri() {
            Some(version) => candidate.with_version_iri(version.clone()),
            None => candidate,
        }
    }
}

/// Finds what [`ProjectScan::choice`](crate::ProjectScan::choice) gives or, if
/// that decides nothing, all of
/// [`ProjectScan::candidates`](crate::ProjectScan::candidates). Scans the
/// project on first use.
///
/// An ontology that is not found while some files could not be read is
/// [`LoaderError::NotFoundAmongUnreadable`].
impl<F: OntologyFormat + Debug> OntologyLocator for ProjectOntologies<F> {
    type Error = LoaderError;

    async fn candidates(
        &self,
        ontology: &ImportIri,
    ) -> Result<Vec<OntologyCandidate>, LoaderError> {
        let scan = self.scan().await?;
        let found: Vec<_> = match scan.choice(ontology) {
            Some(chosen) => vec![chosen.candidate()],
            None => scan
                .candidates(ontology)
                .map(RegisteredOntology::candidate)
                .collect(),
        };
        match LoaderError::not_found(ontology, [&*scan]) {
            Some(error) if found.is_empty() => Err(error),
            _ => Ok(found),
        }
    }
}
