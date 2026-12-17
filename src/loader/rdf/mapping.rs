//! Reverse each candidate main triple of a document into an axiom.

use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use futures_core::Stream;
use futures_util::FutureExt;
use owl_rdf_mapping::{CancellationToken, Limits, MappingError, ReadError, read_axiom};
use owl_structural_model::{Axiom, DeclarationContext, DocumentLocation};
use rdf_structural_model::{Subject, Term, Triple};

use super::{
    graph::DocumentGraph,
    typed_graph::{GraphAccessError, TypedGraph},
    vocabulary::DeclarationType,
};
use crate::{LoaderError, MappingRefusals};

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
/// `read_axiom` of `owl-rdf-mapping` 0.0.20 returns a future that is not
/// `Send` (its recursion is boxed without a `Send` bound), so it is polled
/// to completion inside one `poll_next` and never held across an await: the
/// stream stays `Send`. The graph never waits, and the declaration context
/// must not either: a lookup that is still pending fails the document with
/// [`LoaderError::PendingDeclarationLookup`]. The pool's own context
/// answers from memory and is always ready. `owl-rdf-mapping` 0.0.22 makes
/// the reader's futures `Send` and takes the context directly; adopting it
/// removes this restriction.
pub(super) struct MappedAxioms<D> {
    graph: Arc<TypedGraph<D>>,
    header: Subject,
    next: usize,
    limits: Limits,
    cancellation: CancellationToken,
    refusals: MappingRefusals,
    location: DocumentLocation,
    failed: bool,
}

impl<D: DeclarationContext> MappedAxioms<D> {
    pub(super) fn new(
        graph: DocumentGraph,
        header: Subject,
        context: D,
        refusals: MappingRefusals,
        location: DocumentLocation,
    ) -> Self {
        Self {
            graph: Arc::new(TypedGraph::new(graph, context)),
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
                triple.predicate().as_str() == DeclarationType::RDF_TYPE
                    && matches!(triple.object(), Term::Iri(kind)
                        if BLANK_ROOT_TYPES.contains(&kind.as_str()))
            }
            Subject::Extension(never) => match *never {},
        }
    }

    /// `None` when the declaration context did not answer at once.
    fn read(&self, triple: &Triple) -> Option<Result<Axiom, ReadError<GraphAccessError>>> {
        read_axiom(triple, &*self.graph, &self.limits, &self.cancellation).now_or_never()
    }

    fn kind(error: &ReadError<GraphAccessError>) -> String {
        match error {
            ReadError::Mapping(MappingError::PropertyTyping(_)) => {
                "property typing required or conflicting".to_owned()
            }
            ReadError::Mapping(other) => other.to_string(),
            ReadError::Access(access) => access.to_string(),
        }
    }

    fn fail(&mut self, error: LoaderError) -> Option<Result<Axiom, LoaderError>> {
        self.failed = true;
        Some(Err(error))
    }

    /// The next axiom, skipping refusals the policy skips.
    fn pull(&mut self) -> Option<Result<Axiom, LoaderError>> {
        if self.failed {
            return None;
        }
        let graph = Arc::clone(&self.graph);
        while let Some(triple) = graph.graph().row(self.next) {
            self.next += 1;
            if !self.is_candidate(triple) {
                continue;
            }
            match self.read(triple) {
                None => {
                    let error =
                        LoaderError::PendingDeclarationLookup(Box::new(self.location.clone()));
                    return self.fail(error);
                }
                Some(Ok(axiom)) => return Some(Ok(axiom)),
                Some(Err(ReadError::Access(GraphAccessError::Lookup(lookup)))) => {
                    return self.fail(LoaderError::decode(&self.location, lookup));
                }
                Some(Err(error)) => match &self.refusals {
                    MappingRefusals::Skip(tally) => tally.count(&Self::kind(&error)),
                    MappingRefusals::Fail => {
                        return self.fail(LoaderError::refused(&self.location, error));
                    }
                },
            }
        }
        None
    }
}

impl<D: DeclarationContext> Stream for MappedAxioms<D> {
    type Item = Result<Axiom, LoaderError>;

    fn poll_next(mut self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Poll::Ready(self.pull())
    }
}

impl<D> Unpin for MappedAxioms<D> {}
