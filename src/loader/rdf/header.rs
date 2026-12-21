//! The ontology header of an RDF document, as the mapper reads it.

use owl_rdf_mapping::{
    CancellationToken, DocumentDeclarations, DocumentItem, HeaderItem, Limits, MappingError,
    ReadError,
    index::{GraphDocumentReader, IndexedGraph, MemoryQuadIndex},
};
use owl_structural_model::{DocumentLocation, ImportIri, OntologyHeader, OntologyId};
use rdf_structural_model::{GraphName, Subject};

use crate::LoaderError;

/// Reads the header entries the mapper yields first: the ontology, its
/// imports and its annotations. Ontology annotations are not part of the
/// registry's [`OntologyHeader`]; they are items of the body and are passed
/// over here.
pub(super) struct MappedHeader;

impl MappedHeader {
    /// The header of the document indexed in `index`, stopping at the
    /// first entry that is not a triple of the ontology node. An axiom of
    /// that node itself does not end the header: imports may follow it.
    pub(super) async fn read(
        index: &MemoryQuadIndex,
        location: &DocumentLocation,
    ) -> Result<OntologyHeader, LoaderError> {
        let graph = IndexedGraph::new(index, GraphName::Default);
        let (limits, cancellation) = (Limits::default(), CancellationToken::default());
        let mut reader =
            GraphDocumentReader::new(&graph, &DocumentDeclarations, &limits, &cancellation);
        let mut id: Option<(OntologyId, Subject)> = None;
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
            let root = entry.entry().root().subject();
            if id.as_ref().is_some_and(|(_, node)| node != root) {
                // A second header right after the first: the mapper would
                // refuse the document at the end of its body (Mapping
                // §3.1.2 allows exactly one header); refuse it here.
                if matches!(entry.entry().outcome(), Ok(DocumentItem::Ontology(_))) {
                    return Err(LoaderError::header(
                        location,
                        "the document must type one node owl:Ontology, not several",
                    ));
                }
                break;
            }
            match entry.entry().outcome() {
                Ok(DocumentItem::Ontology(ontology)) => id = Some((ontology.clone(), root.clone())),
                Ok(DocumentItem::Header(HeaderItem::Import(import))) => {
                    imports.push(ImportIri::new(import.clone()));
                }
                Ok(DocumentItem::Header(HeaderItem::Annotation(_))) => {}
                Ok(DocumentItem::Axiom(_)) if id.is_none() => break,
                Ok(DocumentItem::Axiom(_)) => {}
                Err(error) if id.is_none() => {
                    return Err(LoaderError::decode(location, error.clone()));
                }
                Err(_) => {}
            }
        }
        let (id, _) = id.ok_or_else(|| {
            LoaderError::header(location, "the document must type one node owl:Ontology")
        })?;
        Ok(OntologyHeader::new(id, imports))
    }
}
