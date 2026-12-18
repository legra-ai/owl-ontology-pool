//! OWL 2 Functional-Style Syntax through `owl-functional-codec`.

use std::{num::NonZeroUsize, path::Path};

use futures_util::stream;
use owl_functional_codec::{Event, FunctionalReader, Limits};
use owl_structural_model::{
    DocumentItem, DocumentLocation, ImportIri, OntologyHeader, OntologyId, OpenedDocument,
};
use tokio::{fs::File, io::BufReader};

use super::{DocumentItems, LoaderError};

type Reader = FunctionalReader<BufReader<File>>;

/// The largest token: one IRI, literal or comment.
const TOKEN_BYTES: NonZeroUsize = NonZeroUsize::new(1 << 20).expect("nonzero");
/// The most prefix declarations in one document.
const PREFIXES: usize = 4096;

/// One document of this syntax.
pub(super) struct FunctionalDocument;

impl FunctionalDocument {
    /// Read the header, then stream the body: the ontology annotations,
    /// which the grammar places before the axioms, then the axioms. The
    /// codec holds one production at a time and refuses an ontology
    /// annotation after an axiom.
    pub(super) async fn open(
        path: &Path,
        location: &DocumentLocation,
    ) -> Result<OpenedDocument<DocumentItems>, LoaderError> {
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
                Some(Event::OntologyAnnotation(annotation)) => {
                    break Some(DocumentItem::OntologyAnnotation(annotation));
                }
                Some(Event::Axiom(axiom)) => break Some(DocumentItem::Axiom(*axiom)),
                Some(Event::End) | None => break None,
                Some(Event::Prefix { .. }) => {}
            }
        };
        let id = id.ok_or_else(|| LoaderError::header(location, "no Ontology(...) declaration"))?;
        let ended = first.is_none();
        let items = ItemPull {
            reader,
            pending: first,
            ended,
            location: location.clone(),
        };
        Ok(OpenedDocument::new(
            OntologyHeader::new(id, imports),
            DocumentItems::new(stream::unfold(items, ItemPull::next)),
        ))
    }
}

/// The reader and the item read ahead while finding the header's end.
struct ItemPull {
    reader: Reader,
    pending: Option<DocumentItem>,
    ended: bool,
    location: DocumentLocation,
}

impl ItemPull {
    async fn next(mut self) -> Option<(Result<DocumentItem, LoaderError>, Self)> {
        if let Some(item) = self.pending.take() {
            return Some((Ok(item), self));
        }
        while !self.ended {
            match self.reader.next_event().await {
                Ok(Some(Event::OntologyAnnotation(annotation))) => {
                    return Some((Ok(DocumentItem::OntologyAnnotation(annotation)), self));
                }
                Ok(Some(Event::Axiom(axiom))) => {
                    return Some((Ok(DocumentItem::Axiom(*axiom)), self));
                }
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
