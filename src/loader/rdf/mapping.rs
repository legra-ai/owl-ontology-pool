//! Reverse each candidate main triple of a document into an axiom.

use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use futures_core::Stream;
use futures_util::FutureExt;
use owl_rdf_mapping::{CancellationToken, Limits, MappingError, ReadError, read_axiom};
use owl_structural_model::{Axiom, DocumentLocation};
use rdf_structural_model::{Subject, Term, Triple};

use super::graph::{DocumentGraph, OversizedTerm};
use crate::{LoaderError, MappingRefusals};

const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

/// `rdf:type` objects that make a blank-node subject an axiom's main triple.
const BLANK_ROOT_TYPES: [&str; 4] = [
    "http://www.w3.org/2002/07/owl#AllDisjointClasses",
    "http://www.w3.org/2002/07/owl#AllDisjointProperties",
    "http://www.w3.org/2002/07/owl#AllDifferent",
    "http://www.w3.org/2002/07/owl#NegativePropertyAssertion",
];

/// The axioms of one RDF document, reversed one candidate at a time.
///
/// The mapper selects no main triples itself, so every triple with a named
/// subject other than the ontology node, and every blank-node `rdf:type`
/// triple of an n-ary axiom form, is offered as a candidate.
///
/// `read_axiom` returns a future that is not `Send` (its recursion is boxed
/// without a `Send` bound). Over this in-memory graph it never waits, so it
/// is polled to completion inside one `poll_next` and never held across an
/// await: the stream stays `Send`.
pub(super) struct MappedAxioms {
    graph: Arc<DocumentGraph>,
    header: Subject,
    next: usize,
    limits: Limits,
    cancellation: CancellationToken,
    refusals: MappingRefusals,
    location: DocumentLocation,
    failed: bool,
}

impl MappedAxioms {
    pub(super) fn new(
        graph: DocumentGraph,
        header: Subject,
        refusals: MappingRefusals,
        location: DocumentLocation,
    ) -> Self {
        Self {
            graph: Arc::new(graph),
            header,
            next: 0,
            limits: Limits::default(),
            cancellation: CancellationToken::default(),
            refusals,
            location,
            failed: false,
        }
    }

    fn is_candidate(&self, triple: &Triple) -> bool {
        if triple.subject() == &self.header {
            return false;
        }
        match triple.subject() {
            Subject::Iri(_) => true,
            Subject::BlankNode(_) => {
                triple.predicate().as_str() == RDF_TYPE
                    && matches!(triple.object(), Term::Iri(kind)
                        if BLANK_ROOT_TYPES.contains(&kind.as_str()))
            }
            Subject::Extension(never) => match *never {},
        }
    }

    fn read(&self, triple: &Triple) -> Result<Axiom, ReadError<OversizedTerm>> {
        read_axiom(triple, &*self.graph, &self.limits, &self.cancellation)
            .now_or_never()
            .unwrap_or(Err(ReadError::Mapping(MappingError::Malformed(
                "the in-memory graph never waits",
            ))))
    }

    fn kind(error: &ReadError<OversizedTerm>) -> String {
        match error {
            ReadError::Mapping(MappingError::PropertyTyping(_)) => {
                "property typing required or conflicting".to_owned()
            }
            ReadError::Mapping(other) => other.to_string(),
            ReadError::Access(oversized) => oversized.to_string(),
        }
    }

    /// The next axiom, skipping refusals the policy skips.
    fn pull(&mut self) -> Option<Result<Axiom, LoaderError>> {
        if self.failed {
            return None;
        }
        let graph = Arc::clone(&self.graph);
        while let Some(triple) = graph.row(self.next) {
            self.next += 1;
            if !self.is_candidate(triple) {
                continue;
            }
            match self.read(triple) {
                Ok(axiom) => return Some(Ok(axiom)),
                Err(error) => match &self.refusals {
                    MappingRefusals::Skip(tally) => tally.count(&Self::kind(&error)),
                    MappingRefusals::Fail => {
                        self.failed = true;
                        return Some(Err(LoaderError::refused(&self.location, error)));
                    }
                },
            }
        }
        None
    }
}

impl Stream for MappedAxioms {
    type Item = Result<Axiom, LoaderError>;

    fn poll_next(mut self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Poll::Ready(self.pull())
    }
}
