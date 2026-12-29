//! Manchester syntax.

use std::{num::NonZeroUsize, pin::Pin};

use futures_util::{Stream, stream};
use iri_rfc3987::Iri;
use owl_manchester_codec::{
    DocumentEvent as Event, DocumentLimits, Limits, ManchesterReader, ReadFailure,
};
use owl_structural_model::{
    DeclarationContext, DeclarationFacts, DocumentBytes, DocumentEvent, DocumentItem,
    DocumentSummary, DocumentSyntax, EntityKinds, EventItems, FormatError, FormatInput, ImportIri,
    OntologyFormat, OntologyId, OpenedDocument, Passes,
};
use tokio::io::{AsyncRead, BufReader};

/// Reads Manchester syntax, and the forms outside its W3C grammar that the OWL
/// API, and so Protégé and ROBOT, writes. Their meaning is clear.
///
/// The syntax does not say whether `p some x` is about an object property or a
/// data property, and `p` can be declared further on or in an import. So the
/// document is read twice: first for its declarations.
#[derive(Debug, Clone, Copy, Default)]
pub struct ManchesterFormat;

impl ManchesterFormat {
    const TOKEN: NonZeroUsize = NonZeroUsize::new(1 << 20).expect("1 MiB is not zero");
    const DOCUMENT: DocumentLimits = DocumentLimits {
        token_bytes: Self::TOKEN,
        prefixes: 4096,
    };
    const EXPRESSIONS: Limits = Limits {
        input_bytes: Self::TOKEN,
        iri_bytes: Self::TOKEN,
        depth: Limits::MAX_DEPTH,
    };
    /// No limit on the declarations of a document: they are fewer than its
    /// names, and whoever loads the document holds them as well.
    const DECLARATIONS: NonZeroUsize = NonZeroUsize::MAX;

    async fn reader<S: DocumentBytes>(
        input: &mut FormatInput<'_, S>,
    ) -> Result<ManchesterReader<BufReader<S::Reader>>, FormatError> {
        let bytes = BufReader::new(input.read().await?);
        Ok(ManchesterReader::new(bytes, Self::DOCUMENT)
            .with_blank_scope(input.location().iri().clone())
            .with_owl_api_forms(|_| {}))
    }

    async fn summary<S: DocumentBytes>(
        input: &mut FormatInput<'_, S>,
    ) -> Result<DocumentSummary<DeclarationFacts>, FormatError> {
        let mut reader = Self::reader(input).await?;
        reader
            .summary(Self::DECLARATIONS)
            .await
            .map_err(Self::error)
    }

    fn error(failure: ReadFailure) -> FormatError {
        FormatError::decode(failure.error).at(failure.position)
    }

    async fn next<R: AsyncRead + Unpin>(
        reader: &mut ManchesterReader<R>,
    ) -> Result<Option<DocumentEvent>, FormatError> {
        loop {
            return Ok(Some(
                match reader.next_event().await.map_err(Self::error)? {
                    Some(Event::Ontology(id)) => DocumentEvent::Ontology(id),
                    Some(Event::Import(iri)) => DocumentEvent::Import(ImportIri::new(iri)),
                    Some(Event::OntologyAnnotation(annotation)) => {
                        DocumentEvent::Item(DocumentItem::OntologyAnnotation(annotation))
                    }
                    Some(Event::Axiom(axiom)) => DocumentEvent::Item(DocumentItem::Axiom(*axiom)),
                    Some(Event::Prefix { .. }) => continue,
                    Some(Event::End) | None => return Ok(None),
                },
            ));
        }
    }
}

impl OntologyFormat for ManchesterFormat {
    type Items<S, D>
        = EventItems<Pin<Box<dyn Stream<Item = Result<DocumentEvent, FormatError>> + Send>>>
    where
        S: DocumentBytes + 'static,
        D: DeclarationContext + 'static;

    fn reads(&self, syntax: DocumentSyntax) -> bool {
        syntax == DocumentSyntax::Manchester
    }

    fn passes(&self, _: DocumentSyntax) -> Passes {
        Passes::Two
    }

    async fn open<S, D>(
        &self,
        mut input: FormatInput<'_, S>,
        declarations: D,
    ) -> Result<OpenedDocument<Self::Items<S, D>>, FormatError>
    where
        S: DocumentBytes + 'static,
        D: DeclarationContext + 'static,
    {
        let declared = Self::reader(&mut input)
            .await?
            .declared_properties(Self::DECLARATIONS)
            .await
            .map_err(Self::error)?;
        let scope = input.location().iri().clone();
        let reader = Self::reader(&mut input)
            .await?
            .with_declared_properties(Self::EXPRESSIONS, Some(scope), declared)
            .with_declaration_context(declarations);
        // Boxed, because `try_unfold` moves its state at every event.
        let events = stream::try_unfold(Box::new(reader), async |mut reader| {
            Ok(Self::next(&mut reader).await?.map(|event| (event, reader)))
        });
        OpenedDocument::from_events(Box::pin(events) as _).await
    }

    async fn summarize<S: DocumentBytes + 'static>(
        &self,
        mut input: FormatInput<'_, S>,
    ) -> Result<DocumentSummary<DeclarationFacts>, FormatError> {
        Self::summary(&mut input).await
    }

    async fn name<S: DocumentBytes + 'static>(
        &self,
        mut input: FormatInput<'_, S>,
    ) -> Result<Option<OntologyId>, FormatError> {
        let mut reader = Self::reader(&mut input).await?;
        Ok(match Self::next(&mut reader).await? {
            Some(DocumentEvent::Ontology(id)) => Some(id),
            _ => None,
        })
    }

    async fn declared_kinds<S: DocumentBytes + 'static>(
        &self,
        mut input: FormatInput<'_, S>,
        term: &Iri<String>,
    ) -> Result<EntityKinds, FormatError> {
        let summary = Self::summary(&mut input).await?;
        Ok(summary.declarations().kinds_of(term))
    }
}
