//! A complete format for codecs that give triples: `RdfFormat` is the same for
//! all of them, and a `TripleSource` is what differs.

use std::num::{NonZeroU64, NonZeroUsize};

use futures_util::{Stream, stream};
use iri_rfc3987::Iri;
use owl_rdf_mapping::{Limits, MappedItems, MappingRefusals, RdfDocument};
use owl_structural_model::{
    DeclarationContext, DeclarationFacts, DocumentBytes, DocumentSummary, DocumentSyntax,
    EntityKinds, FormatError, FormatInput, MemoryBudget, OntologyFormat, OntologyId,
    OpenedDocument,
};
use rdf_jsonld_codec::{JsonLdReader, ReadOptions};
use rdf_structural_model::{DatasetItem, GraphName, Quad, Triple};
use rdf_turtle_codec::{RdfVersion, ReadLimits, Syntax, TurtleReader};
use rdf_xml_codec::{Config, RdfXmlReader};
use tokio::io::BufReader;

/// Reads the triples of a document's default graph: only they are the
/// ontology.
pub trait TripleSource: Send + Sync {
    fn reads(syntax: DocumentSyntax) -> bool;

    fn triples<S: DocumentBytes + 'static>(
        input: &mut FormatInput<'_, S>,
    ) -> impl Future<
        Output = Result<
            impl Stream<Item = Result<Triple, FormatError>> + Send + use<Self, S>,
            FormatError,
        >,
    > + Send;
}

/// The ontologies of one RDF syntax.
#[derive(Debug, Clone, Default)]
pub struct RdfFormat<T> {
    refusals: MappingRefusals,
    limits: Limits,
    source: std::marker::PhantomData<fn() -> T>,
}

impl<T> RdfFormat<T> {
    /// What happens to a statement without a meaning in OWL 2; it is an error
    /// by default.
    pub fn with_refusals(refusals: MappingRefusals) -> Self {
        Self {
            refusals,
            limits: Limits::default(),
            source: std::marker::PhantomData,
        }
    }

    /// Lets the mapping use `memory` for the axioms that it makes. While a
    /// document is read, one axiom of it is made at a time, so a program that
    /// has `documents` open at once gives each its share.
    pub fn sharing(self, memory: MemoryBudget, documents: NonZeroU64) -> Self {
        let share = memory.limit().get() / documents;
        Self {
            limits: Limits::within(MemoryBudget::bytes(share)),
            ..self
        }
    }
}

impl<T: TripleSource> OntologyFormat for RdfFormat<T> {
    type Items<S, D>
        = MappedItems
    where
        S: DocumentBytes + 'static,
        D: DeclarationContext + 'static;

    fn reads(&self, syntax: DocumentSyntax) -> bool {
        T::reads(syntax)
    }

    async fn open<S, D>(
        &self,
        mut input: FormatInput<'_, S>,
        declarations: D,
    ) -> Result<OpenedDocument<MappedItems>, FormatError>
    where
        S: DocumentBytes + 'static,
        D: DeclarationContext + 'static,
    {
        let triples = T::triples(&mut input).await?;
        let document = RdfDocument::read_within(triples, input.location(), self.limits).await?;
        Ok(document.open(&self.refusals, declarations))
    }

    async fn summarize<S: DocumentBytes + 'static>(
        &self,
        mut input: FormatInput<'_, S>,
    ) -> Result<DocumentSummary<DeclarationFacts>, FormatError> {
        let triples = T::triples(&mut input).await?;
        let document = RdfDocument::read_within(triples, input.location(), self.limits).await?;
        Ok(document.into_summary())
    }

    async fn name<S: DocumentBytes + 'static>(
        &self,
        mut input: FormatInput<'_, S>,
    ) -> Result<Option<OntologyId>, FormatError> {
        RdfDocument::name(T::triples(&mut input).await?).await
    }

    async fn declared_kinds<S: DocumentBytes + 'static>(
        &self,
        mut input: FormatInput<'_, S>,
        term: &Iri<String>,
    ) -> Result<EntityKinds, FormatError> {
        RdfDocument::declared_kinds(T::triples(&mut input).await?, term).await
    }
}

