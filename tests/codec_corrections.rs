//! Documents that earlier versions of the codecs refused, or read as another
//! ontology, reach the caller as they are.

#![cfg(all(
    feature = "owl-functional",
    feature = "owl-xml",
    feature = "rdf-xml",
    feature = "turtle"
))]

mod common;

use common::{EX, Fixture, drain, import, pool};
use owl_ontology_pool::MemoryBudget;
use owl_structural_model::{Axiom, OntologyRegistry};

/// The axioms of ontology `x`, in one order for all syntaxes.
async fn axioms(fixture: &Fixture) -> Vec<Axiom> {
    let registry = fixture.registry(&pool(MemoryBudget::mebibytes(16)));
    let resolution = registry.resolve(&import("x")).await.unwrap();
    let root = resolution.graph().root_component().members().next();
    let mut axioms = drain(registry.items(root.unwrap()).await.unwrap()).await;
    axioms.sort_by_key(|axiom| format!("{axiom:?}"));
    axioms
}

/// The axioms of one document, `file` in a folder of its own.
async fn axioms_of(file: &str, bytes: &[u8]) -> Vec<Axiom> {
    let fixture = Fixture::new();
    fixture.write_bytes(file, bytes);
    axioms(&fixture).await
}

/// The document in Functional-Style Syntax that the others have to match: a
/// class with a label.
async fn labelled(class: &str, label: &str) -> Vec<Axiom> {
    let text = format!(
        "Prefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)\nOntology(<{EX}x>\n\
         Declaration(Class(<{class}>))\n\
         AnnotationAssertion(rdfs:label <{class}> \"{label}\")\n)\n"
    );
    let axioms = axioms_of("x.ofn", text.as_bytes()).await;
    assert_eq!(axioms.len(), 2);
    axioms
}

/// The same in RDF/XML and in OWL/XML, each after `prolog`.
fn rdf_xml(prolog: &str, class: &str, label: &str) -> String {
    format!(
        "{prolog}<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" \
         xmlns:rdfs=\"http://www.w3.org/2000/01/rdf-schema#\" \
         xmlns:owl=\"http://www.w3.org/2002/07/owl#\">\n\
         <owl:Ontology rdf:about=\"{EX}x\"/>\n\
         <owl:Class rdf:about=\"{class}\"><rdfs:label>{label}</rdfs:label></owl:Class>\n\
         </rdf:RDF>\n"
    )
}

fn owl_xml(prolog: &str, class: &str, label: &str) -> String {
    format!(
        "{prolog}<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"{EX}x\">\n\
         <Prefix name=\"rdfs\" IRI=\"http://www.w3.org/2000/01/rdf-schema#\"/>\n\
         <Declaration><Class IRI=\"{class}\"/></Declaration>\n\
         <AnnotationAssertion><AnnotationProperty abbreviatedIRI=\"rdfs:label\"/>\
         <IRI>{class}</IRI><Literal>{label}</Literal></AnnotationAssertion>\n\
         </Ontology>\n"
    )
}

fn latin1(text: &str) -> Vec<u8> {
    text.chars()
        .map(|character| u8::try_from(character).unwrap())
        .collect()
}

/// The bytes of a file are decoded once, by the encoding that it names. A
/// second time would give `CafÃ©`.
#[tokio::test]
async fn xml_is_read_in_its_own_encoding() {
    let (class, label) = (format!("{EX}x#A"), "Caf\u{E9}");
    let expected = labelled(&class, label).await;
    let prolog = |name: &str| format!("<?xml version=\"1.0\" encoding=\"{name}\"?>\n");
    for (file, write) in [
        ("x.rdf", rdf_xml as fn(&str, &str, &str) -> String),
        ("x.owx", owl_xml),
    ] {
        let utf8 = write(&prolog("UTF-8"), &class, label);
        assert_eq!(axioms_of(file, utf8.as_bytes()).await, expected);
        for name in ["ISO-8859-1", "windows-1252"] {
            let text = write(&prolog(name), &class, label);
            assert_eq!(axioms_of(file, &latin1(&text)).await, expected, "{name}");
        }
    }
    let text = format!("\u{FEFF}{}", owl_xml(&prolog("UTF-16"), &class, label));
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(axioms_of("x.owx", &bytes).await, expected);
}

/// An absolute IRI is not normalized: another spelling is another entity.
#[tokio::test]
async fn an_absolute_iri_stays_as_written() {
    let class = format!("{EX}a/../x#A");
    let expected = labelled(&class, "a").await;
    let rdf = axioms_of("x.rdf", rdf_xml("", &class, "a").as_bytes()).await;
    assert_eq!(rdf, expected);
    let owl = axioms_of("x.owx", owl_xml("", &class, "a").as_bytes()).await;
    assert_eq!(owl, expected);
}

/// Comments, element declarations and entities that refer to others.
#[tokio::test]
async fn a_document_type_declaration_is_read() {
    let doctype = |root: &str| {
        format!(
            "<?xml version=\"1.0\"?>\n<!DOCTYPE {root} [\n<!-- names -->\n\
             <!ELEMENT note ANY>\n<!ENTITY ex \"{EX}\">\n<!ENTITY x \"&ex;x#\">\n]>\n"
        )
    };
    let expected = labelled(&format!("{EX}x#A"), "a").await;
    let text = rdf_xml(&doctype("rdf:RDF"), "&x;A", "a");
    assert_eq!(axioms_of("x.rdf", text.as_bytes()).await, expected);
    let text = owl_xml(&doctype("Ontology"), "&x;A", "a");
    assert_eq!(axioms_of("x.owx", text.as_bytes()).await, expected);
}

/// Some editors write one at the start of a file.
#[tokio::test]
async fn a_byte_order_mark_is_no_part_of_the_text() {
    let class = format!("{EX}x#A");
    let expected = labelled(&class, "a").await;
    let turtle = format!(
        "\u{FEFF}@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
         <{EX}x> a owl:Ontology .\n<{class}> a owl:Class ;\n\
         <http://www.w3.org/2000/01/rdf-schema#label> \"a\" .\n"
    );
    assert_eq!(axioms_of("x.ttl", turtle.as_bytes()).await, expected);
    let functional = format!(
        "\u{FEFF}Prefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)\nOntology(<{EX}x>\n\
         Declaration(Class(<{class}>))\nAnnotationAssertion(rdfs:label <{class}> \"a\")\n)\n"
    );
    assert_eq!(axioms_of("x.ofn", functional.as_bytes()).await, expected);
}

/// The OWL API, and so Protégé and ROBOT, writes labels of anonymous
/// individuals with `_:`, and an abbreviated IRI that is a prefix alone.
#[tokio::test]
async fn owl_xml_of_the_owl_api_is_read() {
    // One file, as its location is the scope of anonymous individuals.
    let fixture = Fixture::new();
    let mut read = Vec::new();
    for (node, class) in [
        ("_:genid1", "<Class abbreviatedIRI=\"ex:\"/>".to_owned()),
        ("genid1", format!("<Class IRI=\"{EX}\"/>")),
    ] {
        fixture.write(
            "x.owx",
            &format!(
                "<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"{EX}x\">\n\
                 <Prefix name=\"ex\" IRI=\"{EX}\"/>\n<ClassAssertion>{class}\
                 <AnonymousIndividual nodeID=\"{node}\"/></ClassAssertion>\n</Ontology>\n"
            ),
        );
        read.push(axioms(&fixture).await);
    }
    assert_eq!(read[0].len(), 1);
    assert_eq!(read[0], read[1]);
}
