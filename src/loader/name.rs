//! Which ontology a file holds, read from its header.

#[cfg(any(
    feature = "owl-functional",
    feature = "owl-xml",
    feature = "rdf-mapping"
))]
use owl_structural_model::DocumentSyntax;
use owl_structural_model::{DocumentSource, OntologyId};

use super::{FileLocation, LoaderError};

/// The ontology IRI and version IRI of a document, without its body.
pub(crate) struct DocumentName;

impl DocumentName {
    /// The name `source` declares; none for an RDF document that holds data
    /// and no ontology. Reads no further than the header.
    pub(crate) async fn read(source: &DocumentSource) -> Result<Option<OntologyId>, LoaderError> {
        let location = source.location();
        let file = FileLocation::try_from_location(location)?;
        let path = file.path();
        match source.syntax() {
            #[cfg(feature = "owl-functional")]
            DocumentSyntax::Functional => {
                let opened = super::functional::FunctionalDocument::open(path, location).await?;
                Ok(Some(opened.header().id().clone()))
            }
            #[cfg(feature = "owl-xml")]
            DocumentSyntax::OwlXml => {
                let opened = super::owl_xml::OwlXmlDocument::open(path, location).await?;
                Ok(Some(opened.header().id().clone()))
            }
            #[cfg(feature = "rdf-mapping")]
            syntax @ (DocumentSyntax::RdfXml
            | DocumentSyntax::Turtle
            | DocumentSyntax::NTriples
            | DocumentSyntax::JsonLd) => super::rdf::RdfName::read(path, location, syntax).await,
            other => {
                let _ = path;
                Err(LoaderError::UnsupportedSyntax(other))
            }
        }
    }
}
