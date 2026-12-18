//! Body order for a document whose ontology node also yields axioms.

use owl_structural_model::{Axiom, DocumentItem};
use rdf_structural_model::Subject;

/// Orders the items the mapper reads from the ontology node.
///
/// The registry contract places every ontology annotation before the first
/// axiom. The mapper serves the ontology node's triples first, in index
/// order, and a triple of that node that is not an import or an annotation
/// (the ontology IRI punned as an individual, for example) is read as an
/// axiom between its annotations. Such axioms are held back until the scan
/// leaves the node.
#[derive(Debug, Default)]
pub(super) struct OntologyNode {
    subject: Option<Subject>,
    // bounded: the axioms whose main triple is a triple of the ontology
    // node itself, a subset of the document's index already in memory.
    held: Vec<Axiom>,
    left: bool,
}

impl OntologyNode {
    /// Record the subject of the document's ontology header.
    pub(super) fn found(&mut self, subject: &Subject) {
        if self.subject.is_none() {
            self.subject = Some(subject.clone());
        }
    }

    /// Whether `root` is a triple of the ontology node.
    pub(super) fn owns(&self, root: &Subject) -> bool {
        self.subject.as_ref() == Some(root)
    }

    /// Place an axiom read from `root`: `None` when it is held back behind
    /// the node's remaining annotations.
    pub(super) fn place(&mut self, root: &Subject, axiom: Axiom) -> Option<DocumentItem> {
        if !self.left && self.owns(root) {
            self.held.push(axiom);
            None
        } else {
            Some(DocumentItem::Axiom(axiom))
        }
    }

    /// The scan reached `root`: the held axioms, once the header was found
    /// and `root` is another node's triple.
    pub(super) fn leave_at(&mut self, root: &Subject) -> Vec<Axiom> {
        if self.left || self.subject.is_none() || self.owns(root) {
            Vec::new()
        } else {
            self.leave()
        }
    }

    /// The scan ended: the axioms still held.
    pub(super) fn leave(&mut self) -> Vec<Axiom> {
        self.left = true;
        std::mem::take(&mut self.held)
    }
}

#[cfg(test)]
mod tests {
    use iri_rfc3987::Iri;
    use owl_structural_model::{Axiom, DocumentItem, Entity};
    use rdf_structural_model::Subject;

    use super::OntologyNode;

    fn iri(suffix: &str) -> Iri<String> {
        Iri::parse_owned(format!("http://example.org/{suffix}")).unwrap()
    }

    fn axiom(suffix: &str) -> Axiom {
        Axiom::declaration(Entity::class(iri(suffix)))
    }

    #[test]
    fn axioms_of_the_ontology_node_wait_until_the_scan_leaves_it() {
        let (node, other) = (Subject::Iri(iri("o")), Subject::Iri(iri("A")));
        let mut order = OntologyNode::default();
        assert!(order.leave_at(&node).is_empty());
        order.found(&node);
        assert_eq!(order.place(&node, axiom("held")), None);
        assert!(order.leave_at(&node).is_empty());
        assert_eq!(order.leave_at(&other), [axiom("held")]);
        assert!(order.leave_at(&other).is_empty());
        assert_eq!(
            order.place(&other, axiom("A")),
            Some(DocumentItem::Axiom(axiom("A")))
        );
        assert!(order.leave().is_empty());
    }

    #[test]
    fn a_document_that_ends_on_its_ontology_node_still_yields_its_axioms() {
        let node = Subject::Iri(iri("o"));
        let mut order = OntologyNode::default();
        order.found(&node);
        assert_eq!(order.place(&node, axiom("held")), None);
        assert_eq!(order.leave(), [axiom("held")]);
    }
}
