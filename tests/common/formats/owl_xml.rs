//! The same for OWL/XML: only the reader and its events differ.

use std::{num::NonZeroUsize, pin::Pin};

use futures_util::{Stream, stream};
use owl_structural_model::{
    DeclarationContext, DocumentBytes, DocumentEvent, DocumentItem, DocumentSyntax, EventItems,
    FormatError, FormatInput, ImportIri, OntologyFormat, OpenedDocument,
};
use owl_xml_codec::{Config, OntologyEvent as Event, OwlXmlReader};
use tokio::io::BufReader;

/// Reads OWL/XML.
#[derive(Debug, Clone, Copy, Default)]
pub struct OwlXmlFormat;

impl OwlXmlFormat {
    const EVENT_BYTES: NonZeroUsize = NonZeroUsize::new(1 << 20).expect("1 MiB is not zero");
    const PREFIXES: NonZeroUsize = NonZeroUsize::new(4096).expect("4096 is not zero");
}

impl OntologyFormat for OwlXmlFormat {
    type Items<S, D>
        = EventItems<Pin<Box<dyn Stream<Item = Result<DocumentEvent, FormatError>> + Send>>>
    where
        S: DocumentBytes + 'static,
        D: DeclarationContext + 'static;

    fn reads(&self, syntax: DocumentSyntax) -> bool {
        syntax == DocumentSyntax::OwlXml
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
        let iri = input.location().iri().clone();
        let config = Config::new(iri.clone(), input.held_bytes())
            .with_state_limits(Self::EVENT_BYTES, Self::PREFIXES)
            .with_blank_node_scope(iri);
        let bytes = BufReader::new(input.read().await?);
        let reader = OwlXmlReader::new(bytes, config);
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
                    None => return Ok(None),
                };
                return Ok(Some((event, reader)));
            }
        });
        OpenedDocument::from_events(Box::pin(events) as _).await
    }
}
