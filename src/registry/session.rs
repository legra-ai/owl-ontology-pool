//! What one registry has resolved so far.

use std::collections::HashMap;

use owl_structural_model::{DocumentSource, ImportIri, OntologyHandle, PassedOver};

use super::VersionPin;

/// A resolved document: its handle, the imports its header declares, and what
/// was not read of it.
#[derive(Debug, Clone)]
pub(super) struct Resolved<C> {
    pub(super) handle: OntologyHandle<C>,
    pub(super) imports: Vec<ImportIri>,
    pub(super) passed_over: PassedOver,
}

/// The registry's pins: requested versions, and every import IRI already
/// resolved, which keeps resolving to the same document for the session.
#[derive(Debug)]
pub(super) struct Session<C> {
    // bounded: one entry per requested pin.
    requested: HashMap<ImportIri, ImportIri>,
    // bounded: one entry per import IRI of the closures resolved.
    pinned: HashMap<ImportIri, Resolved<C>>,
    // bounded: one entry per document of the closures resolved.
    by_source: HashMap<DocumentSource, Resolved<C>>,
}

impl<C: Clone> Session<C> {
    pub(super) fn with_pins(pins: impl IntoIterator<Item = VersionPin>) -> Self {
        Self {
            requested: pins
                .into_iter()
                .map(|pin| (pin.ontology().clone(), pin.version().clone()))
                .collect(),
            pinned: HashMap::new(),
            by_source: HashMap::new(),
        }
    }

    /// The document `import` already resolved to in this session.
    pub(super) fn pinned(&self, import: &ImportIri) -> Option<Resolved<C>> {
        self.pinned.get(import).cloned()
    }

    /// The IRI to locate for `import`: its requested version, or itself.
    pub(super) fn effective<'a>(&'a self, import: &'a ImportIri) -> &'a ImportIri {
        self.requested.get(import).unwrap_or(import)
    }

    /// A document already admitted from `source`.
    pub(super) fn admitted(&self, source: &DocumentSource) -> Option<Resolved<C>> {
        self.by_source.get(source).cloned()
    }

    /// Pin `import` to `resolved` for the rest of the session.
    pub(super) fn pin(&mut self, import: ImportIri, resolved: &Resolved<C>) {
        self.by_source
            .entry(resolved.handle.source().clone())
            .or_insert_with(|| resolved.clone());
        self.pinned
            .entry(import)
            .or_insert_with(|| resolved.clone());
    }
}
