//! Reads: stream a resident body, or decode it as the consumer pulls.

use std::{sync::Arc, time::Instant};

use owl_structural_model::{
    ApproxBytes, DeclarationContext, OntologyHandle, PoolLoader, RegistryError, RegistryResult,
};

use super::{
    ContentKey, ContentPool, PoolItems, ScopeDeclarations, filling::Filling, flight::Flight,
    following::Following, key::DecodingKey, state::LoadKind, thrash::MemoryAtDetection,
};

/// How a read joins the decoding under its key.
enum Join<'p, E, C> {
    /// The resident copy.
    Resident(PoolItems<'p, E, C>),
    /// A load in flight: read its copy.
    Follow(Arc<Flight>),
    /// Decode from the source; fill `Some` shared copy, or stream through.
    Lead(LoadKind, Option<Arc<Flight>>),
}

impl<C: ContentKey, D: DeclarationContext + 'static> ContentPool<C, D> {
    /// Stream the body behind `handle` (its ontology annotations and its
    /// axioms) decoded under `declarations`: the resident copy under that
    /// key, the copy a concurrent reader is loading, or a fresh decoding
    /// through `loader`. One key has at most one copy in memory at any
    /// time.
    pub(super) async fn stream_items<'p, L: PoolLoader<Self>>(
        &'p self,
        loader: &'p L,
        handle: &'p OntologyHandle<C>,
        declarations: ScopeDeclarations<D>,
    ) -> RegistryResult<PoolItems<'p, L::Error, C>, L::Error, C> {
        let key = DecodingKey::new(
            handle.content().clone(),
            handle.source().syntax(),
            declarations.identity(),
        );
        let started = Instant::now();
        let (kind, flight) = match self.join(handle, &key)? {
            Join::Resident(stream) => return Ok(stream),
            Join::Follow(flight) => {
                let reader = Following::new(self, loader, handle, declarations, flight);
                return Ok(PoolItems::decoding(reader.into_stream()));
            }
            Join::Lead(kind, flight) => (kind, flight),
        };
        let opened = self.open(loader, handle, declarations).await;
        let items = match opened {
            Ok(items) => items,
            Err(error) => {
                if let Some(flight) = flight {
                    flight.abandon();
                    self.shared()
                        .lock()
                        .decoding(&key, handle.id())
                        .set_flight(None);
                }
                return Err(error);
            }
        };
        let shared = Arc::clone(self.shared());
        let id = handle.id().clone();
        let filling = Filling::new(items, shared, (key, id), (kind, flight), started);
        Ok(PoolItems::decoding(filling))
    }

    /// Verify the source's content, then open it under `declarations`.
    pub(super) async fn open<L: PoolLoader<Self>>(
        &self,
        loader: &L,
        handle: &OntologyHandle<C>,
        declarations: ScopeDeclarations<D>,
    ) -> RegistryResult<L::Items<ScopeDeclarations<D>>, L::Error, C> {
        Self::verify(loader, handle).await?;
        let (_, items) = loader
            .open(handle.source(), declarations)
            .await
            .map_err(RegistryError::Source)?
            .into_parts();
        Ok(items)
    }

    /// Fail with [`RegistryError::ContentChanged`] before decoding if the
    /// source's content is no longer the stub's.
    async fn verify<L: PoolLoader<Self>>(
        loader: &L,
        handle: &OntologyHandle<C>,
    ) -> RegistryResult<(), L::Error, C> {
        let source = handle.source();
        let fingerprint = loader
            .fingerprint(source)
            .await
            .map_err(RegistryError::Source)?;
        let found = L::content_id(&fingerprint, source);
        if found == *handle.content() {
            return Ok(());
        }
        Err(RegistryError::ContentChanged {
            source_doc: Box::new(source.clone()),
            expected: Box::new(handle.content().clone()),
            found: Box::new(found),
        })
    }
}

impl<C: ContentKey, D> ContentPool<C, D> {
    /// Decide, under one lock, how this read joins `key`. A leader counts
    /// the decoding: the first of a key is a load, every later one
    /// (resident-to-be or streamed through) a reload watched for thrashing,
    /// judged against the last measured load time.
    fn join<E>(
        &self,
        handle: &OntologyHandle<C>,
        key: &DecodingKey<C>,
    ) -> RegistryResult<Join<'_, E, C>, E, C> {
        let budget = self.shared().budget();
        let mut state = self.shared().lock();
        let decoding = state.decoding(key, handle.id());
        if let Some(items) = decoding.items() {
            let stream = PoolItems::resident(Arc::clone(items), decoding.streams());
            state.enforce(budget, ApproxBytes::ZERO);
            return Ok(Join::Resident(stream));
        }
        if let Some(flight) = decoding.flight() {
            return Ok(Join::Follow(Arc::clone(flight)));
        }
        let flight = (!decoding.is_oversized()).then(|| Arc::new(Flight::default()));
        decoding.set_flight(flight.clone());
        let size = decoding.measured_size();
        let (kind, thrash) = if decoding.loads() == 0 {
            (LoadKind::Load, None)
        } else {
            let monitor = decoding.monitor_mut();
            let took = monitor.load_time();
            (
                LoadKind::Reload,
                monitor.record_reload(Instant::now(), took),
            )
        };
        state.count(key, handle.id(), kind);
        if let Some(thrash) = thrash {
            state.decoding(key, handle.id()).set_flight(None);
            let memory = MemoryAtDetection {
                budget,
                size,
                resident: state.resident(),
            };
            drop(state);
            return Err(thrash.raise(handle.id(), key.content.clone(), memory));
        }
        Ok(Join::Lead(kind, flight))
    }

    /// Count a follower's fall-back decoding as a reload.
    pub(super) fn count_fallback(&self, handle: &OntologyHandle<C>, key: &DecodingKey<C>) {
        self.shared()
            .lock()
            .count(key, handle.id(), LoadKind::Reload);
    }
}
