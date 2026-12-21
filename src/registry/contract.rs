//! [`OntologyRegistry`] for [`SessionRegistry`].

use owl_structural_model::{
    ContentOf, DeclarationsOf, ImportIri, OntologyHandle, OntologyPool, OntologyRegistry,
    PoolLoader, RegistryErrorOf, Resolution,
};

use super::SessionRegistry;

impl<L: PoolLoader<P>, P: OntologyPool> OntologyRegistry for SessionRegistry<L, P> {
    type Pool = P;
    type Loader = L;

    fn pool(&self) -> &P {
        self.shared_pool()
    }

    fn loader(&self) -> &L {
        self.own_loader()
    }

    fn resolve(
        &self,
        root: &ImportIri,
    ) -> impl Future<Output = Result<Resolution<ContentOf<Self>>, RegistryErrorOf<Self>>> + Send
    {
        self.resolve_closure(root)
    }

    async fn declarations(
        &self,
        handle: &OntologyHandle<ContentOf<Self>>,
    ) -> Result<DeclarationsOf<Self>, RegistryErrorOf<Self>> {
        let scope = self.import_scope(handle)?;
        self.shared_pool()
            .declarations(self.own_loader(), &scope)
            .await
    }
}
