//! OWL 2 Functional-Style Syntax through `owl-functional-codec`.

use std::{num::NonZeroUsize, path::Path};

use futures_util::stream;
use owl_functional_codec::{Event, FunctionalReader, Limits};
use owl_structural_model::{
    Axiom, DocumentLocation, ImportIri, OntologyHeader, OntologyId, OpenedDocument,
};
use tokio::{fs::File, io::BufReader};

use super::{DocumentAxioms, LoaderError};

type Reader = FunctionalReader<BufReader<File>>;

/// The largest token: one IRI, literal or comment.
const TOKEN_BYTES: NonZeroUsize = NonZeroUsize::new(1 << 20).expect("nonzero");
/// The most prefix declarations in one document.
const PREFIXES: usize = 4096;

/// One document of this syntax.
pub(super) struct FunctionalDocument;

impl FunctionalDocument {
    /// Read the header, then stream the axioms. Ontology annotations are not
    /// axioms and are skipped. The codec holds one production at a time.
    pub(super) async fn open(
        path: &Path,
        location: &DocumentLocation,
    ) -> Result<OpenedDocument<DocumentAxioms>, LoaderError> {
        let file = File::open(path)
            .await
            .map_err(|error| LoaderError::io(path, error))?;
        let limits = Limits {
            token_bytes: TOKEN_BYTES,
            prefixes: PREFIXES,
        };
        let mut reader = FunctionalReader::new(BufReader::new(file), limits)
            .with_blank_node_scope(location.iri().clone());
        let mut id: Option<OntologyId> = None;
        // bounded: the document's import directives.
        let mut imports = Vec::new();
        let first = loop {
            let event = reader
                .next_event()
                .await
                .map_err(|error| LoaderError::decode(location, error))?;
            match event {
                Some(Event::Ontology(declared)) => id = Some(declared),
                Some(Event::Import(iri)) => imports.push(ImportIri::new(iri)),
                Some(Event::Axiom(axiom)) => break Some(*axiom),
                Some(Event::End) | None => break None,
                Some(Event::Prefix { .. } | Event::OntologyAnnotation(_)) => {}
            }
        };
        let id = id.ok_or_else(|| LoaderError::header(location, "no Ontology(...) declaration"))?;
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
                Ok(Some(Event::Axiom(axiom))) => return Some((Ok(*axiom), self)),
                Ok(Some(Event::End) | None) => self.ended = true,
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
