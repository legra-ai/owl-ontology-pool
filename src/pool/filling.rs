//! A decoding streamed from the loader to the consumer, kept only if it
//! fits the budget.

use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Instant,
};

use futures_core::Stream;
use owl_structural_model::{Axiom, OntologyId, RegistryError};

use super::{in_process::Shared, key::DecodingKey, state::LoadKind};
use crate::{DocumentDigest, digest::AxiomSizer};

/// Passes each decoded axiom to the consumer as it is pulled. Until the
/// measured size exceeds the budget it also keeps a copy; at the end a kept
/// copy is installed as resident, and an abandoned one marks the decoding
/// oversized, so later reads stream through without copying. The copy never
/// exceeds the budget.
pub(super) struct Filling<S> {
    source: S,
    copy: Option<Vec<Axiom>>,
    sizer: AxiomSizer,
    shared: Arc<Shared>,
    key: DecodingKey,
    id: OntologyId,
    kind: LoadKind,
    started: Instant,
    done: bool,
}

impl<S> Filling<S> {
    pub(super) fn new(
        source: S,
        shared: Arc<Shared>,
        (key, id): (DecodingKey, OntologyId),
        kind: LoadKind,
        keep: bool,
        started: Instant,
    ) -> Self {
        Self {
            source,
            // bounded: abandoned as soon as it exceeds the budget.
            copy: keep.then(Vec::new),
            sizer: AxiomSizer::default(),
            shared,
            key,
            id,
            kind,
            started,
            done: false,
        }
    }

    fn keep(&mut self, axiom: &Axiom) {
        self.sizer.absorb(axiom);
        if self.sizer.bytes() > self.shared.budget().limit() {
            self.copy = None;
        } else if let Some(copy) = &mut self.copy {
            copy.push(axiom.clone());
        }
    }

    /// Record the load time (from the fingerprint check to the last axiom)
    /// and keep the copy, or remember the decoding is
    /// too large to keep.
    fn finish(&mut self) {
        self.done = true;
        let took = self.started.elapsed();
        let size = self.sizer.bytes();
        let budget = self.shared.budget();
        let mut state = self.shared.lock();
        let decoding = state.decoding(self.key, &self.id);
        if self.kind == LoadKind::Load {
            decoding.monitor_mut().record_load(took);
        }
        match self.copy.take() {
            Some(copy) => {
                state.install(self.key, &self.id, copy.into(), size, budget);
            }
            None => decoding.mark_oversized(size),
        }
    }
}

impl<S, E> Stream for Filling<S>
where
    S: Stream<Item = Result<Axiom, E>> + Unpin,
{
    type Item = Result<Axiom, RegistryError<E, DocumentDigest>>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.done {
            return Poll::Ready(None);
        }
        match Pin::new(&mut self.source).poll_next(context) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Some(Ok(axiom))) => {
                self.keep(&axiom);
                Poll::Ready(Some(Ok(axiom)))
            }
            Poll::Ready(Some(Err(error))) => {
                self.done = true;
                Poll::Ready(Some(Err(RegistryError::Source(error))))
            }
            Poll::Ready(None) => {
                self.finish();
                Poll::Ready(None)
            }
        }
    }
}
