//! The place that knows nothing.

use std::convert::Infallible;

use owl_structural_model::ImportIri;

use super::{OntologyCandidate, OntologyLocator};

/// A locator that finds nothing: no further place to look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoLocator;

impl OntologyLocator for NoLocator {
    type Error = Infallible;

    async fn candidates(&self, _: &ImportIri) -> Result<Vec<OntologyCandidate>, Infallible> {
        Ok(Vec::new())
    }
}
