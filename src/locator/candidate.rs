//! One document that may be meant.

use iri_rfc3987::Iri;
use owl_structural_model::DocumentSource;

/// A document of an ontology, with what is known about it before it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct OntologyCandidate {
    source: DocumentSource,
    version_iri: Option<Iri<String>>,
}

impl OntologyCandidate {
    /// A document, its version unknown.
    #[must_use]
    pub fn new(source: DocumentSource) -> Self {
        Self {
            source,
            version_iri: None,
        }
    }

    /// The same document, holding the version `version_iri`.
    #[must_use]
    pub fn with_version_iri(mut self, version_iri: Iri<String>) -> Self {
        self.version_iri = Some(version_iri);
        self
    }

    /// Where the document is, and its syntax.
    #[must_use]
    pub fn source(&self) -> &DocumentSource {
        &self.source
    }

    /// The version IRI, if it is known. None does not say that the document
    /// has no version IRI.
    #[must_use]
    pub fn version_iri(&self) -> Option<&Iri<String>> {
        self.version_iri.as_ref()
    }
}
