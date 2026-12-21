//! Every loader yields the ontology's own annotations, nested annotations
//! included, in the body with its axioms; the pool counts, evicts and
//! reloads them with the axioms. The order between annotations and axioms
//! is the source's: the contract promises none.

#![cfg(feature = "local-files")]
#![allow(
    dead_code,
    unused_imports,
    reason = "each selection of syntax features uses a subset"
)]

mod common;

use common::{EX, Fixture, drain_annotations, drain_items, import};
use owl_ontology_pool::{DocumentDigest, InProcessPool, LoaderError, MemoryBudget};
use owl_structural_model::{
    Annotation, DocumentItem, OntologyHandle, OntologyPool, OntologyRegistry, RegistryError,
    Residency,
};

const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
const OWL: &str = "http://www.w3.org/2002/07/owl#";

/// Resolve `root` in `fixture` and return its handles in dependency order.
async fn handles(
    registry: &impl OntologyRegistry<Pool = InProcessPool>,
    root: &str,
) -> Vec<OntologyHandle<DocumentDigest>> {
    let resolution = registry.resolve(&import(root)).await.unwrap();
    resolution
        .graph()
        .components_in_dependency_order()
        .flat_map(|component| component.members().cloned())
        .collect()
}

/// The body of ontology `x`, which imports `b`, read through a registry.
async fn body_of_x(fixture: &Fixture) -> Vec<DocumentItem> {
    fixture.functional("b.ofn", "b", None, &[], &[]);
    let registry = fixture.registry(&common::pool(MemoryBudget::mebibytes(16)));
    let handles = handles(&registry, "x").await;
    assert_eq!(handles.len(), 2, "the import after the annotations is read");
    drain_items(registry.items(&handles[1]).await.unwrap()).await
}

/// The ontology annotations of `body`, in a syntax-independent order.
fn annotations_of(body: &[DocumentItem]) -> Vec<Annotation> {
    let mut annotations: Vec<_> = body
        .iter()
        .filter_map(DocumentItem::as_ontology_annotation)
        .cloned()
        .collect();
    annotations.sort_by_key(|annotation| format!("{annotation:?}"));
    annotations
}

/// Whether every ontology annotation precedes the first axiom.
fn annotations_come_first(body: &[DocumentItem]) -> bool {
    let first_axiom = body
        .iter()
        .position(|item| item.as_axiom().is_some())
        .unwrap_or(body.len());
    body[first_axiom..]
        .iter()
        .all(|item| item.as_axiom().is_some())
}

/// `x`: a label annotated with a comment, and a version info.
fn functional() -> String {
    format!(
        "Ontology(<{EX}x>\nImport(<{EX}b>)\n\
         Annotation(Annotation(<{RDFS}comment> \"why\") <{RDFS}label> \"X\")\n\
         Annotation(<{OWL}versionInfo> \"1\")\n\
         Declaration(Class(<{EX}x#A>))\n)\n"
    )
}

/// The annotations of the Functional-Style reference document.
async fn reference() -> Vec<Annotation> {
    let fixture = Fixture::new();
    fixture.write("x.ofn", &functional());
    annotations_of(&body_of_x(&fixture).await)
}

/// The annotations of `text`, written as `file`.
async fn annotations_in(file: &str, text: &str) -> Vec<Annotation> {
    let fixture = Fixture::new();
    fixture.write(file, text);
    let body = body_of_x(&fixture).await;
    assert_eq!(
        body.iter().filter(|item| item.as_axiom().is_some()).count(),
        1
    );
    annotations_of(&body)
}

#[cfg(feature = "owl-functional")]
#[tokio::test]
async fn functional_syntax_yields_annotations_before_axioms_with_nested_ones() {
    let fixture = Fixture::new();
    fixture.write("x.ofn", &functional());
    let body = body_of_x(&fixture).await;
    assert_eq!(body.len(), 3);
    let label = body[0].as_ontology_annotation().expect("first: the label");
    assert_eq!(label.property().as_str(), format!("{RDFS}label"));
    let [nested] = label.annotations().as_slice() else {
        panic!("the label carries one nested annotation: {label:?}");
    };
    assert_eq!(nested.property().as_str(), format!("{RDFS}comment"));
    let version = body[1].as_ontology_annotation().expect("second");
    assert_eq!(version.property().as_str(), format!("{OWL}versionInfo"));
    assert!(version.annotations().as_slice().is_empty());
    assert!(body[2].as_axiom().is_some());
}

#[cfg(all(feature = "owl-functional", feature = "owl-xml"))]
#[tokio::test]
async fn owl_xml_matches_functional() {
    let text = format!(
        "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"{OWL}\" ontologyIRI=\"{EX}x\">\n\
         <Import>{EX}b</Import>\n\
         <Annotation><Annotation><AnnotationProperty IRI=\"{RDFS}comment\"/>\
         <Literal>why</Literal></Annotation>\
         <AnnotationProperty IRI=\"{RDFS}label\"/><Literal>X</Literal></Annotation>\n\
         <Annotation><AnnotationProperty IRI=\"{OWL}versionInfo\"/>\
         <Literal>1</Literal></Annotation>\n\
         <Declaration><Class IRI=\"{EX}x#A\"/></Declaration>\n</Ontology>\n"
    );
    assert_eq!(annotations_in("x.owx", &text).await, reference().await);
}

