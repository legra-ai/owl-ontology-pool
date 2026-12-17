//! OWL 2 XML Serialization through `owl-xml-codec`.

use std::{num::NonZeroUsize, path::Path};

use futures_util::stream;
use owl_structural_model::{
    Axiom, DocumentLocation, ImportIri, OntologyHeader, OntologyId, OpenedDocument,
};
use owl_xml_codec::{Config, OntologyEvent, OwlXmlReader};
use tokio::{fs::File, io::BufReader};

use super::{DocumentAxioms, LoaderError};

type Reader = OwlXmlReader<BufReader<File>>;

/// The largest XML event.
const EVENT_BYTES: NonZeroUsize = NonZeroUsize::new(1 << 20).expect("nonzero");
/// The most prefix declarations in one document.
const PREFIXES: NonZeroUsize = NonZeroUsize::new(4096).expect("nonzero");

/// One document of this syntax.
pub(super) struct OwlXmlDocument;

impl OwlXmlDocument {
    /// Read the header, then stream the axioms. Ontology annotations are not
    /// axioms and are skipped. The codec holds one XML event and one axiom.
    pub(super) async fn open(
        path: &Path,
        location: &DocumentLocation,
    ) -> Result<OpenedDocument<DocumentAxioms>, LoaderError> {
        let file = File::open(path)
            .await
            .map_err(|error| LoaderError::io(path, error))?;
        let size = file
            .metadata()
            .await
            .map_err(|error| LoaderError::io(path, error))?
            .len();
        let budget = usize::try_from(size)
            .ok()
            .and_then(NonZeroUsize::new)
            .unwrap_or(NonZeroUsize::MIN);
        let config = Config::new(location.iri().clone(), budget)
            .with_state_limits(EVENT_BYTES, PREFIXES)
            .with_blank_node_scope(location.iri().clone());
        let mut reader = OwlXmlReader::new(BufReader::new(file), config);
        let mut id: Option<OntologyId> = None;
        // bounded: the document's import elements.
        let mut imports = Vec::new();
        let first = loop {
            let event = reader
                .next_event()
                .await
                .map_err(|error| LoaderError::decode(location, error))?;
            match event {
                Some(OntologyEvent::Ontology(declared)) => id = Some(declared),
                Some(OntologyEvent::Import(iri)) => imports.push(ImportIri::new(iri)),
                Some(OntologyEvent::Axiom(axiom)) => break Some(*axiom),
                None => break None,
                Some(OntologyEvent::Prefix { .. } | OntologyEvent::OntologyAnnotation(_)) => {}
            }
        };
        let id = id.ok_or_else(|| LoaderError::header(location, "no Ontology element"))?;
        let ended = first.is_none();
        let axioms = AxiomPull {
            reader,
            pending: first,
            ended,
            location: location.clone(),
        };
        Ok(OpenedDocument::new(
            OntologyHeader::new(id, imports),
            DocumentAxioms::new(stream::unfold(axioms, AxiomPull::next)),
        ))
    }
}

/// The reader and the axiom read ahead while finding the header's end.
struct AxiomPull {
    reader: Reader,
    pending: Option<Axiom>,
    ended: bool,
    location: DocumentLocation,
}

impl AxiomPull {
    async fn next(mut self) -> Option<(Result<Axiom, LoaderError>, Self)> {
        if let Some(axiom) = self.pending.take() {
            return Some((Ok(axiom), self));
        }
        while !self.ended {
            match self.reader.next_event().await {
                Ok(Some(OntologyEvent::Axiom(axiom))) => return Some((Ok(*axiom), self)),
                Ok(None) => self.ended = true,
                Ok(Some(_)) => {}
                Err(error) => {
                    self.ended = true;
                    return Some((Err(LoaderError::decode(&self.location, error)), self));
                }
            }
        }
        None
    }
}
