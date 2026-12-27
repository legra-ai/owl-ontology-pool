//! Which ontology a file holds, read from its header.

#[cfg(any(
    feature = "owl-functional",
    feature = "owl-xml",
    feature = "rdf-mapping"
))]
use owl_structural_model::DocumentSyntax;
use owl_structural_model::{DocumentSource, OntologyId};

use super::{FileLocation, HeaderLimit, LoaderError, document_file::DocumentFile};

/// The ontology IRI and version IRI of a document, without its body.
pub(crate) struct DocumentName;

impl DocumentName {
    /// The name `source` declares; none for an RDF document that holds data
    /// and no ontology. Reads no further than the header, and at most
    /// `limit`: a document whose header does not end before that is
    /// [`LoaderError::HeaderBeyondLimit`].
    pub(crate) async fn read(
        source: &DocumentSource,
        limit: HeaderLimit,
    ) -> Result<Option<OntologyId>, LoaderError> {
        let file = FileLocation::try_from_location(source.location())?;
        let document = DocumentFile::open(file.path(), Some(limit.get())).await?;
        let watch = document.watch();
        Self::read_header(source, document).await.map_err(|error| {
            if watch.has_stopped() {
                LoaderError::HeaderBeyondLimit {
                    path: file.path().to_path_buf(),
                    limit,
                }
            } else {
                error
            }
        })
    }

    async fn read_header(
        source: &DocumentSource,
        file: DocumentFile,
    ) -> Result<Option<OntologyId>, LoaderError> {
        let location = source.location();
        match source.syntax() {
            #[cfg(feature = "owl-functional")]
            DocumentSyntax::Functional => {
                let opened = super::functional::FunctionalDocument::open(file, location).await?;
                Ok(Some(opened.header().id().clone()))
            }
            #[cfg(feature = "owl-xml")]
            DocumentSyntax::OwlXml => {
                let opened = super::owl_xml::OwlXmlDocument::open(file, location).await?;
                Ok(Some(opened.header().id().clone()))
            }
            #[cfg(feature = "rdf-mapping")]
            syntax @ (DocumentSyntax::RdfXml
            | DocumentSyntax::Turtle
            | DocumentSyntax::NTriples
            | DocumentSyntax::JsonLd) => super::rdf::RdfName::read(file, location, syntax).await,
            other => {
                let _ = (file, location);
                Err(LoaderError::UnsupportedSyntax(other))
            }
        }
    }
}
