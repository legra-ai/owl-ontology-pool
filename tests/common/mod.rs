//! Fixtures shared by the integration tests.
#![allow(dead_code, reason = "each test file uses a subset")]

#[cfg(feature = "local-files")]
mod files;
#[cfg(feature = "local-files")]
mod formats;

#[cfg(feature = "local-files")]
#[allow(unused_imports, reason = "each test file uses a subset")]
pub use files::{Fixture, OntologyText, one_body_budget, pool};
#[cfg(feature = "local-files")]
#[allow(unused_imports, reason = "each test file uses a subset")]
pub use formats::{Formats, FunctionalFormat, OwlXmlFormat, RdfFormat, TurtleFormat, formats};
use futures_util::{Stream, StreamExt};
use iri_rfc3987::Iri;
use owl_ontology_pool::MemoryBudget;
use owl_structural_model::{Annotation, Axiom, DocumentItem, ImportIri};

pub const EX: &str = "http://example.org/";

pub fn iri(suffix: &str) -> Iri<String> {
    Iri::parse_owned(format!("{EX}{suffix}")).expect("IRI")
}

pub fn import(suffix: &str) -> ImportIri {
    ImportIri::new(iri(suffix))
}

/// A budget so small that every unpinned, unread ontology is evicted.
pub fn tiny_budget() -> MemoryBudget {
    MemoryBudget::bytes(1)
}

/// Pull a test stream to its end, keeping every item of the body.
pub async fn drain_items<E: std::fmt::Debug>(
    mut stream: impl Stream<Item = Result<DocumentItem, E>> + Unpin,
) -> Vec<DocumentItem> {
    // bounded: a test fixture's handful of items.
    let mut items = Vec::new();
    while let Some(item) = stream.next().await {
        items.push(item.expect("item"));
    }
    items
}

/// Pull a test stream to its end, keeping its axioms.
pub async fn drain<E: std::fmt::Debug>(
    stream: impl Stream<Item = Result<DocumentItem, E>> + Unpin,
) -> Vec<Axiom> {
    drain_items(stream)
        .await
        .into_iter()
        .filter_map(DocumentItem::into_axiom)
        .collect()
}

/// Pull a test stream to its end, keeping its ontology annotations.
pub async fn drain_annotations<E: std::fmt::Debug>(
    stream: impl Stream<Item = Result<DocumentItem, E>> + Unpin,
) -> Vec<Annotation> {
    drain_items(stream)
        .await
        .iter()
        .filter_map(DocumentItem::as_ontology_annotation)
        .cloned()
        .collect()
}
