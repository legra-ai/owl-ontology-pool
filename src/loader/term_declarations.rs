//! What one document declares one term as.

use futures_util::StreamExt;
use iri_rfc3987::Iri;
use owl_structural_model::{
    Axiom, DocumentItem, DocumentSource, EntityKinds, NoDeclarations, OntologyLoader,
};

#[cfg(feature = "rdf-mapping")]
use super::FileLocation;
use super::{DocumentItems, LoaderError, LocalLoader};

/// Reads the declarations of one term.
pub(crate) struct TermDeclarations;

impl TermDeclarations {
    /// The kinds `source` declares `term` as. Reads the document to its end,
    /// one statement at a time, and builds no index of it.
    pub(crate) async fn read(
        source: &DocumentSource,
        term: &Iri<String>,
    ) -> Result<EntityKinds, LoaderError> {
        #[cfg(feature = "rdf-mapping")]
        if source.syntax().is_rdf() {
            let file = FileLocation::try_from_location(source.location())?;
            let location = source.location();
            return super::rdf::RdfTerm::read(file.path(), location, source.syntax(), term).await;
        }
        let opened = LocalLoader::builder()
            .build()
            .open(source, NoDeclarations)
            .await?;
        Self::of_items(opened.into_parts().1, term).await
    }

    async fn of_items(
        mut items: DocumentItems,
        term: &Iri<String>,
    ) -> Result<EntityKinds, LoaderError> {
        let mut kinds = EntityKinds::empty();
        while let Some(item) = items.next().await {
            if let DocumentItem::Axiom(Axiom::Declaration { entity, .. }) = item?
                && entity.iri() == term
            {
                kinds = kinds.with(entity.kind());
            }
        }
        Ok(kinds)
    }
}
