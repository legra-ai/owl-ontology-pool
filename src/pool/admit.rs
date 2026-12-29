//! Admission: record a document's stub once per content and pin it.

use owl_structural_model::{
    Admission, DocumentSource, OntologyHandle, PoolLoader, RegistryError, RegistryResult,
};

use super::{ContentKey, ContentPool, PoolPin, StubDeclarations};

impl<C: ContentKey, D: StubDeclarations> ContentPool<C, D> {
    /// Fingerprint `source` and derive its content identity. Known content
    /// is deduplicated without reading further; new content is summarized
    /// (header and declarations) into a stub. Ontology annotations and
    /// axioms are decoded on the first read, under the declaration context
    /// the reader supplies.
    pub(super) async fn admit_source<L: PoolLoader<Self>>(
        &self,
        loader: &L,
        source: DocumentSource,
    ) -> RegistryResult<Admission<PoolPin<C, D>>, L::Error, C> {
        let fingerprint = loader
            .fingerprint(&source)
            .await
            .map_err(RegistryError::Source)?;
        let content = L::content_id(&fingerprint, &source);
        if let Some(admission) = self.admit_known(&content, &source) {
            return Ok(admission);
        }
        let (header, declarations, passed_over) = loader
            .summarize(&source)
            .await
            .map_err(RegistryError::Source)?
            .split();
        let handle = OntologyHandle::new(header.id().clone(), content, source);
        let shared = self.shared();
        let mut state = shared.lock();
        let entry = state.entry(handle.content(), header.id());
        entry.summarize(
            header.clone(),
            L::stub_declarations(declarations),
            passed_over,
        );
        let pin = PoolPin::new(handle, entry.pins(), shared);
        drop(state);
        Ok(Admission::new(pin, header).with_passed_over(passed_over))
    }

    /// Pin content the pool has already summarized.
    fn admit_known(
        &self,
        content: &C,
        source: &DocumentSource,
    ) -> Option<Admission<PoolPin<C, D>>> {
        let shared = self.shared();
        let mut state = shared.lock();
        let known = state.get(content)?;
        let (header, passed_over) = (known.header()?.clone(), known.passed_over());
        state.count_deduplicated();
        let entry = state.entry(content, header.id());
        let handle = OntologyHandle::new(header.id().clone(), content.clone(), source.clone());
        let pin = PoolPin::new(handle, entry.pins(), shared);
        drop(state);
        Some(Admission::new(pin, header).with_passed_over(passed_over))
    }
}
