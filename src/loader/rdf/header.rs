//! The ontology header of an RDF document, as the mapper reads it.

use owl_rdf_mapping::{
    CancellationToken, DocumentDeclarations, DocumentItem, HeaderItem, Limits, MappingError,
    ReadError,
    index::{GraphDocumentReader, IndexedGraph, MemoryQuadIndex},
};
use owl_structural_model::{DocumentLocation, ImportIri, OntologyHeader, OntologyId};
use rdf_structural_model::GraphName;

use crate::LoaderError;

/// Reads the header entries the mapper yields first: the ontology, its
/// imports and its annotations. Ontology annotations are not part of the
/// registry's [`OntologyHeader`] and are passed over.
pub(super) struct MappedHeader;

impl MappedHeader {
    /// The header of the document indexed in `index`, stopping at its first
    /// axiom.
    pub(super) async fn read(
        index: &MemoryQuadIndex,
        location: &DocumentLocation,
    ) -> Result<OntologyHeader, LoaderError> {
        let graph = IndexedGraph::new(index, GraphName::Default);
        let (limits, cancellation) = (Limits::default(), CancellationToken::default());
        let mut reader =
            GraphDocumentReader::new(&graph, &DocumentDeclarations, &limits, &cancellation);
        let mut id: Option<OntologyId> = None;
        // bounded: the direct imports of one document.
        let mut imports = Vec::new();
        loop {
            let entry = match reader.next().await {
                Ok(Some(entry)) => entry,
                Ok(None) => break,
                Err(ReadError::Mapping(MappingError::MissingOntologyHeader)) => {
                    return Err(LoaderError::header(
                        location,
                        "the document must type one node owl:Ontology",
                    ));
                }
                Err(error) => return Err(LoaderError::decode(location, error)),
            };
            match entry.entry().outcome() {
                Ok(DocumentItem::Ontology(ontology)) => id = Some(ontology.clone()),
                Ok(DocumentItem::Header(HeaderItem::Import(import))) => {
                    imports.push(ImportIri::new(import.clone()));
                }
                Ok(DocumentItem::Header(HeaderItem::Annotation(_))) => {}
                Ok(DocumentItem::Axiom(_)) => break,
                Err(error) if id.is_none() => {
                    return Err(LoaderError::decode(location, error.clone()));
                }
                Err(_) => {}
            }
        }
        let id = id.ok_or_else(|| {
            LoaderError::header(location, "the document must type one node owl:Ontology")
        })?;
        Ok(OntologyHeader::new(id, imports))
    }
}
