//! Reading one RDF document's triples into its quad index.

use std::{num::NonZeroUsize, path::Path};

use owl_structural_model::{DocumentLocation, DocumentSyntax};
use tokio::{fs::File, io::BufReader};

use owl_rdf_mapping::index::MemoryQuadIndex;
use owl_structural_model::DeclarationFacts;

use super::index::DocumentIndexWriter;
use crate::LoaderError;

/// The largest token of a text syntax.
#[cfg(feature = "turtle")]
const TOKEN_BYTES: NonZeroUsize = NonZeroUsize::new(1 << 20).expect("nonzero");
/// The most prefix declarations of a text syntax.
#[cfg(feature = "turtle")]
const PREFIXES: usize = 4096;

/// Reads the default-graph triples of one RDF document into its index.
pub(super) struct GraphReader<'a> {
    path: &'a Path,
    location: &'a DocumentLocation,
}

impl<'a> GraphReader<'a> {
    pub(super) fn new(path: &'a Path, location: &'a DocumentLocation) -> Self {
        Self { path, location }
    }

    /// The document's index and declarations, read with the codec of
    /// `syntax`.
    pub(super) async fn read(
        &self,
        syntax: DocumentSyntax,
    ) -> Result<(MemoryQuadIndex, DeclarationFacts), LoaderError> {
        match syntax {
            #[cfg(feature = "rdf-xml")]
            DocumentSyntax::RdfXml => self.rdf_xml().await,
            #[cfg(feature = "turtle")]
            DocumentSyntax::Turtle | DocumentSyntax::NTriples => self.turtle().await,
            #[cfg(feature = "json-ld")]
            DocumentSyntax::JsonLd => self.json_ld().await,
            other => Err(LoaderError::UnsupportedSyntax(other)),
        }
    }

    fn decode(&self, error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> LoaderError {
        LoaderError::decode(self.location, error)
    }

    #[cfg(feature = "rdf-xml")]
    async fn rdf_xml(&self) -> Result<(MemoryQuadIndex, DeclarationFacts), LoaderError> {
        let (file, size) = self.file().await?;
        let iri = self.location.iri().clone();
        let config = rdf_xml_codec::Config::new(iri.clone(), iri, size);
        let mut reader = rdf_xml_codec::RdfXmlReader::new(BufReader::new(file), config);
        let mut graph = DocumentIndexWriter::new(self.location);
        while let Some(triple) = reader
            .next_triple()
            .await
            .map_err(|error| self.decode(error))?
        {
            graph.insert(triple)?;
        }
        graph.finish()
    }

    #[cfg(feature = "turtle")]
    async fn turtle(&self) -> Result<(MemoryQuadIndex, DeclarationFacts), LoaderError> {
        use rdf_structural_model::DatasetItem;
        use rdf_turtle_codec::{RdfVersion, ReadLimits, Syntax, TurtleReader};

        let (file, _) = self.file().await?;
        let limits = ReadLimits {
            token_bytes: TOKEN_BYTES,
            prefixes: PREFIXES,
        };
        let iri = self.location.iri().clone();
        let mut reader = TurtleReader::new(
            BufReader::new(file),
            Syntax::Turtle,
            RdfVersion::V12,
            iri.clone(),
            limits,
        )
        .with_base(iri)
        .map_err(|error| self.decode(error))?;
        let mut graph = DocumentIndexWriter::new(self.location);
        while let Some(item) = reader
            .next_item()
            .await
            .map_err(|error| self.decode(error))?
        {
            if let DatasetItem::Quad(quad) = item {
                graph.insert(quad.into_parts().0)?;
            }
        }
        graph.finish()
    }

    /// JSON-LD 1.1 in general form, without remote contexts. Only the
    /// default graph holds the ontology; named graphs are ignored.
    #[cfg(feature = "json-ld")]
    async fn json_ld(&self) -> Result<(MemoryQuadIndex, DeclarationFacts), LoaderError> {
        use rdf_jsonld_codec::{JsonLdReader, ReadOptions};
        use rdf_structural_model::GraphName;

        let (file, size) = self.file().await?;
        let iri = self.location.iri().clone();
        let options = ReadOptions {
            base: Some(iri.clone()),
            max_bytes: size.get(),
            ..ReadOptions::new(iri)
        };
        let mut reader =
            JsonLdReader::new(BufReader::new(file), options).map_err(|error| self.decode(error))?;
        let mut graph = DocumentIndexWriter::new(self.location);
        while let Some(quad) = reader
            .next_quad()
            .await
            .map_err(|error| self.decode(error))?
        {
            if let (triple, GraphName::Default) = quad.into_parts() {
                graph.insert(triple)?;
            }
        }
        graph.finish()
    }

    async fn file(&self) -> Result<(File, NonZeroUsize), LoaderError> {
        let path = self.path;
        let file = File::open(path)
            .await
            .map_err(|error| LoaderError::io(path, error))?;
        let size = file
            .metadata()
            .await
            .map_err(|error| LoaderError::io(path, error))?
            .len();
        let size = usize::try_from(size)
            .ok()
            .and_then(NonZeroUsize::new)
            .unwrap_or(NonZeroUsize::MIN);
        Ok((file, size))
    }
}
