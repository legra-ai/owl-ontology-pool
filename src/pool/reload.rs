//! Reads: stream resident axioms, or decode them as the consumer pulls.

use std::time::Instant;

use owl_structural_model::{OntologyHandle, OntologyLoader, RegistryError, RegistryResult};

use super::{
    ApproxBytes, InProcessPool, PoolAxioms, ScopeDeclarations, filling::Filling, key::DecodingKey,
    state::LoadKind,
};
use crate::DocumentDigest;

impl InProcessPool {
    /// Stream the axioms behind `handle` decoded under `declarations`: the
    /// resident copy under that key, or a fresh decoding through `loader`.
    pub(super) async fn stream_axioms<'p, L: OntologyLoader>(
        &'p self,
        loader: &'p L,
        handle: &'p OntologyHandle<DocumentDigest>,
        declarations: ScopeDeclarations,
    ) -> RegistryResult<PoolAxioms<'p, L::Error>, L::Error, DocumentDigest> {
        let key = DecodingKey::new(
            *handle.content(),
            handle.source().syntax(),
            declarations.identity(),
        );
        if let Some(stream) = self.resident_stream(handle, key) {
            return Ok(stream);
        }
        let started = Instant::now();
        Self::verify(loader, handle).await?;
        let (kind, keep) = self.start_decoding(handle, key)?;
        let (_, axioms) = loader
            .open(handle.source(), declarations)
            .await
            .map_err(RegistryError::Source)?
            .into_parts();
        let shared = std::sync::Arc::clone(self.shared());
        let id = handle.id().clone();
        let filling = Filling::new(axioms, shared, (key, id), kind, keep, started);
        Ok(PoolAxioms::decoding(filling))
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

    /// Count the decoding: the first of a key is a load, every later one
    /// (resident-to-be or streamed through) a reload watched for thrashing,
    /// judged against the last measured load time. Also tells whether a
    /// copy may be kept.
    fn start_decoding<E>(
        &self,
        handle: &OntologyHandle<DocumentDigest>,
        key: DecodingKey,
    ) -> RegistryResult<(LoadKind, bool), E, DocumentDigest> {
        let mut state = self.shared().lock();
        let decoding = state.decoding(key, handle.id());
        let keep = !decoding.is_oversized();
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
        drop(state);
        match thrash {
            Some(report) => Err(report.raise(handle.id(), key.content)),
            None => Ok((kind, keep)),
        }
    }

    /// A stream over the resident copy under `key`, if there is one.
    fn resident_stream<E>(
        &self,
        handle: &OntologyHandle<DocumentDigest>,
        key: DecodingKey,
    ) -> Option<PoolAxioms<'_, E>> {
        let mut state = self.shared().lock();
        let decoding = state.decoding(key, handle.id());
        let axioms = decoding.axioms()?.clone();
        let stream = PoolAxioms::resident(axioms, decoding.streams());
        let budget = self.shared().budget();
        state.enforce(budget, ApproxBytes::ZERO);
        Some(stream)
    }
}
