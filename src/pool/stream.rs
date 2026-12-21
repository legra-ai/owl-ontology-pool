//! The body stream the pool hands out.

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
use owl_structural_model::{DocumentItem, RegistryError};

/// Ties a stream to its pool borrow and error type without owning either.
type Marker<'p, E, C> = PhantomData<(&'p (), fn() -> (E, C))>;
type Item<E, C> = Result<DocumentItem, RegistryError<E, C>>;
type Decoding<'p, E, C> = Pin<Box<dyn Stream<Item = Item<E, C>> + Send + 'p>>;

/// The body of one ontology, pulled one item at a time: its ontology
/// annotations and its axioms, in the order the loader decodes them.
///
/// Either a resident copy, which the pool does not evict while the stream
/// exists, or a decoding straight from the loader, produced only as the
/// consumer pulls. A decoding that fits the budget becomes resident when it
/// ends; one that does not is never held whole.
pub struct PoolItems<'p, E, C>(Source<'p, E, C>);

enum Source<'p, E, C> {
    Resident {
        items: Arc<Vec<DocumentItem>>,
        next: usize,
        _reading: Reading,
        _marker: Marker<'p, E, C>,
    },
    Decoding(Decoding<'p, E, C>),
}

impl<'p, E, C> PoolItems<'p, E, C> {
    pub(super) fn resident(items: Arc<Vec<DocumentItem>>, streams: &Arc<AtomicUsize>) -> Self {
        Self(Source::Resident {
            items,
            next: 0,
            _reading: Reading::start(streams),
            _marker: PhantomData,
        })
    }

    pub(super) fn decoding(stream: impl Stream<Item = Item<E, C>> + Send + 'p) -> Self {
        Self(Source::Decoding(Box::pin(stream)))
    }
}

impl<E, C> Stream for PoolItems<'_, E, C> {
    type Item = Item<E, C>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        match &mut self.0 {
            Source::Resident { items, next, .. } => {
                let item = items.get(*next).cloned();
                *next += usize::from(item.is_some());
                Poll::Ready(item.map(Ok))
            }
            Source::Decoding(stream) => stream.as_mut().poll_next(context),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match &self.0 {
            Source::Resident { items, next, .. } => {
                let remaining = items.len() - next;
                (remaining, Some(remaining))
            }
            Source::Decoding(stream) => stream.size_hint(),
        }
    }
}

impl<E, C> std::fmt::Debug for PoolItems<'_, E, C> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Source::Resident { items, next, .. } => formatter
                .debug_struct("PoolItems::Resident")
                .field("len", &items.len())
                .field("next", next)
                .finish(),
            Source::Decoding(_) => formatter.write_str("PoolItems::Decoding"),
        }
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
