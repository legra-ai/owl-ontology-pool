//! Opening and summarizing RDF documents.

use std::path::Path;

use owl_structural_model::{
    DeclarationContext, DocumentLocation, DocumentSummary, DocumentSyntax, OpenedDocument,
};

use super::{
    declarations::GraphDeclarations, graph::DocumentGraph, header::GraphHeader,
    mapping::MappedAxioms, read::GraphReader,
};
use crate::{DocumentAxioms, LoaderError, MappingRefusals};

/// One RDF document: its graph and its ontology header.
pub(in crate::loader) struct RdfDocument {
    graph: DocumentGraph,
    header: GraphHeader,
    location: DocumentLocation,
}

impl RdfDocument {
    /// Read the document at `path` in `syntax` and find its header.
    pub(in crate::loader) async fn read(
        path: &Path,
        location: &DocumentLocation,
        syntax: DocumentSyntax,
    ) -> Result<Self, LoaderError> {
        let graph = GraphReader::new(path, location).read(syntax).await?;
        let header = GraphHeader::read(&graph, location)?;
        Ok(Self {
            graph,
            header,
            location: location.clone(),
        })
    }

    /// The header and the declared entities, without a declaration context.
    pub(in crate::loader) fn summary(&self) -> DocumentSummary {
        let declarations = GraphDeclarations::read(&self.graph, self.header.subject());
        DocumentSummary::new(self.header.header().clone(), declarations)
    }

    /// Stream the axioms, typed with the document's own declarations and
    /// those `declarations` supplies from its imports closure.
    pub(in crate::loader) fn open<D: DeclarationContext + 'static>(
        self,
        refusals: &MappingRefusals,
        declarations: D,
    ) -> OpenedDocument<DocumentAxioms> {
        let subject = self.header.subject().clone();
        let axioms = MappedAxioms::new(
            self.graph,
            subject,
            declarations,
            refusals.clone(),
            self.location,
        );
        OpenedDocument::new(self.header.into_header(), DocumentAxioms::new(axioms))
    }
}
