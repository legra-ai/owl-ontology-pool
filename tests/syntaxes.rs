//! Every enabled codec yields the same header and axioms for one ontology.

#![cfg(feature = "local-files")]
#![allow(
    dead_code,
    unused_imports,
    reason = "each selection of syntax features uses a subset"
)]

mod common;

use common::{EX, Fixture, drain, import, iri};
use owl_ontology_pool::MemoryBudget;
use owl_structural_model::{Axiom, OntologyRegistry};

/// Resolve `root` (which imports `b`) and return its axioms.
async fn root_axioms(fixture: &Fixture, root: &str) -> Vec<Axiom> {
    fixture.functional("b.ofn", "b", None, &[], &[]);
    let registry = fixture.registry(&common::pool(MemoryBudget::mebibytes(16)));
    let resolution = registry.resolve(&import(root)).await.unwrap();
    let root = resolution
        .graph()
        .root_component()
        .members()
        .next()
        .unwrap()
        .clone();
    assert_eq!(root.id().ontology_iri(), Some(&iri("x")));
    assert_eq!(root.id().version_iri(), Some(&iri("x/1")));
    assert_eq!(resolution.graph().components_in_dependency_order().len(), 2);
    let mut axioms = drain(registry.items(&root).await.unwrap()).await;
    axioms.sort_by_key(|axiom| format!("{axiom:?}"));
    axioms
}

fn functional() -> String {
    format!(
        "Prefix(:=<{EX}x#>)\nOntology(<{EX}x> <{EX}x/1>\nImport(<{EX}b>)\n\
         Declaration(Class(:A))\nDeclaration(Class(:B))\nSubClassOf(:B :A)\n)\n"
    )
}

#[cfg(feature = "owl-functional")]
#[tokio::test]
async fn functional_syntax() {
    let fixture = Fixture::new();
    fixture.write("x.ofn", &functional());
    assert_eq!(root_axioms(&fixture, "x").await.len(), 3);
}

#[cfg(all(feature = "owl-functional", feature = "owl-xml"))]
#[tokio::test]
async fn owl_xml_matches_functional() {
    let fixture = Fixture::new();
    fixture.write(
        "x.owx",
        &format!(
            "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" \
             ontologyIRI=\"{EX}x\" versionIRI=\"{EX}x/1\">\n<Import>{EX}b</Import>\n\
             <Declaration><Class IRI=\"{EX}x#A\"/></Declaration>\n\
             <Declaration><Class IRI=\"{EX}x#B\"/></Declaration>\n\
             <SubClassOf><Class IRI=\"{EX}x#B\"/><Class IRI=\"{EX}x#A\"/></SubClassOf>\n\
             </Ontology>\n"
        ),
    );
    let reference = Fixture::new();
    reference.write("x.ofn", &functional());
    assert_eq!(
        root_axioms(&fixture, "x").await,
        root_axioms(&reference, "x").await
    );
}

#[cfg(all(feature = "owl-functional", feature = "rdf-xml"))]
#[tokio::test]
async fn rdf_xml_matches_functional() {
    let fixture = Fixture::new();
    fixture.write(
        "x.rdf",
        &format!(
            "<?xml version=\"1.0\"?>\n<rdf:RDF \
             xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" \
             xmlns:rdfs=\"http://www.w3.org/2000/01/rdf-schema#\" \
             xmlns:owl=\"http://www.w3.org/2002/07/owl#\">\n\
             <owl:Ontology rdf:about=\"{EX}x\"><owl:versionIRI rdf:resource=\"{EX}x/1\"/>\
             <owl:imports rdf:resource=\"{EX}b\"/></owl:Ontology>\n\
             <owl:Class rdf:about=\"{EX}x#A\"/>\n\
             <owl:Class rdf:about=\"{EX}x#B\"><rdfs:subClassOf rdf:resource=\"{EX}x#A\"/></owl:Class>\n\
             </rdf:RDF>\n"
        ),
    );
    let reference = Fixture::new();
    reference.write("x.ofn", &functional());
    assert_eq!(
        root_axioms(&fixture, "x").await,
        root_axioms(&reference, "x").await
    );
}

