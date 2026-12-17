//! A document graph that also answers typing probes from the imports
//! closure.
//!
//! `owl-rdf-mapping` 0.0.20 reads an entity's declarations as the
//! `rdf:type` triples of the selected graph. Declarations made in imported
//! ontologies come from the registry's [`DeclarationContext`]: a query for
//! the `rdf:type` triples of a named subject also yields one triple per kind
//! the context declares, unless the document states it itself. Nothing is
//! copied into the graph, and only the queried IRI is looked up.

use iri_rfc3987::Iri;
use owl_rdf_mapping::{Pattern, RdfRead, TripleCursor};
use owl_structural_model::{DeclarationContext, DeclarationLookupError};
use rdf_structural_model::{Subject, Term, Triple};

use super::{
    graph::{DocumentGraph, GraphCursor, OversizedTerm},
    vocabulary::DeclarationType,
};

/// Why reading the typed graph failed.
#[derive(Debug, thiserror::Error)]
pub(super) enum GraphAccessError {
    /// A term exceeds the mapper's bound.
    #[error(transparent)]
    Oversized(#[from] OversizedTerm),
    /// The declaration context failed.
    #[error(transparent)]
    Lookup(#[from] DeclarationLookupError),
}

/// One document graph and the declarations of its imports closure.
pub(super) struct TypedGraph<D> {
    graph: DocumentGraph,
    context: D,
}

impl<D: DeclarationContext> TypedGraph<D> {
    pub(super) fn new(graph: DocumentGraph, context: D) -> Self {
        Self { graph, context }
    }

    pub(super) fn graph(&self) -> &DocumentGraph {
        &self.graph
    }

    /// The typing triples the context adds for `pattern`.
    async fn imported_types(&self, pattern: &Pattern) -> Result<Vec<Triple>, GraphAccessError> {
        let (Some(Subject::Iri(entity)), Some(predicate)) = (&pattern.subject, &pattern.predicate)
        else {
            return Ok(Vec::new());
        };
        if predicate.as_str() != DeclarationType::RDF_TYPE {
            return Ok(Vec::new());
        }
        let kinds = self.context.declared_kinds(entity).await?;
        // bounded: at most one triple per entity kind.
        let typed = kinds
            .iter()
            .map(|kind| {
                let object = Iri::parse_owned(DeclarationType::iri_of(kind).to_owned())
                    .expect("declaration types are absolute IRIs");
                Triple::new(
                    Subject::Iri(entity.clone()),
                    predicate.clone(),
                    Term::Iri(object),
                )
            })
            .filter(|triple| pattern.matches(triple) && !self.graph.contains(triple))
            .collect();
        Ok(typed)
    }
}

/// The document's matching rows, then the imported typing triples.
pub(super) struct TypedCursor<'a> {
    local: GraphCursor<'a>,
    imported: std::vec::IntoIter<Triple>,
}

impl TripleCursor for TypedCursor<'_> {
    type Error = GraphAccessError;

    async fn next(&mut self) -> Result<Option<Triple>, Self::Error> {
        if let Some(triple) = self.local.next().await? {
            return Ok(Some(triple));
        }
        Ok(self.imported.next())
    }
}

impl<D: DeclarationContext> RdfRead for TypedGraph<D> {
    type Error = GraphAccessError;
    type Cursor<'a>
        = TypedCursor<'a>
    where
        D: 'a;

    async fn query(
        &self,
        pattern: Pattern,
        max_term_bytes: usize,
    ) -> Result<Self::Cursor<'_>, Self::Error> {
        let imported = self.imported_types(&pattern).await?.into_iter();
        let local = self.graph.query(pattern, max_term_bytes).await?;
        Ok(TypedCursor { local, imported })
    }
}
