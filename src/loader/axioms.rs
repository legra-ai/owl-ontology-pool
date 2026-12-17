//! The axiom stream every local loader returns.

use std::{
    pin::Pin,
    task::{Context, Poll},
};

use futures_core::Stream;
use owl_structural_model::Axiom;

use super::LoaderError;

type Inner = Pin<Box<dyn Stream<Item = Result<Axiom, LoaderError>> + Send>>;

/// One document's axioms, decoded only as the consumer pulls them.
///
/// The stream ends after the first error.
pub struct DocumentAxioms(Inner);

impl DocumentAxioms {
    #[cfg_attr(
        not(any(
            feature = "owl-functional",
            feature = "owl-xml",
            feature = "rdf-mapping"
        )),
        allow(dead_code, reason = "used by the codecs, all disabled in this build")
    )]
    pub(crate) fn new(
        stream: impl Stream<Item = Result<Axiom, LoaderError>> + Send + 'static,
    ) -> Self {
        Self(Box::pin(stream))
    }
}

impl Stream for DocumentAxioms {
    type Item = Result<Axiom, LoaderError>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.as_mut().poll_next(context)
    }
}

impl std::fmt::Debug for DocumentAxioms {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("DocumentAxioms")
    }
}
