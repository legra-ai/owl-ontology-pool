//! The body stream every local loader returns.

use std::{
    pin::Pin,
    task::{Context, Poll},
};

use futures_core::Stream;
use owl_structural_model::FormatError;
use owl_structural_model::{DocumentItem, DocumentLocation};

use super::LoaderError;

/// One document's body, decoded only as the consumer pulls it.
#[derive(Debug)]
pub struct DocumentItems<S> {
    items: S,
    location: DocumentLocation,
}

impl<S> DocumentItems<S> {
    pub(crate) fn new(items: S, location: DocumentLocation) -> Self {
        Self { items, location }
    }

    /// The items of the format.
    pub(super) const fn of_format(&self) -> &S {
        &self.items
    }
}

impl<S> Stream for DocumentItems<S>
where
    S: Stream<Item = Result<DocumentItem, FormatError>> + Unpin,
{
    type Item = Result<DocumentItem, LoaderError>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = &mut *self;
        Pin::new(&mut this.items).poll_next(context).map(|item| {
            item.map(|it| it.map_err(|error| LoaderError::format(&this.location, error)))
        })
    }
}
