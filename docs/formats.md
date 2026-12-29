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

## A format for a codec that gives axioms

This is complete, and the tests of this library use it. Copy it and change the
reader for another codec that gives axioms. `owl_xml.rs`
[next to it](https://github.com/legra-ai/owl-ontology-pool/tree/main/tests/common/formats)
shows how little differs.

<!-- excerpt of tests/common/formats/functional.rs -->
```rust,ignore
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
```

The codec decides the rest: which encodings it reads, how large a token may be,
and what its errors say. Turn its error into `FormatError::decode(error)`, with
the place in the document if the codec tells it. The pool adds the file.

## A format for a codec that gives triples

RDF spreads one axiom over several triples.
[`owl-rdf-mapping`](https://crates.io/crates/owl-rdf-mapping), with its feature
`format`, makes axioms of them: `RdfDocument` does it for the triples of any
codec. The file
[`rdf.rs`](https://github.com/legra-ai/owl-ontology-pool/blob/main/tests/common/formats/rdf.rs)
is a complete example with RDF/XML, Turtle, N-Triples and JSON-LD. Another syntax,
such as Notation3 or RDFa, is one more `TripleSource` there.

## A format that leaves something out

If a format leaves out a part of the document, such as the statements of named
graphs, it says so: `OpenedDocument::with_passed_over`, and `DocumentSummary` has
the same function. The resolution then
[reports it](resolution.md#documents-that-were-not-read-completely).

## A format that reads the document twice

In the Manchester syntax and in OBO a property can be declared after its use, so
a program has to look for the declarations first. Such a format answers
`Passes::Two` from `OntologyFormat::passes` and calls `FormatInput::read` twice.
[`manchester.rs`](https://github.com/legra-ai/owl-ontology-pool/blob/main/tests/common/formats/manchester.rs)
is a complete example.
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
let formats = RdfFormat::<TurtleSource>::default().sharing(memory, open_documents);
```

`RdfFormat` in `rdf.rs` calls `Limits::within` of `owl-rdf-mapping` with the
share. An axiom that needs more is an error of the kind `FormatErrorKind::Limit`,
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
refused statement is handed to your `RefusalObserver` before it is skipped. You
give this to your format, which passes it to `RdfDocument::open`.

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
