//! Resolving one root's imports closure.

use std::collections::{HashSet, VecDeque};

use owl_structural_model::{
    ImportGraphBuilder, ImportIri, OntologyHandle, OntologyId, OntologyLoader, OntologyPin,
    OntologyPool, RegistryError, RegistryResult, Resolution,
};

use super::{SessionRegistry, session::Resolved};
use crate::DocumentDigest;

type Outcome<T, L> = RegistryResult<T, <L as OntologyLoader>::Error, DocumentDigest>;

impl<L: OntologyLoader> SessionRegistry<L> {
    /// Breadth-first from the root: resolve and admit every import once,
    /// record each edge, then condense.
    pub(super) async fn resolve_closure(
        &self,
        root: &ImportIri,
    ) -> Outcome<Resolution<DocumentDigest>, L> {
        let root = self.resolve_import(None, root).await?;
        let mut builder = ImportGraphBuilder::new(&root.handle);
        // bounded: one entry per ontology of the closure.
        let mut seen = HashSet::from([Self::identity(&root.handle)]);
        // bounded: ontologies of the closure awaiting their imports.
        let mut pending = VecDeque::from([root]);
        while let Some(importer) = pending.pop_front() {
            for import in &importer.imports {
                let target = self.resolve_import(Some(&importer.handle), import).await?;
                builder.add_import(&importer.handle, &target.handle)?;
                if seen.insert(Self::identity(&target.handle)) {
                    pending.push_back(target);
                }
            }
        }
        Ok(builder.build())
    }

    fn identity(handle: &OntologyHandle<DocumentDigest>) -> (OntologyId, DocumentDigest) {
        (handle.id().clone(), *handle.content())
    }

    /// The pinned document for `import`, located and admitted on first use.
    async fn resolve_import(
        &self,
        importer: Option<&OntologyHandle<DocumentDigest>>,
        import: &ImportIri,
    ) -> Outcome<Resolved, L> {
        let effective = {
            let session = self.session();
            if let Some(resolved) = session.pinned(import) {
                return Ok(resolved);
            }
            session.effective(import).clone()
        };
        let source = self
            .local_loader()
            .locate(&effective)
            .await
            .map_err(RegistryError::Source)?
            .ok_or_else(|| match importer {
                None => RegistryError::RootNotFound {
                    root: Box::new(import.clone()),
                },
                Some(importer) => RegistryError::ImportNotFound {
                    importer: Box::new(importer.id().clone()),
                    import: Box::new(import.clone()),
                },
            })?;
        let admitted = self.session().admitted(&source);
        let resolved = match admitted {
            Some(resolved) => resolved,
            None => {
                let admission = self
                    .in_process_pool()
                    .admit(self.local_loader(), source)
                    .await?;
                let (pin, header) = admission.into_parts();
                let handle = pin.handle().clone();
                pin.release().await.map_err(RegistryError::pool)?;
                Resolved {
                    handle,
                    imports: header.imports().cloned().collect(),
                }
            }
        };
        self.session().pin(import.clone(), &resolved);
        Ok(resolved)
    }
}
