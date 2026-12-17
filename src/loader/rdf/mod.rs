//! RDF syntaxes: one document's graph, reversed to axioms by
//! `owl-rdf-mapping`.
//!
//! `owl_rdf_mapping::read_axiom` reverses one axiom from its main triple by
//! pattern queries over the document's graph, so each RDF document's triples
//! are held, indexed, while its axioms are streamed. That graph is the one
//! bound the mapper inherently needs: one document, never the closure.
//! Axioms themselves are produced one at a time as the consumer pulls.
//!
//! Declarations made in the imports closure come from the registry's
//! declaration context, presented to the mapper as typing triples of the
//! graph (see `typed_graph`).

mod declarations;
mod graph;
mod header;
mod mapping;
mod open;
mod read;
mod typed_graph;
mod vocabulary;

pub(super) use open::RdfDocument;
