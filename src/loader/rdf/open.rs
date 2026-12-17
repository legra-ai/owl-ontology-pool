//! Opening RDF/XML and Turtle documents.

use std::{num::NonZeroUsize, path::Path};

use owl_structural_model::{DocumentLocation, OpenedDocument};
use tokio::{fs::File, io::BufReader};

use super::{graph::DocumentGraph, header::GraphHeader, mapping::MappedAxioms};
use crate::{DocumentAxioms, LoaderError, MappingRefusals};

/// One RDF document, read into its graph before its axioms stream.
pub(in crate::loader) struct RdfDocument;

impl RdfDocument {
    /// Read an RDF/XML document with `rdf-xml-codec`.
    #[cfg(feature = "rdf-xml")]
    pub(in crate::loader) async fn open_rdf_xml(
        path: &Path,
        location: &DocumentLocation,
        refusals: &MappingRefusals,
    ) -> Result<OpenedDocument<DocumentAxioms>, LoaderError> {
        let (file, size) = Self::file(path).await?;
        let config =
            rdf_xml_codec::Config::new(location.iri().clone(), location.iri().clone(), size);
        let mut reader = rdf_xml_codec::RdfXmlReader::new(BufReader::new(file), config);
        let mut graph = DocumentGraph::default();
        while let Some(triple) = reader
            .next_triple()
            .await
            .map_err(|error| LoaderError::decode(location, error))?
        {
            graph.insert(triple);
        }
        Self::finish(graph, location, refusals)
    }

    /// Read a Turtle or N-Triples document with `rdf-turtle-codec`.
    #[cfg(feature = "turtle")]
    pub(in crate::loader) async fn open_turtle(
        path: &Path,
        location: &DocumentLocation,
        refusals: &MappingRefusals,
    ) -> Result<OpenedDocument<DocumentAxioms>, LoaderError> {
        use rdf_structural_model::DatasetItem;
        use rdf_turtle_codec::{RdfVersion, ReadLimits, Syntax, TurtleReader};

        let (file, _) = Self::file(path).await?;
        let limits = ReadLimits {
            token_bytes: NonZeroUsize::new(1 << 20).expect("nonzero"),
            prefixes: 4096,
        };
        let decode = |error| LoaderError::decode(location, error);
        let mut reader = TurtleReader::new(
            BufReader::new(file),
            Syntax::Turtle,
            RdfVersion::V12,
            location.iri().clone(),
            limits,
        )
        .with_base(location.iri().clone())
        .map_err(decode)?;
        let mut graph = DocumentGraph::default();
        while let Some(item) = reader.next_item().await.map_err(decode)? {
            if let DatasetItem::Quad(quad) = item {
                graph.insert(quad.into_parts().0);
            }
        }
        Self::finish(graph, location, refusals)
    }

    async fn file(path: &Path) -> Result<(File, NonZeroUsize), LoaderError> {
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

    fn finish(
        graph: DocumentGraph,
        location: &DocumentLocation,
        refusals: &MappingRefusals,
    ) -> Result<OpenedDocument<DocumentAxioms>, LoaderError> {
        let header = GraphHeader::read(&graph, location)?;
        let subject = header.subject().clone();
        let axioms = MappedAxioms::new(graph, subject, refusals.clone(), location.clone());
        Ok(OpenedDocument::new(
            header.into_header(),
            DocumentAxioms::new(axioms),
        ))
    }
}
