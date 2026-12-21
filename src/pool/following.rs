//! A reader that joins a load in flight.

use std::sync::Arc;

use futures_core::Stream;
use futures_util::{StreamExt, stream};
use owl_structural_model::{
    DocumentItem, OntologyHandle, OntologyLoader, PoolLoader, RegistryError,
};

use super::{
    ContentKey, ContentPool, ScopeDeclarations, StubDeclarations,
    flight::{Arrival, Flight},
    key::DecodingKey,
    state::LoadKind,
};

type Item<E, C> = Result<DocumentItem, RegistryError<E, C>>;

/// Reads the copy another reader is loading, waiting for each item. If
/// that copy is abandoned, it streams the rest from the source itself,
/// skipping what it has already read, without keeping a copy.
pub(super) struct Following<'p, L: OntologyLoader, C: ContentKey, D: StubDeclarations> {
    pool: &'p ContentPool<C, D>,
    loader: &'p L,
    handle: &'p OntologyHandle<C>,
    declarations: ScopeDeclarations<D>,
    flight: Arc<Flight>,
    index: usize,
    source: Option<L::Items<ScopeDeclarations<D>>>,
    /// The fall-back decoding under way, until the pool has counted how
    /// it ended.
    fallback: Option<(DecodingKey<C>, LoadKind)>,
    ended: bool,
}

impl<'p, L, C, D> Following<'p, L, C, D>
where
    L: PoolLoader<ContentPool<C, D>>,
    C: ContentKey,
    D: StubDeclarations,
{
    pub(super) fn new(
        pool: &'p ContentPool<C, D>,
        loader: &'p L,
        handle: &'p OntologyHandle<C>,
        declarations: ScopeDeclarations<D>,
        flight: Arc<Flight>,
    ) -> Self {
        Self {
            pool,
            loader,
            handle,
            declarations,
            flight,
            index: 0,
            source: None,
            fallback: None,
            ended: false,
        }
    }

    pub(super) fn into_stream(self) -> impl Stream<Item = Item<L::Error, C>> + Send + 'p {
        stream::unfold(self, |mut reader| async move {
            let item = reader.next().await?;
            Some((item, reader))
        })
    }

    async fn next(&mut self) -> Option<Item<L::Error, C>> {
        if self.ended {
            return None;
        }
        loop {
            if let Some(source) = &mut self.source {
                let item = source.next().await;
                return match item {
                    Some(Ok(item)) => Some(Ok(item)),
                    Some(Err(error)) => {
                        self.ended = true;
                        Some(Err(RegistryError::Source(error)))
                    }
                    None => {
                        self.ended = true;
                        self.complete();
                        None
                    }
                };
            }
            match self.flight.at(self.index).await {
                Arrival::Item(item) => {
                    self.index += 1;
                    return Some(Ok(*item));
                }
                Arrival::End => return None,
                Arrival::Abandoned => {
                    if let Err(error) = self.fall_back().await {
                        self.ended = true;
                        return Some(Err(error));
                    }
                }
            }
        }
    }

    /// Count the fall-back decoding, which reached the end of its source.
    fn complete(&mut self) {
        if let Some((key, kind)) = self.fallback.take() {
            let mut state = self.pool.shared().lock();
            state.complete(&key, self.handle.id(), kind);
        }
    }

    /// Open the source and skip the items already read from the copy. The
    /// decoding is counted like any other: refused when it cannot be
    /// opened, completed at its end, abandoned when dropped before.
    async fn fall_back(&mut self) -> Result<(), RegistryError<L::Error, C>> {
        let key = DecodingKey::new(
            self.handle.content().clone(),
            self.handle.source().syntax(),
            self.declarations.identity(),
        );
        let kind = self.pool.shared().lock().begin(&key, self.handle.id());
        let opened = self
            .pool
            .open(self.loader, self.handle, self.declarations.clone())
            .await;
        let mut source = match opened {
            Ok(source) => source,
            Err(error) => {
                let mut state = self.pool.shared().lock();
                state.refuse_begun(&key, self.handle.id());
                return Err(error);
            }
        };
        self.fallback = Some((key, kind));
        for _ in 0..self.index {
            match source.next().await {
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(RegistryError::Source(error)),
                None => break,
            }
        }
        self.source = Some(source);
        Ok(())
    }
}

impl<L: OntologyLoader, C: ContentKey, D: StubDeclarations> Drop for Following<'_, L, C, D> {
    fn drop(&mut self) {
        if let Some((key, _)) = self.fallback.take() {
            let mut state = self.pool.shared().lock();
            state.abandon(&key, self.handle.id());
        }
    }
}
