//! [`OntologyPool`] for [`InProcessPool`].

use owl_structural_model::{
    Admission, DocumentSource, OntologyHandle, OntologyLoader, OntologyPool, RegistryResult,
    Residency,
};

use super::{InProcessPool, PoolAxioms, PoolPin};
use crate::DocumentDigest;

impl OntologyPool for InProcessPool {
    type ContentId = DocumentDigest;
    type Axioms<'p, E>
        = PoolAxioms<'p, E>
    where
        Self: 'p,
        E: 'p;
    type Pin = PoolPin;

    fn admit<L: OntologyLoader>(
        &self,
        loader: &L,
        source: DocumentSource,
    ) -> impl Future<Output = RegistryResult<Admission<Self::Pin>, L::Error, Self::ContentId>> + Send
    {
        self.admit_source(loader, source)
    }

    fn axioms<'p, L: OntologyLoader>(
        &'p self,
        loader: &'p L,
        handle: &'p OntologyHandle<Self::ContentId>,
    ) -> impl Future<Output = RegistryResult<Self::Axioms<'p, L::Error>, L::Error, Self::ContentId>> + Send
    {
        self.stream_axioms(loader, handle)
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
