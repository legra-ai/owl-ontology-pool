//! Reads: stream resident axioms, loading them on demand.

use std::time::Instant;

use owl_structural_model::{OntologyHandle, OntologyLoader, RegistryResult};

use super::{
    ApproxBytes, InProcessPool, PoolAxioms,
    declarations::{ScopeDeclarations, ScopeSignature},
    decode::Decoded,
    state::LoadKind,
};
use crate::DocumentDigest;

impl InProcessPool {
    /// Stream the axioms behind `handle`, decoding them through `loader`
    /// under `declarations` when they are not resident under that scope.
    /// One load runs per content at a time.
    pub(super) async fn stream_axioms<'p, L: OntologyLoader>(
        &'p self,
        loader: &'p L,
        handle: &'p OntologyHandle<DocumentDigest>,
        declarations: ScopeDeclarations,
    ) -> RegistryResult<PoolAxioms<'p, L::Error>, L::Error, DocumentDigest> {
        let scope = declarations.signature();
        if let Some(stream) = self.resident_stream(handle, scope) {
            return Ok(stream);
        }
        let gate = self
            .shared()
            .lock()
            .entry(*handle.content(), handle.id())
            .gate();
        let _loading = gate.lock().await;
        if let Some(stream) = self.resident_stream(handle, scope) {
            return Ok(stream);
        }
        self.load(loader, handle, declarations).await
    }

    /// A stream over the resident axioms, if they are resident under
    /// `scope`.
    fn resident_stream<E>(
        &self,
        handle: &OntologyHandle<DocumentDigest>,
        scope: ScopeSignature,
    ) -> Option<PoolAxioms<'_, E>> {
        let mut state = self.shared().lock();
        let entry = state.entry(*handle.content(), handle.id());
        let axioms = entry.axioms_under(scope)?.clone();
        let stream = PoolAxioms::new(axioms, entry.streams());
        let budget = self.shared().budget();
        state.enforce(budget, ApproxBytes::ZERO);
        Some(stream)
    }

    /// Decode and install; the first decode of a content is a load, every
    /// later one a reload watched for thrashing.
    async fn load<'p, L: OntologyLoader>(
        &'p self,
        loader: &'p L,
        handle: &'p OntologyHandle<DocumentDigest>,
        declarations: ScopeDeclarations,
    ) -> RegistryResult<PoolAxioms<'p, L::Error>, L::Error, DocumentDigest> {
        let content = *handle.content();
        let id = handle.id();
        let decoded = Decoded::load(loader, handle, declarations).await?;
        let took = decoded.took();
        let shared = self.shared();
        let mut state = shared.lock();
        let entry = state.entry(content, id);
        let (kind, thrash) = if entry.loads() == 0 {
            (LoadKind::Load, None)
        } else {
            let thrash = entry.monitor_mut().record_reload(Instant::now(), took);
            (LoadKind::Reload, thrash)
        };
        if kind == LoadKind::Load {
            entry.monitor_mut().record_load(took);
        }
        state.install(content, id, decoded, kind, shared.budget());
        let entry = state.entry(content, id);
        let stream = entry
            .axioms()
            .map(|axioms| PoolAxioms::new(axioms.clone(), entry.streams()));
        drop(state);
        if let Some(report) = thrash {
            return Err(report.raise(id, content));
        }
        Ok(stream.expect("axioms installed under the same lock are resident"))
    }
}
