//! The axioms of one RDF document, as the mapper's document reader yields
//! them.

use std::{
    pin::Pin,
    task::{Context, Poll},
};

use futures_core::Stream;
use owl_rdf_mapping::{
    CancellationToken, DocumentItem, Limits, MappingError,
    index::{GraphDocumentReader, IndexedGraph, MemoryQuadIndex},
};
use owl_structural_model::{Axiom, DeclarationContext, DocumentLocation};
use rdf_structural_model::GraphName;

use super::{
    generator::{Generator, Yield},
    lookup::ContextLookup,
};
use crate::{LoaderError, MappingRefusals};

type Item = Result<Axiom, LoaderError>;

/// Streams a document's axioms, one per pull. The reader borrows the index
/// it reads, so both live in one producer future that hands each axiom
/// over a one-item channel.
pub(super) struct MappedAxioms {
    items: Generator<Item>,
}

/// Everything the producer owns.
struct Producer<D> {
    index: MemoryQuadIndex,
    lookup: ContextLookup<D>,
    refusals: MappingRefusals,
    location: DocumentLocation,
}

impl MappedAxioms {
    pub(super) fn new<D: DeclarationContext + 'static>(
        index: MemoryQuadIndex,
        context: D,
        refusals: MappingRefusals,
        location: DocumentLocation,
    ) -> Self {
        let producer = Producer {
            index,
            lookup: ContextLookup::new(context),
            refusals,
            location,
        };
        Self {
            items: Generator::new(|out| producer.run(out)),
        }
    }
}

impl<D: DeclarationContext + 'static> Producer<D> {
    async fn run(self, out: Yield<Item>) {
        let graph = IndexedGraph::new(&self.index, GraphName::Default);
        let (limits, cancellation) = (Limits::default(), CancellationToken::default());
        let mut reader = GraphDocumentReader::new(&graph, &self.lookup, &limits, &cancellation);
        loop {
            let next = reader.next().await;
            if let Some(failure) = self.lookup.take_failure() {
                out.send(Err(LoaderError::decode(&self.location, failure)))
                    .await;
                return;
            }
            let entry = match next {
                Ok(Some(entry)) => entry,
                Ok(None) => return,
                Err(error) => {
                    out.send(Err(LoaderError::decode(&self.location, error)))
                        .await;
                    return;
                }
            };
            let (_, entry) = entry.into_parts();
            let item = match entry.into_parts().1 {
                Ok(DocumentItem::Axiom(axiom)) => Ok(*axiom),
                Ok(DocumentItem::Ontology(_) | DocumentItem::Header(_)) => continue,
                Err(error) => match &self.refusals {
                    MappingRefusals::Skip(tally) => {
                        tally.count(&Self::kind(&error));
                        continue;
                    }
                    MappingRefusals::Fail => Err(LoaderError::refused(&self.location, error)),
                },
            };
            let failed = item.is_err();
            if !out.send(item).await || failed {
                return;
            }
        }
    }

    /// The tally kind of a refusal: its variant, without the entity it
    /// names.
    fn kind(error: &MappingError) -> String {
        match error {
            MappingError::PropertyTyping { .. } => {
                "property typing required or conflicting".to_owned()
            }
            MappingError::ClassTyping(_) => "class declaration required or conflicting".to_owned(),
            MappingError::DatatypeTyping(_) => {
                "datatype declaration required or conflicting".to_owned()
            }
            MappingError::Ambiguous(_) => {
                "ambiguous RDF mapping: multiple distinct values".to_owned()
            }
            other => other.to_string(),
        }
    }
}

impl Stream for MappedAxioms {
    type Item = Item;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Item>> {
        Pin::new(&mut self.items).poll_next(context)
    }
}
