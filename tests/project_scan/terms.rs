//! Finding the ontology of a term without an import.

use futures_util::StreamExt;
use owl_ontology_pool::{ProjectOntologies, ProjectScan};
use owl_structural_model::{EntityKind, EntityKinds};

use super::{
    common::{Fixture, formats, iri},
    ontology, relative,
};

fn candidates(fixture: &Fixture, scan: &ProjectScan, term: &str) -> Vec<String> {
    scan.candidates_for_term(&iri(term))
        .map(|it| relative(fixture, it.path()))
        .collect()
}

#[tokio::test]
async fn the_namespace_of_a_term_names_its_ontology() {
    let fixture = Fixture::new();
    ontology(&fixture, "hash.ofn", "shop");
    ontology(&fixture, "copy.ofn", "shop");
    ontology(&fixture, "with-hash.ofn", "shop#");
    ontology(&fixture, "slash.ofn", "stock/");
    fixture.functional("versioned.ofn", "crew", Some("crew/2/"), &[], &[]);
    let scan = ProjectOntologies::within(fixture.path(), formats())
        .scan()
        .await
        .unwrap();
    assert_eq!(
        candidates(&fixture, &scan, "shop#Order"),
        ["with-hash.ofn", "copy.ofn", "hash.ofn"]
    );
    assert_eq!(candidates(&fixture, &scan, "stock/Item"), ["slash.ofn"]);
    assert_eq!(
        candidates(&fixture, &scan, "crew/2/Member"),
        ["versioned.ofn"]
    );
    assert!(candidates(&fixture, &scan, "elsewhere#Order").is_empty());
}

#[tokio::test]
async fn the_ontologies_that_declare_a_term_are_found_whatever_they_are_called() {
    let fixture = Fixture::new();
    let declares = |file: &str, name: &str, declarations: &str| {
        let text = format!("Ontology(<http://example.org/{name}>\n{declarations}\n)");
        fixture.write(file, &text);
    };
    let term = "<http://example.org/shop#isPlayedBy>";
    declares("a.ofn", "a", "");
    declares(
        "b.ofn",
        "b",
        &format!("Declaration(ObjectProperty({term}))"),
    );
    declares(
        "z.ofn",
        "shop",
        &format!("Declaration(ObjectProperty({term}))\nDeclaration(Class({term}))"),
    );
    // Its header can be read, its body cannot.
    declares(
        "c.ofn",
        "c",
        "Declaration(Class(<http://example.org/x>))\noops",
    );
    let scan = ProjectOntologies::within(fixture.path(), formats())
        .scan()
        .await
        .unwrap();
    let (formats, term) = (formats(), iri("shop#isPlayedBy"));
    let found: Vec<_> = scan
        .declaring_term(&formats, &term)
        .map(|found| {
            found
                .ok()
                .map(|(it, kinds)| (relative(&fixture, it.path()), kinds))
        })
        .collect()
        .await;
    let property = EntityKinds::empty().with(EntityKind::ObjectProperty);
    assert_eq!(
        found,
        [
            Some(("z.ofn".to_owned(), property.with(EntityKind::Class))),
            Some(("b.ofn".to_owned(), property)),
            None,
        ]
    );
}

#[tokio::test]
async fn rdf_documents_declare_terms_by_their_type() {
    let fixture = Fixture::new();
    fixture.write(
        "obo.ttl",
        "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
         @prefix ex: <http://example.org/> .\n\
         <http://example.org/bfo.owl> a owl:Ontology .\n\
         ex:BFO_1 a owl:DatatypeProperty . ex:BFO_2 a owl:Class , ex:Other .\n",
    );
    let scan = ProjectOntologies::within(fixture.path(), formats())
        .scan()
        .await
        .unwrap();
    assert!(candidates(&fixture, &scan, "BFO_1").is_empty());
    let ontology = scan.ontologies().next().unwrap();
    for (term, kinds) in [
        ("BFO_1", EntityKinds::empty().with(EntityKind::DataProperty)),
        ("BFO_2", EntityKinds::empty().with(EntityKind::Class)),
        ("BFO_3", EntityKinds::empty()),
    ] {
        assert_eq!(
            ontology
                .declared_kinds(&formats(), &iri(term))
                .await
                .unwrap(),
            kinds,
            "{term}"
        );
    }
}
