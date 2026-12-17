//! [`OntologyRegistry`] for [`SessionRegistry`].

use owl_structural_model::{
    ContentOf, DeclarationsOf, ImportIri, OntologyHandle, OntologyLoader, OntologyPool,
    OntologyRegistry, RegistryErrorOf, Resolution,
};

use super::SessionRegistry;
use crate::InProcessPool;

impl<L: OntologyLoader> OntologyRegistry for SessionRegistry<L> {
    type Pool = InProcessPool;
    type Loader = L;

    fn pool(&self) -> &InProcessPool {
        self.in_process_pool()
    }

    fn loader(&self) -> &L {
        self.local_loader()
    }

    fn resolve(
        &self,
        root: &ImportIri,
    ) -> impl Future<Output = Result<Resolution<ContentOf<Self>>, RegistryErrorOf<Self>>> + Send
    {
        self.resolve_closure(root)
    }

    fn declarations(
        &self,
        handle: &OntologyHandle<ContentOf<Self>>,
    ) -> Result<DeclarationsOf<Self>, RegistryErrorOf<Self>> {
        let scope = self.import_scope(handle)?;
        Ok(self.in_process_pool().declarations(&scope))
    }
}
