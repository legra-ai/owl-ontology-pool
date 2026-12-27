//! Opening and summarizing RDF documents.

use std::path::Path;

use owl_rdf_mapping::index::MemoryQuadIndex;
use owl_structural_model::{
    DeclarationContext, DeclarationFacts, DocumentLocation, DocumentSummary, DocumentSyntax,
    OntologyHeader, OpenedDocument,
};

use super::{
    header::MappedHeader, index::DocumentIndexWriter, mapping::MappedItems, read::TripleReader,
};
use crate::{DocumentItems, LoaderError, MappingRefusals, loader::document_file::DocumentFile};

/// One RDF document: its quad index, header and declarations.
pub(in crate::loader) struct RdfDocument {
    index: MemoryQuadIndex,
    header: OntologyHeader,
    declarations: DeclarationFacts,
    location: DocumentLocation,
}

impl RdfDocument {
    /// Read the document at `path` in `syntax` and read its header.
    pub(in crate::loader) async fn read(
        path: &Path,
        location: &DocumentLocation,
        syntax: DocumentSyntax,
    ) -> Result<Self, LoaderError> {
        let file = DocumentFile::open(path, None).await?;
        let mut triples = TripleReader::open(file, location, syntax)?;
        let mut graph = DocumentIndexWriter::new(location);
        while let Some(triple) = triples.next(location).await? {
            graph.insert(triple)?;
        }
        let (index, declarations) = graph.finish()?;
        let header = MappedHeader::read(&index, location).await?;
        Ok(Self {
            index,
            header,
            declarations,
            location: location.clone(),
        })
    }

    /// The header and the declared entities, without a declaration context.
    pub(in crate::loader) fn summary(self) -> DocumentSummary<DeclarationFacts> {
        DocumentSummary::new(self.header, self.declarations)
    }

    /// Stream the body (ontology annotations and axioms), typed with the document's own declarations and
    /// those `declarations` supplies from its imports closure.
    pub(in crate::loader) fn open<D: DeclarationContext + 'static>(
        self,
        refusals: &MappingRefusals,
        declarations: D,
    ) -> OpenedDocument<DocumentItems> {
        let items = MappedItems::new(self.index, declarations, refusals.clone(), self.location);
        OpenedDocument::new(self.header, DocumentItems::new(items))
    }
}