/// RDF/XML.
#[derive(Debug, Clone, Copy, Default)]
pub struct RdfXmlSource;

impl TripleSource for RdfXmlSource {
    fn reads(syntax: DocumentSyntax) -> bool {
        syntax == DocumentSyntax::RdfXml
    }

    async fn triples<S: DocumentBytes + 'static>(
        input: &mut FormatInput<'_, S>,
    ) -> Result<impl Stream<Item = Result<Triple, FormatError>> + Send + use<S>, FormatError> {
        let iri = input.location().iri().clone();
        let config = Config::new(iri.clone(), iri, input.held_bytes());
        let reader = RdfXmlReader::new(BufReader::new(input.read().await?), config);
        // Boxed, because `try_unfold` moves its state at every triple.
        Ok(stream::try_unfold(
            Box::new(reader),
            async |mut reader| match reader.next_triple().await {
                Ok(triple) => Ok(triple.map(|triple| (triple, reader))),
                Err(error) => Err(FormatError::decode(error).at(reader.error_position())),
            },
        ))
    }
}

/// Turtle, and N-Triples, which is a part of it.
#[derive(Debug, Clone, Copy, Default)]
pub struct TurtleSource;

impl TurtleSource {
    const LIMITS: ReadLimits = ReadLimits {
        token_bytes: NonZeroUsize::new(1 << 20).expect("1 MiB is not zero"),
        prefixes: 4096,
    };
}

impl TripleSource for TurtleSource {
    fn reads(syntax: DocumentSyntax) -> bool {
        matches!(syntax, DocumentSyntax::Turtle | DocumentSyntax::NTriples)
    }

    async fn triples<S: DocumentBytes + 'static>(
        input: &mut FormatInput<'_, S>,
    ) -> Result<impl Stream<Item = Result<Triple, FormatError>> + Send + use<S>, FormatError> {
        let iri = input.location().iri().clone();
        let bytes = BufReader::new(input.read().await?);
        let (syntax, version) = (Syntax::Turtle, RdfVersion::V12);
        let reader = TurtleReader::new(bytes, syntax, version, iri.clone(), Self::LIMITS)
            .with_base(iri)
            .map_err(FormatError::decode)?;
        Ok(stream::try_unfold(Box::new(reader), async |mut reader| {
            loop {
                match reader.next_item().await {
                    Ok(Some(DatasetItem::Quad(quad))) => {
                        return Ok(Some((quad.into_parts().0, reader)));
                    }
                    // A prefix or a base.
                    Ok(Some(_)) => {}
                    Ok(None) => return Ok(None),
                    Err(error) => {
                        return Err(FormatError::decode(error).at(reader.error_position()));
                    }
                }
            }
        }))
    }
}

/// JSON-LD, without contexts from elsewhere.
#[derive(Debug, Clone, Copy, Default)]
pub struct JsonLdSource;

impl TripleSource for JsonLdSource {
    fn reads(syntax: DocumentSyntax) -> bool {
        syntax == DocumentSyntax::JsonLd
    }

    async fn triples<S: DocumentBytes + 'static>(
        input: &mut FormatInput<'_, S>,
    ) -> Result<impl Stream<Item = Result<Triple, FormatError>> + Send + use<S>, FormatError> {
        let iri = input.location().iri().clone();
        let options = ReadOptions {
            base: Some(iri.clone()),
            max_bytes: input.held_bytes().get(),
            ..ReadOptions::new(iri)
        };
        let bytes = BufReader::new(input.read().await?);
        let reader = JsonLdReader::new(bytes, options).map_err(FormatError::decode)?;
        Ok(stream::try_unfold(Box::new(reader), async |mut reader| {
            loop {
                match reader
                    .next_quad()
                    .await
                    .map(|quad| quad.map(Quad::into_parts))
                {
                    Ok(Some((triple, GraphName::Default))) => return Ok(Some((triple, reader))),
                    // Of a named graph.
                    Ok(Some(_)) => {}
                    Ok(None) => return Ok(None),
                    Err(error) => {
                        return Err(FormatError::decode(error).at(reader.error_position()));
                    }
                }
            }
        }))
    }
}
