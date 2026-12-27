//! One ontology document of a project.

use std::path::Path;

use owl_structural_model::{DocumentSource, OntologyId};

/// An ontology found by a scan: which ontology it is, and in which file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredOntology {
    path: Box<Path>,
    id: OntologyId,
    source: DocumentSource,
}

impl RegisteredOntology {
    pub(super) fn new(path: &Path, id: OntologyId, source: DocumentSource) -> Self {
        Self {
            path: path.into(),
            id,
            source,
        }
    }

    /// The file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The ontology IRI and version IRI it declares.
    #[must_use]
    pub fn id(&self) -> &OntologyId {
        &self.id
    }

    /// The file and its syntax, as an
    /// [`OntologyLoader`](owl_structural_model::OntologyLoader) opens it.
    #[must_use]
    pub fn source(&self) -> &DocumentSource {
        &self.source
    }
}
