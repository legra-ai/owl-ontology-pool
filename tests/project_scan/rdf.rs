//! Reading the names of RDF documents.

use owl_ontology_pool::{
    HeaderLimit, LoaderError, LocalLoader, ProjectDiagnostic, ProjectOntologies,
};
use owl_structural_model::OntologyLoader;

use super::{
    common::{EX, Fixture, formats, import, iri},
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
    let scan = ProjectOntologies::within(fixture.path(), formats())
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
    // There is no format for this one.
    fixture.write("notation.n3", "@prefix : <http://example.org/> .");
    fixture.write("notes.txt", "not an ontology");
    fixture.write(
        "good.ttl",
        &format!("{PREFIXES}<{EX}good> a owl:Ontology .\n"),
    );
    let scan = ProjectOntologies::within(fixture.path(), formats())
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
    assert_eq!(unread, ["broken.ttl", "notation.n3"]);
}

#[tokio::test]
async fn a_large_data_file_is_read_up_to_the_limit_and_named() {
    let fixture = Fixture::new();
    let data = format!("<{EX}a> <{EX}b> <{EX}c> .\n").repeat(100);
    let header = format!("<{EX}late> a <http://www.w3.org/2002/07/owl#Ontology> .\n");
    let file = fixture.write("data.ttl", &format!("{data}{header}"));
    let project = ProjectOntologies::within(fixture.path(), formats());

    let small = project.with_header_limit(HeaderLimit::bytes(1000));
    let scan = small.scan().await.unwrap();
    assert_eq!(scan.ontologies().len(), 0);
    let found: Vec<_> = scan.diagnostics().collect();
    match found.as_slice() {
        [ProjectDiagnostic::HeaderBeyondLimit { path, limit }] => {
            assert_eq!((&**path, limit.get()), (file.as_path(), 1000));
        }
        other => panic!("expected HeaderBeyondLimit, got {other:?}"),
    }
    let loader = LocalLoader::reading(formats()).project(small).build();
    match loader.locate(&import("late")).await {
        Err(LoaderError::NotFoundAmongUnreadable { unreadable, .. }) => {
            assert_eq!(unreadable, [file]);
        }
        other => panic!("expected NotFoundAmongUnreadable, got {other:?}"),
    }

    // The default limit is far beyond this file.
    let scan = project.scan().await.unwrap();
    assert_eq!(scan.candidates(&import("late")).len(), 1);
    assert_eq!(scan.diagnostics().len(), 0);
}

#[tokio::test]
async fn a_header_within_the_limit_is_found_in_every_syntax() {
    let fixture = Fixture::new();
    let filler = "x".repeat(50_000);
    fixture.write(
        "a.ttl",
        &format!("{PREFIXES}<{EX}a> a owl:Ontology .\n<{EX}C> a owl:Class .\n# {filler}\n"),
    );
    fixture.write(
        "b.ofn",
        &format!("Ontology(<{EX}b>\nDeclaration(Class(<{EX}C>))\n# {filler}\n)"),
    );
    let project = ProjectOntologies::within(fixture.path(), formats());
    let scan = project
        .with_header_limit(HeaderLimit::bytes(10_000))
        .scan()
        .await
        .unwrap();
    assert_eq!(files(&fixture, &scan), ["a.ttl", "b.ofn"]);
}
