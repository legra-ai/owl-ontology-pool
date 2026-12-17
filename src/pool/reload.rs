//! Reads: stream resident axioms, reloading evicted ones on demand.

use std::time::Instant;

use owl_structural_model::{OntologyHandle, OntologyLoader, RegistryError, RegistryResult};

use super::{ApproxBytes, InProcessPool, PoolAxioms, decode::Decoded, state::LoadKind};
use crate::DocumentDigest;

impl InProcessPool {
    /// Stream the axioms behind `handle`, reloading them through `loader`
    /// when they were evicted. One reload runs per content at a time.
    pub(super) async fn stream_axioms<'p, L: OntologyLoader>(
        &'p self,
        loader: &'p L,
        handle: &'p OntologyHandle<DocumentDigest>,
    ) -> RegistryResult<PoolAxioms<'p, L::Error>, L::Error, DocumentDigest> {
        if let Some(stream) = self.resident_stream(handle) {
            return Ok(stream);
        }
        let gate = self
            .shared()
            .lock()
            .entry(*handle.content(), handle.id())
            .gate();
        let _reloading = gate.lock().await;
        if let Some(stream) = self.resident_stream(handle) {
            return Ok(stream);
        }
        self.reload(loader, handle).await
    }

    /// A stream over the resident axioms, if they are resident.
    fn resident_stream<E>(
        &self,
        handle: &OntologyHandle<DocumentDigest>,
    ) -> Option<PoolAxioms<'_, E>> {
        let mut state = self.shared().lock();
        let entry = state.entry(*handle.content(), handle.id());
        let axioms = entry.axioms()?.clone();
        let stream = PoolAxioms::new(axioms, entry.streams());
        let budget = self.shared().budget();
        state.enforce(budget, ApproxBytes::ZERO);
        Some(stream)
    }

    async fn reload<'p, L: OntologyLoader>(
        &'p self,
        loader: &'p L,
        handle: &'p OntologyHandle<DocumentDigest>,
    ) -> RegistryResult<PoolAxioms<'p, L::Error>, L::Error, DocumentDigest> {
        let expected = *handle.content();
        let decoded = Decoded::open(loader, handle.source()).await?;
        if decoded.content() != expected {
            return Err(RegistryError::ContentChanged {
                source_doc: Box::new(handle.source().clone()),
                expected,
                found: decoded.content(),
            });
        }
        let (size, took) = (decoded.size(), decoded.took());
        let id = decoded.header().id().clone();
        let (_, axioms) = decoded.into_parts();
        let shared = self.shared();
        let mut state = shared.lock();
        let thrash = state
            .entry(expected, &id)
            .monitor_mut()
            .record_reload(Instant::now(), took);
        state.install(
            expected,
            &id,
            axioms,
            size,
            LoadKind::Reload,
            shared.budget(),
        );
        let entry = state.entry(expected, &id);
        let stream = entry
            .axioms()
            .map(|axioms| PoolAxioms::new(axioms.clone(), entry.streams()));
        drop(state);
        if let Some(report) = thrash {
            return Err(report.raise(handle.id(), expected));
        }
        Ok(stream.expect("axioms installed under the same lock are resident"))
    }
}
