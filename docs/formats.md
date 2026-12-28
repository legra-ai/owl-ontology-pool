---
title: File formats
nav_order: 5
permalink: /formats/
---

# File formats

Each format is a Cargo feature, all enabled by default. Only crates from the
same family are used: no Java and no Oxigraph.

Every format feature also switches on `local-files`, the feature that holds
`LocalLoader` and `XmlCatalog`. With `default-features = false` and no
format named, none of this page is compiled: what remains is the generic
pool, for a loader of your own ([Reusing the pool](reuse.md)).

| Format | Extensions | Feature | Decoded by |
| --- | --- | --- | --- |
| OWL Functional-Style Syntax | `.ofn`, `.fss` (or `.owl` starting with `Prefix(`/`Ontology(`) | `owl-functional` | `owl-functional-codec` |
| OWL/XML | `.owx` (or `.owl`/`.xml` with an `<Ontology>` root) | `owl-xml` | `owl-xml-codec` |
| RDF/XML | `.rdf`, `.rdfs` (or `.owl`/`.xml` with `rdf:RDF`, or with an `owl:Ontology` root that has an attribute such as `rdf:about`) | `rdf-xml` | `rdf-xml-codec`, then `owl-rdf-mapping` |
| Turtle, N-Triples | `.ttl`, `.nt` | `turtle` | `rdf-turtle-codec`, then `owl-rdf-mapping` |
| Manchester Syntax | `.omn` | none | not supported: `UnsupportedSyntax` |
| JSON-LD | `.jsonld` | `json-ld` | `rdf-jsonld-codec`, then `owl-rdf-mapping` |

## Encodings

RDF/XML and OWL/XML files are read in the encoding that their byte order mark
or their XML declaration tells, such as ISO-8859-1, windows-1252 or UTF-16, and
else in UTF-8. The other formats are always in UTF-8. A byte that is wrong in
the encoding ends the document with `LoaderError::Decode`, which tells its
place.

A `.rdf`, `.rdfs`, `.owl` or `.xml` file in UTF-16 is not recognized yet: its
first bytes tell the format, and they are read as UTF-8. Give an OWL/XML file
in UTF-16 the extension `.owx`.

## How much is held while reading

- **Functional and OWL/XML** documents are read as a stream. The header
  (ontology IRI, version IRI, imports) comes first; then one item is decoded
  each time the pool asks for the next: the ontology's annotations, which
  both formats place before the axioms, then the axioms. (That order comes
  from these two grammars. The pool promises no order: an RDF document may
  mix annotations and axioms.)
- **RDF** documents (RDF/XML, Turtle, N-Triples, JSON-LD) are different. RDF spreads
  one axiom over several triples, and `owl-rdf-mapping` puts an axiom back
  together by looking up related triples. So each RDF document's triples are
  held in a compact quad index (`MemoryQuadIndex`) while the mapper's
  document reader selects main triples, reads the header first and produces
  the ontology annotations and the axioms; that one document's index is the
  bound. Ontology annotations are the annotation triples of the ontology
  node, with their `owl:Annotation` reifications as nested annotations.
  Items are still
  produced one at a time, and the index is dropped when the document has
  been read. Two documents are never held
  together by the loader.

## When the RDF mapping refuses a statement

`owl-rdf-mapping` refuses structures it does not support and axioms whose
properties are not typed. Types come from the document's own declarations
and from those of its imports closure, which the registry supplies as a
declaration context built from the pool's stubs: reading one document never
loads its imports. By default
(`MappingRefusals::Fail`) the first refusal ends the document with
`LoaderError::Refused`. With `MappingRefusals::Skip(tally)` refusals are
counted by kind in the `RefusalTally` and skipped. With
`MappingRefusals::Observe(observer)` each refused statement is handed to
your `RefusalObserver` before it is skipped: its document, the statement
itself, a `RefusalKind` and, when a declaration is missing or conflicting,
the IRI of the undeclared term. The observer decides what to keep.

Two things are never skipped, because they are about the document as a
whole and not about one statement. An RDF document must type exactly one
node `owl:Ontology` as its header ([OWL 2 Mapping to RDF Graphs
§3.1.2](https://www.w3.org/TR/owl2-mapping-to-rdf/#Parsing_of_the_Ontology_Header_and_Declarations)):
a document with no header, or with two headers side by side, is refused
with `LoaderError::Header` when it is admitted. A second header the
admission did not reach ends the read of the body with
`LoaderError::Decode`.
