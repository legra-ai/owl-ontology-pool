//! The RDF vocabulary of OWL declarations.

use owl_structural_model::EntityKind;

/// The `rdf:type` objects that declare an entity (Mapping Table 7).
pub(super) struct DeclarationType;

impl DeclarationType {
    pub(super) const RDF_TYPE: &'static str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

    const TYPES: [(&'static str, EntityKind); 6] = [
        ("http://www.w3.org/2002/07/owl#Class", EntityKind::Class),
        (
            "http://www.w3.org/2002/07/owl#ObjectProperty",
            EntityKind::ObjectProperty,
        ),
        (
            "http://www.w3.org/2002/07/owl#DatatypeProperty",
            EntityKind::DataProperty,
        ),
        (
            "http://www.w3.org/2002/07/owl#AnnotationProperty",
            EntityKind::AnnotationProperty,
        ),
        (
            "http://www.w3.org/2002/07/owl#NamedIndividual",
            EntityKind::NamedIndividual,
        ),
        (
            "http://www.w3.org/2000/01/rdf-schema#Datatype",
            EntityKind::Datatype,
        ),
    ];

    /// The kind an `rdf:type` object declares, if it declares one.
    pub(super) fn kind_of(object: &str) -> Option<EntityKind> {
        Self::TYPES
            .iter()
            .find(|(iri, _)| *iri == object)
            .map(|(_, kind)| *kind)
    }

    /// The `rdf:type` object that declares `kind`.
    pub(super) fn iri_of(kind: EntityKind) -> &'static str {
        Self::TYPES
            .iter()
            .find(|(_, declared)| *declared == kind)
            .map_or_else(
                || unreachable!("every kind has a declaration type"),
                |(iri, _)| iri,
            )
    }
}
