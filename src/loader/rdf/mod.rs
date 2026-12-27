//! RDF syntaxes: one document's quads, reversed to ontology annotations
//! and axioms by the `owl-rdf-mapping` document reader.
//!
//! Each RDF document is read into a `MemoryQuadIndex` of its default graph:
//! the one bound the mapper inherently needs, one document and never the
//! closure. The mapper's `GraphDocumentReader` selects main triples itself,
//! reads the ontology header first, and yields ontology annotations and
//! axioms one at a time as the consumer pulls, in its own scan order: an
//! axiom read from the ontology node itself arrives between that node's
//! annotations, and is passed on where it arrives.
//!
//! Declarations made in the imports closure come from the registry's
//! declaration context, passed to the mapper as its `DeclarationLookup`
//! (see `lookup`).

mod declarations;
mod generator;
mod header;
mod index;
mod lookup;
mod mapping;
mod name;
mod ontology_node;
mod open;
mod read;
mod term;
mod vocabulary;

pub(super) use name::RdfName;
pub(super) use open::RdfDocument;
pub(super) use term::RdfTerm;
