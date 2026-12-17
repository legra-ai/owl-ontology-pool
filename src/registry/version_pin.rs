//! Explicit version choices for import IRIs.

use iri_rfc3987::Iri;
use owl_structural_model::ImportIri;

/// Resolve imports of `ontology` to the document declaring `version`.
///
/// An import that names the ontology IRI is located by the pinned version
/// IRI instead, so the loader is never left to choose among versions. An
/// import that names a version IRI itself is not affected.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VersionPin {
    ontology: ImportIri,
    version: ImportIri,
}

impl VersionPin {
    /// Pin imports of the ontology IRI `ontology` to the version IRI
    /// `version`.
    #[must_use]
    pub fn new(ontology: Iri<String>, version: Iri<String>) -> Self {
        Self {
            ontology: ImportIri::new(ontology),
            version: ImportIri::new(version),
        }
    }

    /// The ontology IRI whose imports are pinned.
    #[must_use]
    pub fn ontology(&self) -> &ImportIri {
        &self.ontology
    }

    /// The version IRI they resolve to.
    #[must_use]
    pub fn version(&self) -> &ImportIri {
        &self.version
    }
}
