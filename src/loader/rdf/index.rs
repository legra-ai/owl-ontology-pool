//! The quad index of one RDF document's default graph.

use owl_rdf_mapping::index::{GraphScope, MemoryQuadIndex, MemoryQuadIndexWriter};
use owl_structural_model::{DeclarationFacts, DocumentLocation};
use rdf_structural_model::{GraphName, Quad, Triple};

use super::declarations::DeclarationCollector;
use crate::LoaderError;

/// Builds a document's index and collects its declarations in one pass.
pub(super) struct DocumentIndexWriter<'a> {
    writer: MemoryQuadIndexWriter,
    declarations: DeclarationCollector,
    location: &'a DocumentLocation,
}

impl<'a> DocumentIndexWriter<'a> {
    pub(super) fn new(location: &'a DocumentLocation) -> Self {
        Self {
            writer: MemoryQuadIndexWriter::new(GraphScope::PerGraph),
            declarations: DeclarationCollector::default(),
            location,
        }
    }

    /// Add a default-graph triple.
    pub(super) fn insert(&mut self, triple: Triple) -> Result<(), LoaderError> {
        self.declarations.observe(&triple);
        self.writer
            .push(Quad::new(triple, GraphName::Default))
            .map_err(|error| LoaderError::decode(self.location, error))
    }

    /// The sealed index and the declarations of the document.
    pub(super) fn finish(self) -> Result<(MemoryQuadIndex, DeclarationFacts), LoaderError> {
        let index = self
            .writer
            .finish()
            .map_err(|error| LoaderError::decode(self.location, error))?;
        Ok((index, self.declarations.into_facts()))
    }
}
