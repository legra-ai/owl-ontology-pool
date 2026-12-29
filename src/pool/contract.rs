//! [`OntologyPool`] for [`ContentPool`].

use std::sync::Arc;

use owl_structural_model::{
    Admission, DocumentSource, OntologyHandle, OntologyPool, PoolLoader, RegistryError,
    RegistryResult, Residency,
};

use super::{
    ContentKey, ContentPool, ContextIdentity, PoolItems, PoolPin, ScopeDeclarations,
    StubDeclarations, entry::Entry,
};

impl<C: ContentKey, D: StubDeclarations> OntologyPool for ContentPool<C, D> {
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

    /// Built from what the stubs keep, or through the loader, as `D`
    /// says ([`StubDeclarations`]).
    ///
    /// Stubs that hold each document's declarations answer at once: no
    /// storage work, and the loader is not consulted. For
    /// [`LoaderDeclarations`](super::LoaderDeclarations) the pool asks the
    /// loader for each document of the scope: it fingerprints the source,
    /// fails with [`RegistryError::ContentChanged`] when the content is no
    /// longer the stub's, and takes the document's lookup from
    /// [`OntologyLoader::declarations`](owl_structural_model::OntologyLoader::declarations).
    /// No body is decoded either way.
    async fn declarations<'p, L: PoolLoader<Self>>(
        &'p self,
        loader: &'p L,
        scope: &'p [OntologyHandle<C>],
    ) -> RegistryResult<ScopeDeclarations<D>, L::Error, C> {
        let (stubs, identity) = self.scope_stubs(scope)?;
        // bounded: one lookup per ontology of the caller's scope.
        let mut members = Vec::with_capacity(stubs.len());
        for (stub, handle) in stubs.iter().zip(scope) {
            if D::THROUGH_LOADER {
                Self::verify(loader, handle).await?;
            }
            let lookup = D::lookup(stub, loader, handle.source())
                .await
                .map_err(RegistryError::Source)?;
            members.push(lookup);
        }
        Ok(ScopeDeclarations::new(
            members,
            identity,
            self.shared().mark(),
        ))
    }

    /// Reads the ontology behind `handle`. It does not report what its format
    /// passed over: [`admit`](OntologyPool::admit) and the resolution did.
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
    /// What the stubs of `scope` keep, in scope order, and the identity of
    /// the scope; or [`RegistryError::NotAdmitted`] for a handle whose
    /// document this pool never summarized.
    fn scope_stubs<E>(
        &self,
        scope: &[OntologyHandle<C>],
    ) -> RegistryResult<(Vec<Arc<D>>, ContextIdentity), E, C> {
        let mut state = self.shared().lock();
        // bounded: one shared reference and one number per ontology of the
        // caller's scope.
        let (stubs, serials) = scope
            .iter()
            .map(|handle| {
                state
                    .get(handle.content())
                    .and_then(|entry| Some((Arc::clone(entry.declarations()?), entry.serial())))
                    .ok_or_else(|| RegistryError::NotAdmitted {
                        ontology: Box::new(handle.id().clone()),
                        content: handle.content().clone(),
                    })
            })
            .collect::<Result<(Vec<_>, Vec<_>), _>>()?;
        let identity = state.scope_identity(serials);
        Ok((stubs, identity))
    }
}
