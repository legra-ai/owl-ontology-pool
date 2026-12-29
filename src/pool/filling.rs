//! The loading reader: decodes from the source, filling the shared copy.

use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Instant,
};

use futures_core::Stream;
use owl_structural_model::{ApproxBytes, DocumentItem, OntologyId, RegistryError};

use super::{
    ContentKey, content_pool::Shared, flight::Flight, key::DecodingKey, sizer::ItemSizer,
    state::LoadKind,
};

/// Passes each decoded item (ontology annotation or axiom) to its consumer as it is pulled, and while the
/// copy is kept also appends it to the shared [`Flight`], reserving its
/// bytes in the budget first. When a reservation fails the copy is
/// abandoned at once and this reader streams through; a copy that completes
/// becomes resident. Dropping the reader early abandons the copy.
pub(super) struct Filling<S, C: ContentKey, D> {
    source: S,
    flight: Option<Arc<Flight>>,
    sizer: ItemSizer,
    reserved: ApproxBytes,
    shared: Arc<Shared<C, D>>,
    key: DecodingKey<C>,
    id: OntologyId,
    kind: LoadKind,
    started: Instant,
    done: bool,
    /// Whether the pool has counted how this decoding ended.
    counted: bool,
}

impl<S, C: ContentKey, D> Filling<S, C, D> {
    pub(super) fn new(
        source: S,
        shared: Arc<Shared<C, D>>,
        (key, id): (DecodingKey<C>, OntologyId),
        (kind, flight): (LoadKind, Option<Arc<Flight>>),
        started: Instant,
    ) -> Self {
        Self {
            source,
            flight,
            sizer: ItemSizer::default(),
            reserved: ApproxBytes::ZERO,
            shared,
            key,
            id,
            kind,
            started,
            done: false,
            counted: false,
        }
    }

    fn keep(&mut self, item: &DocumentItem) {
        self.sizer.absorb(item);
        let Some(flight) = &self.flight else {
            return;
        };
        let wanted = self.sizer.bytes() - self.reserved;
        let budget = self.shared.budget();
        if self.shared.lock().reserve(wanted, budget) {
            self.reserved = self.reserved + wanted;
            flight.push(item.clone());
        } else {
            self.abandon();
        }
    }

    /// Give up the copy and its reservation; followers fall back.
    fn abandon(&mut self) {
        let Some(flight) = self.flight.take() else {
            return;
        };
        flight.abandon();
        let mut state = self.shared.lock();
        state.release(self.reserved);
        state.decoding(&self.key, &self.id).set_flight(None);
        self.reserved = ApproxBytes::ZERO;
    }

    /// Stop before the end of the source: give up the copy and count the
    /// decoding as abandoned.
    fn stop(&mut self) {
        self.abandon();
        if !self.counted {
            self.counted = true;
            self.shared.lock().abandon(&self.key, &self.id);
        }
    }

    /// Count the completed decoding, record the load time and install the
    /// copy, or remember the decoding is too large to keep.
    fn finish(&mut self) {
        self.done = true;
        self.counted = true;
        let took = self.started.elapsed();
        let size = self.sizer.bytes();
        let completed = self.flight.take().and_then(|flight| flight.complete());
        let mut state = self.shared.lock();
        // The declarations never shrink, so what is too large now stays so.
        let limit = state.room(self.shared.budget()).limit();
        state.complete(&self.key, &self.id, self.kind);
        match completed {
            Some(items) => state.install_reserved(&self.key, &self.id, items, self.reserved),
            None if size > limit => state.decoding(&self.key, &self.id).mark_oversized(size),
            None => state.decoding(&self.key, &self.id).measure(size),
        }
        if self.kind == LoadKind::Load {
            state
                .decoding(&self.key, &self.id)
                .monitor_mut()
                .record_load(took);
        }
    }
}

// The reader never pins its content identity or the pool's bookkeeping in
// place, so it moves freely whenever its source does.
impl<S: Unpin, C: ContentKey, D> Unpin for Filling<S, C, D> {}

impl<S, C: ContentKey, D> Drop for Filling<S, C, D> {
    fn drop(&mut self) {
        self.stop();
    }
}

impl<S, E, C, D> Stream for Filling<S, C, D>
where
    S: Stream<Item = Result<DocumentItem, E>> + Unpin,
    C: ContentKey,
{
    type Item = Result<DocumentItem, RegistryError<E, C>>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.done {
            return Poll::Ready(None);
        }
        match Pin::new(&mut self.source).poll_next(context) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Some(Ok(item))) => {
                self.keep(&item);
                Poll::Ready(Some(Ok(item)))
            }
            Poll::Ready(Some(Err(error))) => {
                self.done = true;
                self.stop();
                Poll::Ready(Some(Err(RegistryError::Source(error))))
            }
            Poll::Ready(None) => {
                self.finish();
                Poll::Ready(None)
            }
        }
    }
}
