//! RDF syntaxes: one document's quads, reversed to ontology annotations
//! and axioms by the `owl-rdf-mapping` document reader.
//!
//! Each RDF document is read into a `MemoryQuadIndex` of its default graph:
//! the one bound the mapper inherently needs, one document and never the
//! closure. The mapper's `GraphDocumentReader` selects main triples itself,
//! reads the ontology header first, and yields the ontology annotations and
//! then the axioms one at a time as the consumer pulls.
//!
//! Declarations made in the imports closure come from the registry's
//! declaration context, passed to the mapper as its `DeclarationLookup`
//! (see `lookup`).

mod declarations;
mod generator;
mod header;
mod held;
mod index;
mod lookup;
mod mapping;
mod open;
mod read;
mod vocabulary;

pub(super) use open::RdfDocument;
