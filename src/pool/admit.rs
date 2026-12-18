//! Admission: record a document's stub once per content and pin it.

use owl_structural_model::{
    Admission, DocumentSource, OntologyHandle, OntologyLoader, RegistryError, RegistryResult,
};

use super::{InProcessPool, PoolPin};
use crate::DocumentDigest;

impl InProcessPool {
    /// Fingerprint `source` and derive its content identity. Known content
    /// is deduplicated without reading further; new content is summarized
    /// (header and declarations) into a stub. Ontology annotations and
    /// axioms are decoded on the first read, under the declaration context the reader supplies.
    pub(super) async fn admit_source<L: OntologyLoader>(
        &self,
        loader: &L,
        source: DocumentSource,
    ) -> RegistryResult<Admission<PoolPin>, L::Error, DocumentDigest> {
        let fingerprint = loader
            .fingerprint(&source)
            .await
            .map_err(RegistryError::Source)?;
        let content = DocumentDigest::of_source(&fingerprint, &source);
        if let Some(admission) = self.admit_known(content, &source) {
            return Ok(admission);
        }
        let (header, facts) = loader
            .summarize(&source)
            .await
            .map_err(RegistryError::Source)?
            .into_parts();
        let handle = OntologyHandle::new(header.id().clone(), content, source);
        let shared = self.shared();
        let mut state = shared.lock();
        let entry = state.entry(content, header.id());
        entry.summarize(header.clone(), facts);
        let pin = PoolPin::new(handle, entry.pins(), shared);
        drop(state);
        Ok(Admission::new(pin, header))
    }

    /// Pin content the pool has already summarized.
    fn admit_known(
        &self,
        content: DocumentDigest,
        source: &DocumentSource,
    ) -> Option<Admission<PoolPin>> {
        let shared = self.shared();
        let mut state = shared.lock();
        let header = state.get(&content)?.header()?.clone();
        state.count_deduplicated();
        let entry = state.entry(content, header.id());
        let handle = OntologyHandle::new(header.id().clone(), content, source.clone());
        let pin = PoolPin::new(handle, entry.pins(), shared);
        drop(state);
        Some(Admission::new(pin, header))
    }
}
