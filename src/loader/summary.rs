//! Summaries of syntaxes that decode without a declaration context.

use futures_util::StreamExt;
use owl_structural_model::{DeclarationFacts, DocumentSummary, OpenedDocument};

use super::{DocumentAxioms, LoaderError};

/// Reads a document's declarations by streaming its axioms once and keeping
/// only the declared entities.
pub(super) struct StreamedSummary;

impl StreamedSummary {
    #[cfg_attr(
        not(any(feature = "owl-functional", feature = "owl-xml")),
        allow(
            dead_code,
            reason = "used by the OWL codecs, both disabled in this build"
        )
    )]
    pub(super) async fn of(
        opened: OpenedDocument<DocumentAxioms>,
    ) -> Result<DocumentSummary, LoaderError> {
        let (header, mut axioms) = opened.into_parts();
        let mut facts = DeclarationFacts::new();
        while let Some(axiom) = axioms.next().await {
            facts.observe(&axiom?);
        }
        Ok(DocumentSummary::new(header, facts))
    }
}
