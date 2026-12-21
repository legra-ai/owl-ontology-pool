//! [`OntologyPool`] for [`ContentPool`].

use std::sync::Arc;

use owl_structural_model::{
    Admission, DeclarationContext, DocumentSource, OntologyHandle, OntologyPool, PoolLoader,
    RegistryError, RegistryResult, Residency,
};

use super::{
    ContentKey, ContentPool, ContextIdentity, PoolItems, PoolPin, ScopeDeclarations, entry::Entry,
};

impl<C: ContentKey, D: DeclarationContext + 'static> OntologyPool for ContentPool<C, D> {
    type ContentId = C;
    type StubDeclarations = D;
    type Declarations = ScopeDeclarations<D>;
    type Items<'p, E>
        = PoolItems<'p, E, C>
    where
        Self: 'p,
        E: 'p;
    type Pin = PoolPin<C, D>;

    fn admit<L: PoolLoader<Self>>(
        &self,
        loader: &L,
        source: DocumentSource,
    ) -> impl Future<Output = RegistryResult<Admission<Self::Pin>, L::Error, C>> + Send {
        self.admit_source(loader, source)
    }

    /// Answered from the stubs, which hold each document's declarations:
    /// no storage work, and the loader is not consulted.
    async fn declarations<'p, L: PoolLoader<Self>>(
        &'p self,
        _: &'p L,
        scope: &'p [OntologyHandle<C>],
    ) -> RegistryResult<ScopeDeclarations<D>, L::Error, C> {
        self.scope_declarations(scope)
    }

    fn items<'p, L: PoolLoader<Self>>(
        &'p self,
        loader: &'p L,
        handle: &'p OntologyHandle<C>,
        declarations: ScopeDeclarations<D>,
    ) -> impl Future<Output = RegistryResult<Self::Items<'p, L::Error>, L::Error, C>> + Send {
        self.stream_items(loader, handle, declarations)
    }

    fn residency(&self, handle: &OntologyHandle<C>) -> Residency {
        let resident = self
            .shared()
            .lock()
            .get(handle.content())
            .is_some_and(Entry::is_resident);
        if resident {
            Residency::Resident
        } else {
            Residency::Evicted
        }
    }

    fn pin(&self, handle: &OntologyHandle<C>) -> Self::Pin {
        let shared = self.shared();
        let mut state = shared.lock();
        let entry = state.entry(handle.content(), handle.id());
        PoolPin::new(handle.clone(), entry.pins(), shared)
    }
}

impl<C: ContentKey, D> ContentPool<C, D> {
    /// The context over the stubs of `scope`, or
    /// [`RegistryError::NotAdmitted`] for a handle whose document this pool
    /// never summarized.
    fn scope_declarations<E>(
        &self,
        scope: &[OntologyHandle<C>],
    ) -> RegistryResult<ScopeDeclarations<D>, E, C> {
        let state = self.shared().lock();
        // bounded: one shared reference per ontology of the caller's scope.
        let members = scope
            .iter()
            .map(|handle| {
                state
                    .get(handle.content())
                    .and_then(Entry::declarations)
                    .map(Arc::clone)
                    .ok_or_else(|| RegistryError::NotAdmitted {
                        ontology: Box::new(handle.id().clone()),
                        content: handle.content().clone(),
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        drop(state);
        let identity = ContextIdentity::of(scope.iter().map(OntologyHandle::content));
        Ok(ScopeDeclarations::new(members, identity))
    }
}
