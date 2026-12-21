//! Summaries of syntaxes that decode without a declaration context.

use futures_util::StreamExt;
use owl_structural_model::{DeclarationFacts, DocumentSummary, OpenedDocument};

use super::{DocumentItems, LoaderError};

/// Reads a document's declarations by streaming its body once and keeping
/// only the declared entities; ontology annotations are passed over.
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
        opened: OpenedDocument<DocumentItems>,
    ) -> Result<DocumentSummary<DeclarationFacts>, LoaderError> {
        let (header, mut items) = opened.into_parts();
        let mut facts = DeclarationFacts::new();
        while let Some(item) = items.next().await {
            facts.observe_item(&item?);
        }
        Ok(DocumentSummary::new(header, facts))
    }
}
