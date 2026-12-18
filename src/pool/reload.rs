//! Reads: stream a resident body, or decode it as the consumer pulls.

use std::{sync::Arc, time::Instant};

use owl_structural_model::{OntologyHandle, OntologyLoader, RegistryError, RegistryResult};

use super::{
    ApproxBytes, InProcessPool, PoolItems, ScopeDeclarations, filling::Filling, flight::Flight,
    following::Following, key::DecodingKey, state::LoadKind,
};
use crate::DocumentDigest;

/// How a read joins the decoding under its key.
enum Join<'p, E> {
    /// The resident copy.
    Resident(PoolItems<'p, E>),
    /// A load in flight: read its copy.
    Follow(Arc<Flight>),
    /// Decode from the source; fill `Some` shared copy, or stream through.
    Lead(LoadKind, Option<Arc<Flight>>),
}

impl InProcessPool {
    /// Stream the body behind `handle` (its ontology annotations, then its
    /// axioms) decoded under `declarations`: the
    /// resident copy under that key, the copy a concurrent reader is
    /// loading, or a fresh decoding through `loader`. One key has at most
    /// one copy in memory at any time.
    pub(super) async fn stream_items<'p, L: OntologyLoader>(
        &'p self,
        loader: &'p L,
        handle: &'p OntologyHandle<DocumentDigest>,
        declarations: ScopeDeclarations,
    ) -> RegistryResult<PoolItems<'p, L::Error>, L::Error, DocumentDigest> {
        let key = DecodingKey::new(
            *handle.content(),
            handle.source().syntax(),
            declarations.identity(),
        );
        let started = Instant::now();
        let (kind, flight) = match self.join(handle, key)? {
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
                        .decoding(key, handle.id())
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

    /// Verify the source's bytes, then open it under `declarations`.
    pub(super) async fn open<L: OntologyLoader>(
        &self,
        loader: &L,
        handle: &OntologyHandle<DocumentDigest>,
        declarations: ScopeDeclarations,
    ) -> RegistryResult<L::Items<ScopeDeclarations>, L::Error, DocumentDigest> {
        Self::verify(loader, handle).await?;
        let (_, items) = loader
            .open(handle.source(), declarations)
            .await
            .map_err(RegistryError::Source)?
            .into_parts();
        Ok(items)
    }

    /// Decide, under one lock, how this read joins `key`. A leader counts
    /// the decoding: the first of a key is a load, every later one
    /// (resident-to-be or streamed through) a reload watched for thrashing,
    /// judged against the last measured load time.
    fn join<E>(
        &self,
        handle: &OntologyHandle<DocumentDigest>,
        key: DecodingKey,
    ) -> RegistryResult<Join<'_, E>, E, DocumentDigest> {
        let mut state = self.shared().lock();
        let decoding = state.decoding(key, handle.id());
        if let Some(items) = decoding.items() {
            let stream = PoolItems::resident(Arc::clone(items), decoding.streams());
            let budget = self.shared().budget();
            state.enforce(budget, ApproxBytes::ZERO);
            return Ok(Join::Resident(stream));
        }
        if let Some(flight) = decoding.flight() {
            return Ok(Join::Follow(Arc::clone(flight)));
        }
        let flight = (!decoding.is_oversized()).then(|| Arc::new(Flight::default()));
        decoding.set_flight(flight.clone());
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
        if let Some(report) = thrash {
            state.decoding(key, handle.id()).set_flight(None);
            drop(state);
            return Err(report.raise(handle.id(), key.content));
        }
        Ok(Join::Lead(kind, flight))
    }

    /// Count a follower's fall-back decoding as a reload.
    pub(super) fn count_fallback(&self, handle: &OntologyHandle<DocumentDigest>, key: DecodingKey) {
        self.shared()
            .lock()
            .count(key, handle.id(), LoadKind::Reload);
    }

    /// Fail with [`RegistryError::ContentChanged`] before decoding if the
    /// source's bytes are no longer the stub's.
    async fn verify<L: OntologyLoader>(
        loader: &L,
        handle: &OntologyHandle<DocumentDigest>,
    ) -> RegistryResult<(), L::Error, DocumentDigest> {
        let source = handle.source();
        let fingerprint = loader
            .fingerprint(source)
            .await
            .map_err(RegistryError::Source)?;
        let found = DocumentDigest::of_source(&fingerprint, source);
        if found == *handle.content() {
            return Ok(());
        }
        Err(RegistryError::ContentChanged {
            source_doc: Box::new(source.clone()),
            expected: *handle.content(),
            found,
        })
    }
}
