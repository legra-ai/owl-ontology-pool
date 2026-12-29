//! A complete format for a codec that gives axioms.

use std::{num::NonZeroUsize, pin::Pin};

use futures_util::{Stream, stream};
use owl_functional_codec::{Event, FunctionalReader, Limits};
use owl_structural_model::{
    DeclarationContext, DocumentBytes, DocumentEvent, DocumentItem, DocumentSyntax, EventItems,
    FormatError, FormatInput, ImportIri, OntologyFormat, OpenedDocument,
};
use tokio::io::BufReader;

/// Reads OWL 2 Functional-Style Syntax.
#[derive(Debug, Clone, Copy, Default)]
pub struct FunctionalFormat;

impl FunctionalFormat {
    const LIMITS: Limits = Limits {
        token_bytes: NonZeroUsize::new(1 << 20).expect("1 MiB is not zero"),
        prefixes: 4096,
    };
}

impl OntologyFormat for FunctionalFormat {
    type Items<S, D>
        = EventItems<Pin<Box<dyn Stream<Item = Result<DocumentEvent, FormatError>> + Send>>>
    where
        S: DocumentBytes + 'static,
        D: DeclarationContext + 'static;

    fn reads(&self, syntax: DocumentSyntax) -> bool {
        syntax == DocumentSyntax::Functional
    }

    async fn open<S, D>(
        &self,
        mut input: FormatInput<'_, S>,
        _: D,
    ) -> Result<OpenedDocument<Self::Items<S, D>>, FormatError>
    where
        S: DocumentBytes + 'static,
        D: DeclarationContext + 'static,
    {
        let scope = input.location().iri().clone();
        let bytes = BufReader::new(input.read().await?);
        let reader = FunctionalReader::new(bytes, Self::LIMITS).with_blank_node_scope(scope);
        // Boxed, because `try_unfold` moves its state at every event.
        let events = stream::try_unfold(Box::new(reader), async |mut reader| {
            loop {
                let event = match reader.next_event().await {
                    Ok(event) => event,
                    Err(error) => {
                        return Err(FormatError::decode(error).at(reader.error_position()));
                    }
                };
                let event = match event {
                    Some(Event::Ontology(id)) => DocumentEvent::Ontology(id),
                    Some(Event::Import(iri)) => DocumentEvent::Import(ImportIri::new(iri)),
                    Some(Event::OntologyAnnotation(annotation)) => {
                        DocumentEvent::Item(DocumentItem::OntologyAnnotation(annotation))
                    }
                    Some(Event::Axiom(axiom)) => DocumentEvent::Item(DocumentItem::Axiom(*axiom)),
                    Some(Event::Prefix { .. }) => continue,
                    Some(Event::End) | None => return Ok(None),
                };
                return Ok(Some((event, reader)));
            }
        });
        OpenedDocument::from_events(Box::pin(events) as _).await
    }
}
