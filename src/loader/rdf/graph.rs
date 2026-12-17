//! An indexed in-memory RDF graph of one ontology document.

use std::collections::HashMap;

use owl_rdf_mapping::{Pattern, RdfRead, TripleCursor};
use rdf_structural_model::{Subject, Term, Triple};

/// A term larger than the mapper's `max_term_bytes` bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("RDF term of {bytes} bytes exceeds the mapper's {limit}-byte bound")]
pub(super) struct OversizedTerm {
    bytes: usize,
    limit: usize,
}

/// The distinct triples of one document, indexed by subject, object and
/// predicate.
#[derive(Debug, Default)]
pub(super) struct DocumentGraph {
    // bounded: one ontology document, never the closure.
    triples: Vec<Triple>,
    by_subject: HashMap<Subject, Vec<usize>>,
    by_object: HashMap<Term, Vec<usize>>,
    by_predicate: HashMap<String, Vec<usize>>,
}

impl DocumentGraph {
    /// Add a triple unless it is already present.
    pub(super) fn insert(&mut self, triple: Triple) {
        if self.contains(&triple) {
            return;
        }
        let row = self.triples.len();
        self.by_subject
            .entry(triple.subject().clone())
            .or_default()
            .push(row);
        self.by_object
            .entry(triple.object().clone())
            .or_default()
            .push(row);
        self.by_predicate
            .entry(triple.predicate().as_str().to_owned())
            .or_default()
            .push(row);
        self.triples.push(triple);
    }

    pub(super) fn contains(&self, triple: &Triple) -> bool {
        self.by_subject
            .get(triple.subject())
            .is_some_and(|rows| rows.iter().any(|&row| &self.triples[row] == triple))
    }

    /// The triple at `row`, in insertion order.
    pub(super) fn row(&self, row: usize) -> Option<&Triple> {
        self.triples.get(row)
    }

    /// Every triple in insertion order.
    pub(super) fn triples(&self) -> impl Iterator<Item = &Triple> {
        self.triples.iter()
    }

    fn candidates(&self, pattern: &Pattern) -> Candidates<'_> {
        let rows = if let Some(subject) = &pattern.subject {
            self.by_subject.get(subject)
        } else if let Some(object) = &pattern.object {
            self.by_object.get(object)
        } else if let Some(predicate) = &pattern.predicate {
            self.by_predicate.get(predicate.as_str())
        } else {
            return Candidates::All(self.triples.len());
        };
        Candidates::Rows(rows.map_or(&[], Vec::as_slice))
    }
}

enum Candidates<'a> {
    Rows(&'a [usize]),
    All(usize),
}

impl Candidates<'_> {
    fn get(&self, position: usize) -> Option<usize> {
        match self {
            Self::Rows(rows) => rows.get(position).copied(),
            Self::All(count) => (position < *count).then_some(position),
        }
    }
}

/// Pulls matching rows one at a time without collecting them.
pub(super) struct GraphCursor<'a> {
    graph: &'a DocumentGraph,
    candidates: Candidates<'a>,
    pattern: Pattern,
    next: usize,
    max_term_bytes: usize,
}

impl GraphCursor<'_> {
    fn pull(&mut self) -> Result<Option<Triple>, OversizedTerm> {
        while let Some(row) = self.candidates.get(self.next) {
            self.next += 1;
            let triple = &self.graph.triples[row];
            if self.pattern.matches(triple) {
                let bytes = TermBytes::largest(triple);
                if bytes > self.max_term_bytes {
                    return Err(OversizedTerm {
                        bytes,
                        limit: self.max_term_bytes,
                    });
                }
                return Ok(Some(triple.clone()));
            }
        }
        Ok(None)
    }
}

impl TripleCursor for GraphCursor<'_> {
    type Error = OversizedTerm;

    async fn next(&mut self) -> Result<Option<Triple>, Self::Error> {
        self.pull()
    }
}

impl RdfRead for DocumentGraph {
    type Error = OversizedTerm;
    type Cursor<'a> = GraphCursor<'a>;

    async fn query(
        &self,
        pattern: Pattern,
        max_term_bytes: usize,
    ) -> Result<Self::Cursor<'_>, Self::Error> {
        Ok(GraphCursor {
            graph: self,
            candidates: self.candidates(&pattern),
            pattern,
            next: 0,
            max_term_bytes,
        })
    }
}

/// The content size of a triple's largest term, in UTF-8 bytes.
struct TermBytes;

impl TermBytes {
    fn largest(triple: &Triple) -> usize {
        let subject = match triple.subject() {
            Subject::Iri(iri) => iri.as_str().len(),
            Subject::BlankNode(blank) => blank.label().len(),
            Subject::Extension(never) => match *never {},
        };
        let object = match triple.object() {
            Term::Iri(iri) => iri.as_str().len(),
            Term::BlankNode(blank) => blank.label().len(),
            Term::Literal(literal) => {
                literal.lexical().len() + literal.metadata().datatype().as_str().len()
            }
            Term::Triple(_) => usize::MAX,
            Term::Extension(never) => match *never {},
        };
        subject.max(object).max(triple.predicate().as_str().len())
    }
}
