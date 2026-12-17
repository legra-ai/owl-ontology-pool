//! The axiom stream of one resident ontology.

use std::{
    marker::PhantomData,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll},
};

use futures_core::Stream;
use owl_structural_model::{Axiom, RegistryError};

use crate::DocumentDigest;

/// Ties a stream to its pool borrow and error type without owning either.
type Marker<'p, E> = PhantomData<(&'p (), fn() -> E)>;

/// The axioms of one ontology, pulled one at a time.
///
/// While the stream exists the pool does not evict the ontology. Each axiom
/// is produced only when polled, so the consumer sets the pace.
pub struct PoolAxioms<'p, E> {
    axioms: Arc<[Axiom]>,
    next: usize,
    _reading: Reading,
    _marker: Marker<'p, E>,
}

impl<E> PoolAxioms<'_, E> {
    pub(super) fn new(axioms: Arc<[Axiom]>, streams: &Arc<AtomicUsize>) -> Self {
        Self {
            axioms,
            next: 0,
            _reading: Reading::start(streams),
            _marker: PhantomData,
        }
    }
}

impl<E> Stream for PoolAxioms<'_, E> {
    type Item = Result<Axiom, RegistryError<E, DocumentDigest>>;

    fn poll_next(mut self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let item = self.axioms.get(self.next).cloned();
        self.next += usize::from(item.is_some());
        Poll::Ready(item.map(Ok))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.axioms.len() - self.next;
        (remaining, Some(remaining))
    }
}

impl<E> std::fmt::Debug for PoolAxioms<'_, E> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PoolAxioms")
            .field("len", &self.axioms.len())
            .field("next", &self.next)
            .finish()
    }
}

/// Counts an active stream; dropping it is an atomic decrement only.
struct Reading(Arc<AtomicUsize>);

impl Reading {
    fn start(streams: &Arc<AtomicUsize>) -> Self {
        streams.fetch_add(1, Ordering::AcqRel);
        Self(Arc::clone(streams))
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}
