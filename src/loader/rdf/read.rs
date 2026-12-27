//! Reading the triples of one RDF document.

use std::{num::NonZeroUsize, path::Path};

use owl_structural_model::{DocumentLocation, DocumentSyntax};
use rdf_structural_model::Triple;
use tokio::{fs::File, io::BufReader};

use crate::LoaderError;

type Source = BufReader<File>;

/// The largest token of a text syntax.
#[cfg(feature = "turtle")]
const TOKEN_BYTES: NonZeroUsize = NonZeroUsize::new(1 << 20).expect("nonzero");
/// The most prefix declarations of a text syntax.
#[cfg(feature = "turtle")]
const PREFIXES: usize = 4096;

/// The default-graph triples of one RDF document, read one at a time.
pub(super) enum TripleReader {
    #[cfg(feature = "rdf-xml")]
    RdfXml(Box<rdf_xml_codec::RdfXmlReader<Source>>),
    #[cfg(feature = "turtle")]
    Turtle(Box<rdf_turtle_codec::TurtleReader<Source>>),
    #[cfg(feature = "json-ld")]
    JsonLd(Box<rdf_jsonld_codec::JsonLdReader<Source>>),
}

impl TripleReader {
    /// Open the document at `path` with the codec of `syntax`.
    pub(super) async fn open(
        path: &Path,
        location: &DocumentLocation,
        syntax: DocumentSyntax,
    ) -> Result<Self, LoaderError> {
        match syntax {
            #[cfg(feature = "rdf-xml")]
            DocumentSyntax::RdfXml => Self::rdf_xml(path, location).await,
            #[cfg(feature = "turtle")]
            DocumentSyntax::Turtle | DocumentSyntax::NTriples => Self::turtle(path, location).await,
            #[cfg(feature = "json-ld")]
            DocumentSyntax::JsonLd => Self::json_ld(path, location).await,
            other => Err(LoaderError::UnsupportedSyntax(other)),
        }
    }

    /// The next triple of the default graph.
    pub(super) async fn next(
        &mut self,
        location: &DocumentLocation,
    ) -> Result<Option<Triple>, LoaderError> {
        match self {
            #[cfg(feature = "rdf-xml")]
            Self::RdfXml(reader) => reader
                .next_triple()
                .await
                .map_err(|error| LoaderError::decode(location, error)),
            #[cfg(feature = "turtle")]
            Self::Turtle(reader) => loop {
                match reader
                    .next_item()
                    .await
                    .map_err(|error| LoaderError::decode(location, error))?
                {
                    Some(rdf_structural_model::DatasetItem::Quad(quad)) => {
                        return Ok(Some(quad.into_parts().0));
                    }
                    Some(_) => {}
                    None => return Ok(None),
                }
            },
            // Only the default graph holds the ontology; named graphs are
            // passed over.
            #[cfg(feature = "json-ld")]
            Self::JsonLd(reader) => loop {
                match reader
                    .next_quad()
                    .await
                    .map_err(|error| LoaderError::decode(location, error))?
                    .map(rdf_structural_model::Quad::into_parts)
                {
                    Some((triple, rdf_structural_model::GraphName::Default)) => {
                        return Ok(Some(triple));
                    }
                    Some(_) => {}
                    None => return Ok(None),
                }
            },
        }
    }

    #[cfg(feature = "rdf-xml")]
    async fn rdf_xml(path: &Path, location: &DocumentLocation) -> Result<Self, LoaderError> {
        let (source, size) = Self::source(path).await?;
        let iri = location.iri().clone();
        let config = rdf_xml_codec::Config::new(iri.clone(), iri, size);
        let reader = rdf_xml_codec::RdfXmlReader::new(source, config);
        Ok(Self::RdfXml(Box::new(reader)))
    }

    #[cfg(feature = "turtle")]
    async fn turtle(path: &Path, location: &DocumentLocation) -> Result<Self, LoaderError> {
        use rdf_turtle_codec::{RdfVersion, ReadLimits, Syntax, TurtleReader};

        let (source, _) = Self::source(path).await?;
        let limits = ReadLimits {
            token_bytes: TOKEN_BYTES,
            prefixes: PREFIXES,
        };
        let iri = location.iri().clone();
        let reader =
            TurtleReader::new(source, Syntax::Turtle, RdfVersion::V12, iri.clone(), limits)
                .with_base(iri)
                .map_err(|error| LoaderError::decode(location, error))?;
        Ok(Self::Turtle(Box::new(reader)))
    }

    /// JSON-LD 1.1 in general form, without remote contexts.
    #[cfg(feature = "json-ld")]
    async fn json_ld(path: &Path, location: &DocumentLocation) -> Result<Self, LoaderError> {
        use rdf_jsonld_codec::{JsonLdReader, ReadOptions};

        let (source, size) = Self::source(path).await?;
        let iri = location.iri().clone();
        let options = ReadOptions {
            base: Some(iri.clone()),
            max_bytes: size.get(),
            ..ReadOptions::new(iri)
        };
        let reader = JsonLdReader::new(source, options)
            .map_err(|error| LoaderError::decode(location, error))?;
        Ok(Self::JsonLd(Box::new(reader)))
    }

    async fn source(path: &Path) -> Result<(Source, NonZeroUsize), LoaderError> {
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
        Ok((BufReader::new(file), size))
    }
}