#[cfg(all(feature = "owl-functional", feature = "owl-xml"))]
#[tokio::test]
async fn owl_xml_refuses_an_ontology_annotation_after_an_axiom() {
    let fixture = Fixture::new();
    fixture.write(
        "x.owx",
        &format!(
            "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"{OWL}\" ontologyIRI=\"{EX}x\">\n\
             <Declaration><Class IRI=\"{EX}x#A\"/></Declaration>\n\
             <Annotation><AnnotationProperty IRI=\"{RDFS}label\"/>\
             <Literal>X</Literal></Annotation>\n</Ontology>\n"
        ),
    );
    // Admission summarizes the document, which reads its whole body.
    let registry = fixture.registry(&common::pool(MemoryBudget::mebibytes(16)));
    let failure = registry.resolve(&import("x")).await.unwrap_err();
    assert!(
        matches!(failure, RegistryError::Source(LoaderError::Decode { .. })),
        "{failure:?}"
    );
}

#[cfg(all(feature = "owl-functional", feature = "rdf-xml"))]
#[tokio::test]
async fn rdf_xml_matches_functional() {
    let text = format!(
        "<?xml version=\"1.0\"?>\n<rdf:RDF \
         xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" \
         xmlns:rdfs=\"{RDFS}\" xmlns:owl=\"{OWL}\">\n\
         <owl:Ontology rdf:about=\"{EX}x\"><owl:imports rdf:resource=\"{EX}b\"/>\
         <rdfs:label>X</rdfs:label><owl:versionInfo>1</owl:versionInfo></owl:Ontology>\n\
         <owl:Annotation><owl:annotatedSource rdf:resource=\"{EX}x\"/>\
         <owl:annotatedProperty rdf:resource=\"{RDFS}label\"/>\
         <owl:annotatedTarget>X</owl:annotatedTarget>\
         <rdfs:comment>why</rdfs:comment></owl:Annotation>\n\
         <owl:Class rdf:about=\"{EX}x#A\"/>\n</rdf:RDF>\n"
    );
    assert_eq!(annotations_in("x.rdf", &text).await, reference().await);
}

/// `x` in Turtle; N-Triples when `prefixes` is false.
fn triples(prefixes: bool) -> String {
    let (a, label, comment) = if prefixes {
        (
            "a".to_owned(),
            "rdfs:label".to_owned(),
            "rdfs:comment".to_owned(),
        )
    } else {
        (
            "<http://www.w3.org/1999/02/22-rdf-syntax-ns#type>".to_owned(),
            format!("<{RDFS}label>"),
            format!("<{RDFS}comment>"),
        )
    };
    let head = if prefixes {
        format!("@prefix rdfs: <{RDFS}> .\n")
    } else {
        String::new()
    };
    format!(
        "{head}<{EX}x> {a} <{OWL}Ontology> .\n\
         <{EX}x> <{OWL}imports> <{EX}b> .\n\
         <{EX}x> {label} \"X\" .\n\
         <{EX}x> <{OWL}versionInfo> \"1\" .\n\
         _:n {a} <{OWL}Annotation> .\n\
         _:n <{OWL}annotatedSource> <{EX}x> .\n\
         _:n <{OWL}annotatedProperty> <{RDFS}label> .\n\
         _:n <{OWL}annotatedTarget> \"X\" .\n\
         _:n {comment} \"why\" .\n\
         <{EX}x#A> {a} <{OWL}Class> .\n"
    )
}

#[cfg(all(feature = "owl-functional", feature = "turtle"))]
#[tokio::test]
async fn turtle_matches_functional() {
    assert_eq!(
        annotations_in("x.ttl", &triples(true)).await,
        reference().await
    );
}

#[cfg(all(feature = "owl-functional", feature = "turtle"))]
#[tokio::test]
async fn n_triples_matches_functional() {
    assert_eq!(
        annotations_in("x.nt", &triples(false)).await,
        reference().await
    );
}

#[cfg(all(feature = "owl-functional", feature = "json-ld"))]
#[tokio::test]
async fn json_ld_matches_functional() {
    let text = format!(
        "{{\"@context\": {{\"owl\": \"{OWL}\", \"rdfs\": \"{RDFS}\"}},\n\"@graph\": [\n\
         {{\"@id\": \"{EX}x\", \"@type\": \"owl:Ontology\", \
         \"owl:imports\": {{\"@id\": \"{EX}b\"}}, \"rdfs:label\": \"X\", \
         \"owl:versionInfo\": \"1\"}},\n\
         {{\"@type\": \"owl:Annotation\", \"owl:annotatedSource\": {{\"@id\": \"{EX}x\"}}, \
         \"owl:annotatedProperty\": {{\"@id\": \"{RDFS}label\"}}, \
         \"owl:annotatedTarget\": \"X\", \"rdfs:comment\": \"why\"}},\n\
         {{\"@id\": \"{EX}x#A\", \"@type\": \"owl:Class\"}}\n]}}\n"
    );
    assert_eq!(annotations_in("x.jsonld", &text).await, reference().await);
}

