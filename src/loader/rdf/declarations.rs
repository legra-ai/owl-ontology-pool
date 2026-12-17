//! The entities an RDF document declares (Mapping Table 7).

use owl_structural_model::{DeclarationFacts, Entity};
use rdf_structural_model::{Subject, Term, Triple};

use super::vocabulary::DeclarationType;

/// Collects a document's declarations as its triples are read.
#[derive(Debug, Default)]
pub(super) struct DeclarationCollector {
    facts: DeclarationFacts,
}

impl DeclarationCollector {
    /// Record `triple` if it is an `rdf:type` triple of a named subject
    /// whose object is a declaration type.
    pub(super) fn observe(&mut self, triple: &Triple) {
        let (Subject::Iri(entity), Term::Iri(kind)) = (triple.subject(), triple.object()) else {
            return;
        };
        if triple.predicate().as_str() != DeclarationType::RDF_TYPE {
            return;
        }
        if let Some(kind) = DeclarationType::kind_of(kind.as_str()) {
            self.facts.declare(&Entity::new(kind, entity.clone()));
        }
    }

    pub(super) fn into_facts(self) -> DeclarationFacts {
        self.facts
    }
}

#[cfg(test)]
mod tests {
    use iri_rfc3987::Iri;
    use owl_structural_model::{EntityKind, EntityKinds};
    use rdf_structural_model::{Subject, Term, Triple};

    use super::DeclarationCollector;

    fn iri(value: &str) -> Iri<String> {
        Iri::parse_owned(value.to_owned()).unwrap()
    }

    #[test]
    fn reads_declaration_types_of_named_subjects() {
        let rdf_type = iri("http://www.w3.org/1999/02/22-rdf-syntax-ns#type");
        let typed = |subject: &str, object: &str| {
            Triple::new(
                Subject::Iri(iri(subject)),
                rdf_type.clone(),
                Term::Iri(iri(object)),
            )
        };
        let mut collector = DeclarationCollector::default();
        for triple in [
            typed(
                "http://example.org/o",
                "http://www.w3.org/2002/07/owl#Ontology",
            ),
            typed(
                "http://example.org/p",
                "http://www.w3.org/2002/07/owl#ObjectProperty",
            ),
            typed(
                "http://example.org/p",
                "http://www.w3.org/2002/07/owl#Class",
            ),
            typed("http://example.org/x", "http://example.org/C"),
        ] {
            collector.observe(&triple);
        }
        let facts = collector.into_facts();
        assert_eq!(facts.len(), 1);
        assert_eq!(
            facts.kinds_of(&iri("http://example.org/p")),
            EntityKinds::empty()
                .with(EntityKind::ObjectProperty)
                .with(EntityKind::Class)
        );
    }
}
