//! The declaration scope of a resolved ontology: its imports closure.

use std::collections::{HashSet, VecDeque};

use owl_structural_model::{OntologyHandle, OntologyId, RegistryError};

use super::{SessionRegistry, session::Resolved};
use crate::DocumentDigest;

impl<L> SessionRegistry<L> {
    /// The handles of `handle`'s imports closure, without `handle` itself,
    /// as this session resolved them.
    pub(super) fn import_scope<E>(
        &self,
        handle: &OntologyHandle<DocumentDigest>,
    ) -> Result<Vec<OntologyHandle<DocumentDigest>>, RegistryError<E, DocumentDigest>> {
        let session = self.session();
        let root = session
            .admitted(handle.source())
            .filter(|resolved| resolved.handle.content() == handle.content())
            .ok_or_else(|| RegistryError::NotResolved {
                ontology: Box::new(handle.id().clone()),
            })?;
        let identity = |resolved: &Resolved| -> (OntologyId, DocumentDigest) {
            (resolved.handle.id().clone(), *resolved.handle.content())
        };
        // bounded: one entry per ontology of the closure.
        let mut seen = HashSet::from([identity(&root)]);
        // bounded: one entry per ontology of the closure.
        let mut scope = Vec::new();
        // bounded: ontologies of the closure awaiting their imports.
        let mut pending = VecDeque::from([root]);
        while let Some(importer) = pending.pop_front() {
            for import in &importer.imports {
                let Some(target) = session.pinned(import) else {
                    continue;
                };
                if seen.insert(identity(&target)) {
                    scope.push(target.handle.clone());
                    pending.push_back(target);
                }
            }
        }
        Ok(scope)
    }
}
