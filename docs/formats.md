---
title: File formats
nav_order: 5
permalink: /formats/
---

# File formats

This library contains no parser and depends on no codec. It finds the files,
tells their syntax, and hands their bytes to a **format**: a value of your
program that implements
[`OntologyFormat`](https://docs.rs/owl-structural-model/latest/owl_structural_model/trait.OntologyFormat.html)
from `owl-structural-model`. So you choose the codecs and their versions, and
you compile only those you use.

Give one format, or several as a tuple. The first that reads the syntax gets the
document:

```rust,ignore
let loader = LocalLoader::reading((FunctionalFormat, OwlXmlFormat)).directory("ontologies").build();
```

## How a syntax is told

| Syntax | Extensions |
| --- | --- |
| OWL Functional-Style Syntax | `.ofn`, `.fss` (or `.owl` starting with `Prefix(`/`Ontology(`) |
| OWL/XML | `.owx` (or `.owl`/`.xml` with an `<Ontology>` root) |
| RDF/XML | `.rdf`, `.rdfs` (or `.owl`/`.xml` with `rdf:RDF`, or with an `owl:Ontology` root that has an attribute such as `rdf:about`) |
| Turtle, N-Triples | `.ttl`, `.nt` |
| JSON-LD | `.jsonld` |
| OWL/JSON | `.owj`, and `.owjl` for its line form |
| Manchester Syntax | `.omn` |
| Notation3 | `.n3` |
| OBO | `.obo` |
| RDFa in HTML | `.html`, `.htm`, `.xhtml`, but only when the file is named |

A `.rdf`, `.rdfs`, `.owl` or `.xml` file in UTF-16 is not recognized yet: its
first bytes tell the syntax, and they are read as UTF-8. Give an OWL/XML file in
UTF-16 the extension `.owx`.

**A syntax without a format** is an error, never a silent skip. Opening such a
file is `LoaderError::NoFormat`, which names the syntax and the extension. A scan
of a project lists the file with that error among its `diagnostics`.

**HTML pages are not searched for.** A scan of a folder passes over `.html`,
`.htm` and `.xhtml` files, also when you gave a format for RDFa, and does not list
them. Most pages in a project are documentation, and reading them all to find an
ontology would be slow and full of errors. A page that you name is read as RDFa:
by its `file:` IRI, or because a catalog says that an import is there. So if an
ontology in a page is not found, add the page to a catalog.

## The formats of the codecs

Each of these has a format in its feature `format`. Take the codecs that you need:

| Syntax | Crate | Format |
| --- | --- | --- |
| Functional-Style Syntax | `owl-functional-codec` | `FunctionalFormat` |
| Manchester Syntax | `owl-manchester-codec` | `ManchesterFormat` |
| OWL/JSON | `owl-json-codec` | `OwlJsonFormat` |
| RDF/XML | `rdf-xml-codec` | `RdfFormat::new(RdfXmlFormat)` |
| Turtle | `rdf-turtle-codec` | `RdfFormat::new(TurtleFormat)` |
| N-Triples | `rdf-line-codec` | `RdfFormat::new(NTriplesFormat)` |
| JSON-LD | `rdf-jsonld-codec` | `RdfFormat::new(JsonLdFormat)` |
| Notation3 | `rdf-n3-codec` | `RdfFormat::new(N3Format)` |
| RDFa | `rdf-rdfa-codec` | `RdfFormat::new(RdfaFormat)` |
| OBO | `owl-obo-codec` | `OboFormat` |

An OBO document can use a relation that only one of its imports declares.
`OboFormat` cannot ask the imports yet, so it refuses such a document with an error
that names the relation.

RDF spreads one axiom over several triples. The codec gives the triples, and
[`RdfFormat`](https://docs.rs/owl-rdf-mapping/latest/owl_rdf_mapping/struct.RdfFormat.html)
of `owl-rdf-mapping`, in its feature `format`, makes axioms of them.
[The tests of this library](https://github.com/legra-ai/owl-ontology-pool/blob/main/tests/common/formats/mod.rs)
put most of them in one tuple.

A codec that gives triples implements `TripleFormat` of `owl-structural-model`, and
one that gives axioms implements `OntologyFormat`.

## A format for a codec that has none

This is complete, and the tests of this library use it for OWL/XML. Copy it and
change the reader for another codec that gives axioms.

<!-- excerpt of tests/common/formats/owl_xml.rs -->
```rust,ignore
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
```

The codec decides the rest: which encodings it reads, how large a token may be,
and what its errors say. Turn its error into `FormatError::decode(error)`, with
the place in the document if the codec tells it. The pool adds the file.

## A format that leaves something out

If a format leaves out a part of the document, such as the statements of named
graphs, it says so: `OpenedDocument::with_passed_over`, and `DocumentSummary` has
the same function. What a format only knows after the last item it says in
`OntologyFormat::passed_over`; override it also in a format that hands the work to
another. The resolution then
[reports it](resolution.md#documents-that-were-not-read-completely).

## A format that reads the document twice

In the Manchester syntax and in OBO a property can be declared after its use, so
a program has to look for the declarations first. Such a format answers
`Passes::Two` from `OntologyFormat::passes` and calls `FormatInput::read` twice.
`ManchesterFormat` of `owl-manchester-codec` is an example.
The loader opens the file again for that. If the file was changed in between, the
result is an error of the kind `FormatErrorKind::Changed`, not a mix of the two.

## How much is held while reading

- **A format that gives axioms** reads the document as a stream. The header
  (ontology IRI, version IRI, imports) comes first; then one item is decoded
  each time the pool asks for the next. The pool promises no order: an RDF
  document may mix annotations and axioms.
- **`RdfDocument`** has to look up related triples, so it holds the triples of
  the document in a compact index while its items are produced one at a time. The
  index is dropped when the document has been read. Two documents are never held
  together by the loader.

## Memory for one axiom

An RDF format makes an axiom of many triples, so it needs memory for the axiom
that it is making: up to 64 MiB by default. This is not part of the pool's
budget. One document makes one axiom at a time. So a program that reads several
ontologies at once sets memory aside for this and gives each open document its
share:

```rust,ignore
let share = MemoryBudget::bytes(memory.limit().get() / open_documents);
let format = RdfFormat::new(TurtleFormat).with_limits(Limits::within(share));
```

`Limits` is a type of `owl-rdf-mapping`. An axiom that needs more is an error of the kind `FormatErrorKind::Limit`,
never left out.

## When the RDF mapping refuses a statement

`owl-rdf-mapping` refuses structures it does not support and axioms whose
properties are not typed. Types come from the document's own declarations
and from those of its imports closure, which the registry supplies as a
declaration context built from the pool's stubs: reading one document never
loads its imports. By default
(`MappingRefusals::Fail`) the first refusal ends the document with
an error of the kind `FormatErrorKind::Refused`. With
`MappingRefusals::Skip(tally)` refusals are counted by kind in the
`RefusalTally` and skipped. With `MappingRefusals::Observe(observer)` each
refused statement is handed to your `RefusalObserver` before it is skipped. Give
one of them to `RdfFormat::with_refusals`.

**Properties that nothing declares.** Many ontologies describe themselves with
properties such as `dct:title` and declare them nowhere. `RdfFormat` can read those as
annotation properties, with `with_undeclared_properties`. That is no rule of the W3C;
[`owl-rdf-mapping`](https://github.com/legra-ai/owl-rdf-mapping#properties-that-nothing-declares)
says when it does so. The pool lets every document know how its imports use such a
property, without loading them, so give all RDF formats of a loader the same choice.

**A missing import changes the meaning of statements.** Without the imports of
FIBO's `FBC/FunctionalEntities/MarketsIndividuals.rdf`, nothing says what kind
of property is used in 29,754 of its assertions. The OWL API then reads them as
annotations, and says nothing about it. This library refuses and reports them.
With all imports it refuses none.

Some errors are never skipped, whatever you choose:

- An axiom that needs more than the limits of the mapping allow. It may be
  valid, so the document ends with an error of the kind `FormatErrorKind::Limit`.
- An `owl:imports` whose object is no IRI. Without it the ontology would have
  one import fewer, and nobody would know. The document is refused with an error
  of the kind `FormatErrorKind::Refused`.

A missing or second header is not skipped either, because it is about the
document as a whole. An RDF document must type exactly one
node `owl:Ontology` as its header ([OWL 2 Mapping to RDF Graphs
§3.1.2](https://www.w3.org/TR/owl2-mapping-to-rdf/#Parsing_of_the_Ontology_Header_and_Declarations)):
a document with no header, or with two headers side by side, is refused with an
error of the kind `FormatErrorKind::Header`.
