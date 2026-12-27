//! Reading the names of RDF documents.

use owl_ontology_pool::{ProjectDiagnostic, ProjectOntologies};

use super::{
    common::{EX, Fixture, import, iri},
    files, relative,
};

const PREFIXES: &str = "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n";

#[tokio::test]
async fn a_document_is_read_no_further_than_its_header() {
    let fixture = Fixture::new();
    let header = format!("{PREFIXES}<{EX}o> a owl:Ontology ; owl:versionIRI <{EX}o/1> .\n");
    // What follows is no Turtle: reaching it would be an error.
    fixture.write("o.ttl", &format!("{header}<{EX}a> a owl:Class .\n%%%\n"));
    fixture.write(
        "p.rdf",
        &format!(
            "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" \
             xmlns:owl=\"http://www.w3.org/2002/07/owl#\">\
             <owl:Ontology rdf:about=\"{EX}p\"/><owl:Class rdf:about=\"{EX}C\"/></rdf:RDF>"
        ),
    );
    let scan = ProjectOntologies::within(fixture.path())
        .scan()
        .await
        .unwrap();
    assert_eq!(scan.diagnostics().len(), 0);
    let names: Vec<_> = scan
        .ontologies()
        .map(|it| {
            (
                it.id().ontology_iri().cloned(),
                it.id().version_iri().cloned(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [(Some(iri("o")), Some(iri("o/1"))), (Some(iri("p")), None)]
    );
    for name in ["o", "o/1"] {
        assert_eq!(scan.candidates(&import(name)).len(), 1, "{name}");
    }
}

#[tokio::test]
async fn data_is_passed_over_and_a_broken_file_is_a_diagnostic() {
    let fixture = Fixture::new();
    fixture.write("data.ttl", &format!("<{EX}a> <{EX}b> <{EX}c> .\n"));
    fixture.write("broken.ttl", "this is no Turtle");
    fixture.write("manchester.omn", "Ontology: <http://example.org/m>");
    fixture.write("notes.txt", "not an ontology");
    fixture.write(
        "good.ttl",
        &format!("{PREFIXES}<{EX}good> a owl:Ontology .\n"),
    );
    let scan = ProjectOntologies::within(fixture.path())
        .scan()
        .await
        .unwrap();
    assert_eq!(files(&fixture, &scan), ["good.ttl"]);
    let unread: Vec<_> = scan
        .diagnostics()
        .map(|diagnostic| {
            assert!(matches!(diagnostic, ProjectDiagnostic::Document { .. }));
            relative(&fixture, diagnostic.path().unwrap())
        })
        .collect();
    assert_eq!(unread, ["broken.ttl", "manchester.omn"]);
}
