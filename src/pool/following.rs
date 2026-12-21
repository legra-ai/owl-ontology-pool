//! A reader that joins a load in flight.

use std::sync::Arc;

use futures_core::Stream;
use futures_util::{StreamExt, stream};
use owl_structural_model::{
    DeclarationContext, DocumentItem, OntologyHandle, OntologyLoader, PoolLoader, RegistryError,
};

use super::{
    ContentKey, ContentPool, ScopeDeclarations,
    flight::{Arrival, Flight},
    key::DecodingKey,
};

type Item<E, C> = Result<DocumentItem, RegistryError<E, C>>;

/// Reads the copy another reader is loading, waiting for each item. If
/// that copy is abandoned, it streams the rest from the source itself,
/// skipping what it has already read, without keeping a copy.
pub(super) struct Following<'p, L: OntologyLoader, C, D: DeclarationContext + 'static> {
    pool: &'p ContentPool<C, D>,
    loader: &'p L,
    handle: &'p OntologyHandle<C>,
    declarations: ScopeDeclarations<D>,
    flight: Arc<Flight>,
    index: usize,
    source: Option<L::Items<ScopeDeclarations<D>>>,
    ended: bool,
}

impl<'p, L, C, D> Following<'p, L, C, D>
where
    L: PoolLoader<ContentPool<C, D>>,
    C: ContentKey,
    D: DeclarationContext + 'static,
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
                return source.next().await.map(|item| {
                    item.map_err(|error| {
                        self.ended = true;
                        RegistryError::Source(error)
                    })
                });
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

    /// Open the source and skip the items already read from the copy.
    async fn fall_back(&mut self) -> Result<(), RegistryError<L::Error, C>> {
        let key = DecodingKey::new(
            self.handle.content().clone(),
            self.handle.source().syntax(),
            self.declarations.identity(),
        );
        self.pool.count_fallback(self.handle, &key);
        let mut source = self
            .pool
            .open(self.loader, self.handle, self.declarations.clone())
            .await?;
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
