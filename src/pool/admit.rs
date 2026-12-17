//! Admission: store a document's axioms once per content and pin them.

use owl_structural_model::{
    Admission, DocumentSource, OntologyHandle, OntologyLoader, RegistryResult,
};

use super::{InProcessPool, PoolPin, decode::Decoded, state::LoadKind};
use crate::DocumentDigest;

impl InProcessPool {
    /// Decode `source`, derive its digest, store the axioms unless that
    /// content is already resident, and pin it.
    pub(super) async fn admit_source<L: OntologyLoader>(
        &self,
        loader: &L,
        source: DocumentSource,
    ) -> RegistryResult<Admission<PoolPin>, L::Error, DocumentDigest> {
        let decoded = Decoded::open(loader, &source).await?;
        let content = decoded.content();
        let (size, took) = (decoded.size(), decoded.took());
        let (header, axioms) = decoded.into_parts();
        let handle = OntologyHandle::new(header.id().clone(), content, source);
        let shared = self.shared();
        let mut state = shared.lock();
        let resident = state
            .get(&content)
            .is_some_and(|entry| entry.axioms().is_some());
        if resident {
            state.count_deduplicated();
        } else {
            let budget = shared.budget();
            state.install(content, header.id(), axioms, size, LoadKind::Load, budget);
        }
        let entry = state.entry(content, header.id());
        if !resident {
            entry.monitor_mut().record_load(took);
        }
        let pin = PoolPin::new(handle, entry.pins(), shared);
        drop(state);
        Ok(Admission::new(pin, header))
    }
}