/// The ontology node is also an individual: its property assertion is an
/// axiom read from the node's own triples, between its annotations. The
/// body passes it on where the mapper yields it; nothing is held back to
/// put the annotations first.
#[cfg(feature = "turtle")]
#[tokio::test]
async fn an_axiom_of_the_ontology_node_interleaves_with_its_annotations() {
    let fixture = Fixture::new();
    fixture.write(
        "x.ttl",
        &format!(
            "@prefix owl: <{OWL}> .\n@prefix rdfs: <{RDFS}> .\n\
             <{EX}x> a owl:Ontology , owl:NamedIndividual ;\n\
             <{EX}aaa> <{EX}y> ; rdfs:label \"X\" ; owl:imports <{EX}b> ; \
             owl:versionInfo \"1\" .\n\
             <{EX}aaa> a owl:ObjectProperty .\n<{EX}y> a owl:NamedIndividual .\n"
        ),
    );
    let body = body_of_x(&fixture).await;
    assert!(
        !annotations_come_first(&body),
        "the assertion on the ontology node arrives between its annotations: {body:?}"
    );
    assert_eq!(annotations_of(&body).len(), 2);
    assert!(
        body.iter().any(|item| matches!(
            item.as_axiom(),
            Some(owl_structural_model::Axiom::ObjectPropertyAssertion { .. })
        )),
        "{body:?}"
    );
}

#[cfg(feature = "owl-functional")]
#[tokio::test]
async fn annotations_are_reloaded_after_eviction() {
    let fixture = Fixture::new();
    fixture.write("x.ofn", &functional());
    fixture.functional("b.ofn", "b", None, &[], &["B1", "B2", "B3", "B4"]);
    // Room for either ontology, never for both.
    let sizes = {
        let pool = common::pool(MemoryBudget::mebibytes(16));
        let registry = fixture.registry(&pool);
        for handle in handles(&registry, "x").await {
            drain_items(registry.items(&handle).await.unwrap()).await;
        }
        pool.contents()
            .iter()
            .map(|c| c.size().get())
            .max()
            .unwrap()
    };
    let pool = common::pool(MemoryBudget::bytes(sizes));
    let registry = fixture.registry(&pool);
    let handles = handles(&registry, "x").await;
    let (b, x) = (&handles[0], &handles[1]);
    let first = drain_annotations(registry.items(x).await.unwrap()).await;
    assert_eq!(first.len(), 2);
    assert_eq!(pool.residency(x), Residency::Resident);
    drain_items(registry.items(b).await.unwrap()).await;
    assert_eq!(pool.residency(x), Residency::Evicted, "{}", pool.stats());
    let again = drain_annotations(registry.items(x).await.unwrap()).await;
    assert_eq!(again, first, "nested annotations included");
    assert_eq!(again[0].annotations().as_slice().len(), 1);
    let stats = pool.stats();
    assert_eq!((stats.loads(), stats.reloads()), (2, 1), "{stats}");
    assert!(stats.evictions() >= 2, "{stats}");
    assert!(stats.peak() <= stats.budget().limit(), "{stats}");
}

#[cfg(feature = "owl-functional")]
#[tokio::test]
async fn annotations_count_toward_the_memory_of_their_ontology() {
    let note = "n".repeat(4096);
    let fixture = Fixture::new();
    fixture.write(
        "plain.ofn",
        &format!("Ontology(<{EX}plain>\nDeclaration(Class(<{EX}A>))\n)\n"),
    );
    fixture.write(
        "noted.ofn",
        &format!(
            "Ontology(<{EX}noted>\nAnnotation(<{RDFS}comment> \"{note}\")\n\
             Declaration(Class(<{EX}A>))\n)\n"
        ),
    );
    let pool = common::pool(MemoryBudget::mebibytes(16));
    let registry = fixture.registry(&pool);
    let mut sizes = Vec::new();
    for root in ["plain", "noted"] {
        let handle = handles(&registry, root).await.remove(0);
        let before = pool.stats().resident().get();
        drain_items(registry.items(&handle).await.unwrap()).await;
        sizes.push(pool.stats().resident().get() - before);
    }
    assert!(sizes[1] >= sizes[0] + 4096, "{sizes:?}");

    // A budget that holds the axiom but not the annotation never keeps the
    // annotated ontology: its annotation is streamed through, not dropped.
    let small = common::pool(MemoryBudget::bytes(sizes[0] + 1024));
    let registry = fixture.registry(&small);
    let handle = handles(&registry, "noted").await.remove(0);
    let annotations = drain_annotations(registry.items(&handle).await.unwrap()).await;
    assert_eq!(annotations.len(), 1);
    assert_eq!(small.residency(&handle), Residency::Evicted);
    assert!(small.stats().peak() <= small.stats().budget().limit());
}
