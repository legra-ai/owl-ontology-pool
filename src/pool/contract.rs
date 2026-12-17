//! [`OntologyPool`] for [`InProcessPool`].

use owl_structural_model::{
    Admission, DocumentSource, OntologyHandle, OntologyLoader, OntologyPool, RegistryResult,
    Residency,
};

use super::{InProcessPool, PoolAxioms, PoolPin, ScopeDeclarations};
use crate::DocumentDigest;

impl OntologyPool for InProcessPool {
    type ContentId = DocumentDigest;
    type Axioms<'p, E>
        = PoolAxioms<'p, E>
    where
        Self: 'p,
        E: 'p;
    type Pin = PoolPin;
    type Declarations = ScopeDeclarations;

    fn admit<L: OntologyLoader>(
        &self,
        loader: &L,
        source: DocumentSource,
    ) -> impl Future<Output = RegistryResult<Admission<Self::Pin>, L::Error, Self::ContentId>> + Send
    {
        self.admit_source(loader, source)
    }

    fn declarations<'h>(
        &self,
        scope: impl IntoIterator<Item = &'h OntologyHandle<Self::ContentId>>,
    ) -> ScopeDeclarations {
        let state = self.shared().lock();
        // bounded: one entry per ontology of the caller's scope.
        let facts = scope
            .into_iter()
            .filter_map(|handle| {
                let content = *handle.content();
                state
                    .get(&content)
                    .map(|entry| (content, std::sync::Arc::clone(entry.facts())))
            })
            .collect();
        drop(state);
        ScopeDeclarations::new(facts)
    }

    fn axioms<'p, L: OntologyLoader>(
        &'p self,
        loader: &'p L,
        handle: &'p OntologyHandle<Self::ContentId>,
        declarations: ScopeDeclarations,
    ) -> impl Future<Output = RegistryResult<Self::Axioms<'p, L::Error>, L::Error, Self::ContentId>> + Send
    {
        self.stream_axioms(loader, handle, declarations)
    }

    fn residency(&self, handle: &OntologyHandle<Self::ContentId>) -> Residency {
        let resident = self
            .shared()
            .lock()
            .get(handle.content())
            .is_some_and(|entry| entry.axioms().is_some());
        if resident {
            Residency::Resident
        } else {
            Residency::Evicted
        }
    }

    fn pin(&self, handle: &OntologyHandle<Self::ContentId>) -> Self::Pin {
        let shared = self.shared();
        let mut state = shared.lock();
        let entry = state.entry(*handle.content(), handle.id());
        PoolPin::new(handle.clone(), entry.pins(), shared)
    }
}
