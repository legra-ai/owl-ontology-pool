//! RDF documents are typed with the declarations of their imports closure,
//! answered from stub facts without reloading evicted ontologies.

#![cfg(all(feature = "turtle", feature = "owl-functional"))]

mod common;

use common::{EX, Fixture, drain, import, iri, tiny_budget};
use owl_ontology_pool::{InProcessPool, LocalLoader, MappingRefusals, SessionRegistry};
use owl_structural_model::{
    Axiom, DeclarationContext, EntityKind, OntologyHandle, OntologyPool, OntologyRegistry,
    RegistryError, Residency,
};

/// `a` (Turtle) asserts `p` between two individuals; `b` (Functional),
/// which `a` imports, declares `p` an object property.
fn closure() -> Fixture {
    let fixture = Fixture::new();
    fixture.write(
        "a.ttl",
        &format!(
            "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
             <{EX}a> a owl:Ontology ; owl:imports <{EX}b> .\n\
             <{EX}x> <{EX}b#p> <{EX}y> .\n"
        ),
    );
    fixture.write(
        "b.ofn",
        &format!("Ontology(<{EX}b>\nDeclaration(ObjectProperty(<{EX}b#p>))\n)\n"),
    );
    fixture
}

fn member(
    resolution: &owl_structural_model::Resolution<owl_ontology_pool::DocumentDigest>,
    name: &str,
) -> OntologyHandle<owl_ontology_pool::DocumentDigest> {
    resolution
        .graph()
        .components_in_dependency_order()
        .flat_map(|component| component.members().cloned())
        .find(|handle| handle.id().ontology_iri() == Some(&iri(name)))
        .expect("member")
}

#[tokio::test]
async fn imported_declarations_type_the_rdf_mapping_without_loading_the_import() {
    let fixture = closure();
    let pool = InProcessPool::new(tiny_budget());
    let registry = fixture.registry(&pool);
    let resolution = registry.resolve(&import("a")).await.unwrap();
    let (a, b) = (member(&resolution, "a"), member(&resolution, "b"));

    let context = registry.declarations(&a).unwrap();
    let kinds = context.declared_kinds(&iri("b#p")).await.unwrap();
    assert!(kinds.contains(EntityKind::ObjectProperty));
    assert!(
        registry
            .declarations(&b)
            .unwrap()
            .declared_kinds(&iri("b#p"))
            .await
            .unwrap()
            .is_empty(),
        "an ontology's own declarations are not in its context"
    );

    let axioms = drain(registry.axioms(&a).await.unwrap()).await;
    assert_eq!(axioms.len(), 1, "{axioms:?}");
    assert!(matches!(axioms[0], Axiom::ObjectPropertyAssertion { .. }));
    assert_eq!(pool.residency(&b), Residency::Evicted);
    let b_report = pool
        .contents()
        .into_iter()
        .find(|content| content.content() == *b.content())
        .unwrap();
    assert_eq!(
        (b_report.loads(), b_report.reloads()),
        (0, 0),
        "the import's facts sufficed; its axioms were never decoded"
    );
}

#[tokio::test]
async fn without_the_import_the_assertion_is_refused() {
    let fixture = closure();
    let pool = InProcessPool::new(tiny_budget());
    let loader = LocalLoader::builder()
        .directory(fixture.path())
        .mapping_refusals(MappingRefusals::Fail)
        .build();
    let registry = SessionRegistry::builder(pool.clone(), loader).build();
    let resolution = registry.resolve(&import("a")).await.unwrap();
    let a = member(&resolution, "a");
    let declarations = pool.declarations([]);
    let refused = pool.axioms(registry.loader(), &a, declarations).await;
    assert!(
        matches!(
            refused,
            Err(RegistryError::Source(
                owl_ontology_pool::LoaderError::Refused { .. }
            ))
        ),
        "{refused:?}"
    );
    assert!(drain(registry.axioms(&a).await.unwrap()).await.len() == 1);
}

#[tokio::test]
async fn a_handle_from_elsewhere_is_not_resolved() {
    let fixture = closure();
    let pool = InProcessPool::new(tiny_budget());
    let resolved = fixture.registry(&pool).resolve(&import("a")).await.unwrap();
    let stranger = fixture.registry(&pool);
    let a = member(&resolved, "a");
    assert!(matches!(
        stranger.declarations(&a),
        Err(RegistryError::NotResolved { .. })
    ));
}