/// OWL 2 Mapping to RDF Graphs §3.1.2 allows a document exactly one
/// ontology header. A document with two is refused when it is admitted,
/// whichever header its syntax happens to state first, and neither name
/// finds it: the error for both names the file.
#[cfg(feature = "turtle")]
#[tokio::test]
async fn a_turtle_document_with_two_headers_is_refused() {
    for (first, second) in [("x", "y"), ("y", "x")] {
        let fixture = Fixture::new();
        let file = fixture.write(
            "x.ttl",
            &format!(
                "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
                 <{EX}{first}> a owl:Ontology .\n<{EX}{second}> a owl:Ontology .\n\
                 <{EX}x#A> a owl:Class .\n"
            ),
        );
        let pool = common::pool(owl_ontology_pool::MemoryBudget::mebibytes(16));
        let registry = fixture.registry(&pool);
        let location = owl_ontology_pool::FileLocation::try_from_path(&file)
            .and_then(|file| file.location())
            .unwrap();
        let named = owl_structural_model::ImportIri::new(location.iri().clone());
        let failure = registry.resolve(&named).await.unwrap_err();
        assert!(
            matches!(
                failure,
                owl_structural_model::RegistryError::Source(
                    owl_ontology_pool::LoaderError::Header { .. }
                )
            ),
            "{failure:?}"
        );
        let failure = registry.resolve(&import("x")).await.unwrap_err();
        assert!(
            matches!(
                &failure,
                owl_structural_model::RegistryError::Source(
                    owl_ontology_pool::LoaderError::NotFoundAmongUnreadable { unreadable, .. }
                ) if *unreadable == [file]
            ),
            "{failure:?}"
        );
    }
}

#[cfg(all(feature = "owl-functional", feature = "turtle"))]
#[tokio::test]
async fn turtle_matches_functional() {
    let fixture = Fixture::new();
    fixture.write(
        "x.ttl",
        &format!(
            "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
             @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
             <{EX}x> a owl:Ontology ; owl:versionIRI <{EX}x/1> ; owl:imports <{EX}b> .\n\
             <{EX}x#A> a owl:Class .\n<{EX}x#B> a owl:Class ; rdfs:subClassOf <{EX}x#A> .\n"
        ),
    );
    let reference = Fixture::new();
    reference.write("x.ofn", &functional());
    assert_eq!(
        root_axioms(&fixture, "x").await,
        root_axioms(&reference, "x").await
    );
}

#[cfg(all(feature = "owl-functional", feature = "json-ld"))]
#[tokio::test]
async fn json_ld_matches_functional() {
    let fixture = Fixture::new();
    fixture.write(
        "x.jsonld",
        &format!(
            "{{\"@context\": {{\"owl\": \"http://www.w3.org/2002/07/owl#\", \
             \"rdfs\": \"http://www.w3.org/2000/01/rdf-schema#\"}},\n\
             \"@graph\": [\n\
             {{\"@id\": \"{EX}x\", \"@type\": \"owl:Ontology\", \
             \"owl:versionIRI\": {{\"@id\": \"{EX}x/1\"}}, \"owl:imports\": {{\"@id\": \"{EX}b\"}}}},\n\
             {{\"@id\": \"{EX}x#A\", \"@type\": \"owl:Class\"}},\n\
             {{\"@id\": \"{EX}x#B\", \"@type\": \"owl:Class\", \
             \"rdfs:subClassOf\": {{\"@id\": \"{EX}x#A\"}}}}\n]}}\n"
        ),
    );
    let reference = Fixture::new();
    reference.write("x.ofn", &functional());
    assert_eq!(
        root_axioms(&fixture, "x").await,
        root_axioms(&reference, "x").await
    );
}

/// RDF/XML needs no `rdf:RDF` around a single node.
#[cfg(all(feature = "owl-functional", feature = "rdf-xml"))]
#[tokio::test]
async fn rdf_xml_that_starts_with_the_ontology() {
    let fixture = Fixture::new();
    fixture.write(
        "x.owl",
        &format!(
            "<owl:Ontology rdf:about=\"{EX}x\" xmlns:owl=\"http://www.w3.org/2002/07/owl#\" \
             xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
             <owl:versionIRI rdf:resource=\"{EX}x/1\"/>\n\
             <owl:imports rdf:resource=\"{EX}b\"/>\n</owl:Ontology>\n"
        ),
    );
    assert!(root_axioms(&fixture, "x").await.is_empty());
}
