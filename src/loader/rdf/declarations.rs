//! The entities an RDF document declares (Mapping Table 7).

use owl_structural_model::{DeclarationFacts, Entity};
use rdf_structural_model::{Subject, Term};

use super::{graph::DocumentGraph, vocabulary::DeclarationType};

/// Reads the declarations of one document graph.
pub(super) struct GraphDeclarations;

impl GraphDeclarations {
    /// Every `rdf:type` triple of a named subject, other than the ontology
    /// node, whose object is a declaration type.
    pub(super) fn read(graph: &DocumentGraph, header: &Subject) -> DeclarationFacts {
        let mut facts = DeclarationFacts::new();
        for triple in graph.triples() {
            let (Subject::Iri(entity), Term::Iri(kind)) = (triple.subject(), triple.object())
            else {
                continue;
            };
            if triple.subject() == header
                || triple.predicate().as_str() != DeclarationType::RDF_TYPE
            {
                continue;
            }
            if let Some(kind) = DeclarationType::kind_of(kind.as_str()) {
                facts.declare(&Entity::new(kind, entity.clone()));
            }
        }
        facts
    }
}

#[cfg(test)]
mod tests {
    use iri_rfc3987::Iri;
    use owl_structural_model::{EntityKind, EntityKinds};
    use rdf_structural_model::{Subject, Term, Triple};

    use super::{DocumentGraph, GraphDeclarations};

    fn iri(value: &str) -> Iri<String> {
        Iri::parse_owned(value.to_owned()).unwrap()
    }

    #[test]
    fn reads_declaration_types_of_named_subjects() {
        let mut graph = DocumentGraph::default();
        let ontology = Subject::Iri(iri("http://example.org/o"));
        let rdf_type = iri("http://www.w3.org/1999/02/22-rdf-syntax-ns#type");
        let typed = |subject: &str, object: &str| {
            Triple::new(
                Subject::Iri(iri(subject)),
                rdf_type.clone(),
                Term::Iri(iri(object)),
            )
        };
        graph.insert(typed(
            "http://example.org/o",
            "http://www.w3.org/2002/07/owl#Ontology",
        ));
        graph.insert(typed(
            "http://example.org/p",
            "http://www.w3.org/2002/07/owl#ObjectProperty",
        ));
        graph.insert(typed(
            "http://example.org/p",
            "http://www.w3.org/2002/07/owl#Class",
        ));
        graph.insert(typed("http://example.org/x", "http://example.org/C"));
        let facts = GraphDeclarations::read(&graph, &ontology);
        assert_eq!(facts.len(), 1);
        assert_eq!(
            facts.kinds_of(&iri("http://example.org/p")),
            EntityKinds::empty()
                .with(EntityKind::ObjectProperty)
                .with(EntityKind::Class)
        );
    }
}
