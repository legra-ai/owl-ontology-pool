//! The body stream every local loader returns.

use std::{
    pin::Pin,
    task::{Context, Poll},
};

use futures_core::Stream;
use owl_structural_model::DocumentItem;

use super::LoaderError;

type Inner = Pin<Box<dyn Stream<Item = Result<DocumentItem, LoaderError>> + Send>>;

/// One document's body, decoded only as the consumer pulls it: ontology
/// annotations and axioms, in the order of the document's syntax. The
/// Functional-Style and OWL/XML grammars put the annotations first; an RDF
/// document may interleave them with the axioms of its ontology node.
///
/// The stream ends after the first error.
pub struct DocumentItems(Inner);

impl DocumentItems {
    #[cfg_attr(
        not(any(
            feature = "owl-functional",
            feature = "owl-xml",
            feature = "rdf-mapping"
        )),
        allow(dead_code, reason = "used by the codecs, all disabled in this build")
    )]
    pub(crate) fn new(
        stream: impl Stream<Item = Result<DocumentItem, LoaderError>> + Send + 'static,
    ) -> Self {
        Self(Box::pin(stream))
    }
}

impl Stream for DocumentItems {
    type Item = Result<DocumentItem, LoaderError>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.as_mut().poll_next(context)
    }
}

impl std::fmt::Debug for DocumentItems {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("DocumentItems")
    }
}
