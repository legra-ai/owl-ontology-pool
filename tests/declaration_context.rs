//! RDF documents are typed with the declarations of their imports closure,
//! answered from stub facts without reloading evicted ontologies.

#![cfg(feature = "local-files")]

mod common;

use std::sync::Arc;

use common::{
    EX, Fixture, FunctionalFormat, RdfFormat, TurtleFormat, drain, import, iri, tiny_budget,
};
use owl_ontology_pool::{LoaderError, LocalLoader, SessionRegistry};
use owl_rdf_mapping::{
    MappingRefusals, PropertyReading, RefusalKind, RefusalObserver, RefusalTally, RefusedStatement,
    UndeclaredProperties, UndeclaredProperty, UndeclaredPropertyObserver,
};
use owl_structural_model::{
    Axiom, DeclarationContext, EntityKind, FormatErrorKind, OntologyHandle, OntologyPool,
    OntologyRegistry, RegistryError, Residency,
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
    let pool = common::pool(tiny_budget());
    let registry = fixture.registry(&pool);
    let resolution = registry.resolve(&import("a")).await.unwrap();
    let (a, b) = (member(&resolution, "a"), member(&resolution, "b"));

    let context = registry.declarations(&a).await.unwrap();
    let kinds = context.declared_kinds(&iri("b#p")).await.unwrap();
    assert!(kinds.contains(EntityKind::ObjectProperty));
    assert!(
        registry
            .declarations(&b)
            .await
            .unwrap()
            .declared_kinds(&iri("b#p"))
            .await
            .unwrap()
            .is_empty(),
        "an ontology's own declarations are not in its context"
    );

    let axioms = drain(registry.items(&a).await.unwrap()).await;
    assert_eq!(axioms.len(), 1, "{axioms:?}");
    assert!(matches!(axioms[0], Axiom::ObjectPropertyAssertion { .. }));
    assert_eq!(pool.residency(&b), Residency::Evicted);
    let b_report = pool
        .contents()
        .into_iter()
        .find(|content| content.content() == b.content())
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
    let pool = common::pool(tiny_budget());
    let loader = LocalLoader::reading(common::formats())
        .directory(fixture.path())
        .build();
    let registry = SessionRegistry::builder(pool.clone(), loader).build();
    let resolution = registry.resolve(&import("a")).await.unwrap();
    let a = member(&resolution, "a");
    let declarations = pool.declarations(registry.loader(), &[]).await.unwrap();
    let mut stream = pool
        .items(registry.loader(), &a, declarations)
        .await
        .unwrap();
    let refused = futures_util::StreamExt::next(&mut stream).await.unwrap();
    drop(stream);
    assert!(
        matches!(
            &refused,
            Err(RegistryError::Source(LoaderError::Format(failure)))
                if failure.error().kind() == FormatErrorKind::Refused
        ),
        "{refused:?}"
    );
    assert!(drain(registry.items(&a).await.unwrap()).await.len() == 1);
}

/// Keeps what it is told, for a test's one refusal.
#[derive(Debug, Default)]
struct Noted(std::sync::Mutex<Vec<Note>>);

/// The kind, the undeclared term, the predicate and the location.
type Note = (RefusalKind, Option<String>, String, String);

impl RefusalObserver for Noted {
    fn refused(&self, refusal: RefusedStatement<'_>) {
        self.0.lock().unwrap().push((
            refusal.kind(),
            refusal.undeclared().map(str::to_owned),
            refusal.statement().predicate().as_str().to_owned(),
            refusal.location().iri().as_str().to_owned(),
        ));
    }
}

#[tokio::test]
async fn an_observer_is_told_which_term_is_undeclared_and_where() {
    let fixture = Fixture::new();
    fixture.write(
        "a.ttl",
        &format!(
            "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
             <{EX}a> a owl:Ontology .\n<{EX}C> a owl:Class .\n\
             <{EX}x> <{EX}p> <{EX}y> .\n"
        ),
    );
    let noted = Arc::new(Noted::default());
    let turtle =
        RdfFormat::new(TurtleFormat).with_refusals(MappingRefusals::Observe(noted.clone()));
    let loader = LocalLoader::reading((FunctionalFormat, turtle))
        .directory(fixture.path())
        .build();
    let registry = SessionRegistry::new(common::pool(tiny_budget()), loader);
    let resolution = registry.resolve(&import("a")).await.unwrap();
    let a = member(&resolution, "a");
    let axioms = drain(registry.items(&a).await.unwrap()).await;
    assert_eq!(axioms.len(), 1, "the declaration is still read: {axioms:?}");
    let noted = noted.0.lock().unwrap();
    let [(kind, undeclared, predicate, location)] = noted.as_slice() else {
        panic!("one refusal: {noted:?}");
    };
    assert_eq!(*kind, RefusalKind::PropertyDeclaration);
    assert_eq!(undeclared.as_deref(), Some(format!("{EX}p").as_str()));
    assert_eq!(*predicate, format!("{EX}p"));
    assert!(location.ends_with("/a.ttl"), "{location}");
}

#[tokio::test]
async fn a_handle_from_elsewhere_is_not_resolved() {
    let fixture = closure();
    let pool = common::pool(tiny_budget());
    let resolved = fixture.registry(&pool).resolve(&import("a")).await.unwrap();
    let stranger = fixture.registry(&pool);
    let a = member(&resolved, "a");
    assert!(matches!(
        stranger.declarations(&a).await,
        Err(RegistryError::NotResolved { .. })
    ));
}

#[tokio::test]
async fn registries_with_different_import_versions_keep_distinct_decodings() {
    use owl_ontology_pool::{MemoryBudget, VersionPin};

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
        "b1.ofn",
        &format!("Ontology(<{EX}b> <{EX}b/1>\nDeclaration(ObjectProperty(<{EX}b#p>))\n)\n"),
    );
    fixture.write(
        "b2.ofn",
        &format!("Ontology(<{EX}b> <{EX}b/2>\nDeclaration(AnnotationProperty(<{EX}b#p>))\n)\n"),
    );
    let pool = common::pool(MemoryBudget::mebibytes(16));
    let pinned = |version: &str| {
        SessionRegistry::builder(pool.clone(), fixture.loader())
            .pin_version(VersionPin::new(iri("b"), iri(version)))
            .build()
    };
    let (one, two) = (pinned("b/1"), pinned("b/2"));
    let a_one = member(&one.resolve(&import("a")).await.unwrap(), "a");
    let a_two = member(&two.resolve(&import("a")).await.unwrap(), "a");
    assert_eq!(a_one.content(), a_two.content(), "one document");
    for _ in 0..50 {
        let first = drain(one.items(&a_one).await.unwrap()).await;
        let second = drain(two.items(&a_two).await.unwrap()).await;
        assert!(
            matches!(first.as_slice(), [Axiom::ObjectPropertyAssertion { .. }]),
            "{first:?}"
        );
        assert!(
            matches!(second.as_slice(), [Axiom::AnnotationAssertion { .. }]),
            "{second:?}"
        );
    }
    let report = pool
        .contents()
        .into_iter()
        .find(|content| content.content() == a_one.content())
        .unwrap();
    assert_eq!((report.loads(), report.reloads()), (2, 0));
    assert_ne!(
        one.declarations(&a_one).await.unwrap().identity(),
        two.declarations(&a_two).await.unwrap().identity()
    );
}

/// Manchester syntax does not say what kind of property `p some T` has. If only
/// an import declares it, the import decides, so two registries with different
/// versions of the import read two different axioms from one document.
#[tokio::test]
async fn manchester_is_typed_by_the_import_and_decoded_once_for_each_version() {
    use owl_ontology_pool::{MemoryBudget, VersionPin};
    use owl_structural_model::ClassExpression;

    let fixture = Fixture::new();
    fixture.write(
        "a.omn",
        &format!(
            "Prefix: : <{EX}b#>\nOntology: <{EX}a>\nImport: <{EX}b>\n\
             Class: A\n    SubClassOf: p some T\n"
        ),
    );
    for (version, declared) in [
        ("1", "ObjectProperty(:p)) Declaration(Class(:T)"),
        ("2", "DataProperty(:p)) Declaration(Datatype(:T)"),
    ] {
        fixture.write(
            &format!("b{version}.ofn"),
            &format!(
                "Prefix(:=<{EX}b#>)\nOntology(<{EX}b> <{EX}b/{version}>\n\
                 Declaration({declared}))\n"
            ),
        );
    }
    let pool = common::pool(MemoryBudget::mebibytes(16));
    let pinned = |version: &str| {
        SessionRegistry::builder(pool.clone(), fixture.loader())
            .pin_version(VersionPin::new(iri("b"), iri(version)))
            .build()
    };
    let (one, two) = (pinned("b/1"), pinned("b/2"));
    let a_one = member(&one.resolve(&import("a")).await.unwrap(), "a");
    let a_two = member(&two.resolve(&import("a")).await.unwrap(), "a");
    let above = |axioms: Vec<Axiom>| {
        let of = axioms.into_iter().find_map(|axiom| match axiom {
            Axiom::SubClassOf { super_class, .. } => Some(super_class),
            _ => None,
        });
        of.expect("one SubClassOf")
    };
    for _ in 0..2 {
        let first = above(drain(one.items(&a_one).await.unwrap()).await);
        let second = above(drain(two.items(&a_two).await.unwrap()).await);
        assert!(
            matches!(first, ClassExpression::ObjectSomeValuesFrom { .. }),
            "{first:?}"
        );
        assert!(
            matches!(second, ClassExpression::DataSomeValuesFrom { .. }),
            "{second:?}"
        );
    }
    let report = pool
        .contents()
        .into_iter()
        .find(|content| content.content() == a_one.content())
        .unwrap();
    assert_eq!((report.loads(), report.reloads()), (2, 0));
}

/// Declares `b#p` an object property, after yielding to the runtime once.
struct WaitingContext;

impl DeclarationContext for WaitingContext {
    async fn declared_kinds(
        &self,
        entity: &iri_rfc3987::Iri<String>,
    ) -> Result<owl_structural_model::EntityKinds, owl_structural_model::DeclarationLookupError>
    {
        tokio::task::yield_now().await;
        let kinds = owl_structural_model::EntityKinds::empty();
        if *entity == iri("b#p") {
            return Ok(kinds.with(EntityKind::ObjectProperty));
        }
        Ok(kinds)
    }
}

#[tokio::test]
async fn a_context_that_waits_types_the_rdf_mapping() {
    let fixture = closure();
    let pool = common::pool(tiny_budget());
    let registry = fixture.registry(&pool);
    let resolution = registry.resolve(&import("a")).await.unwrap();
    let a = member(&resolution, "a");
    let loader = fixture.loader();
    let opened = owl_structural_model::OntologyLoader::open(&loader, a.source(), WaitingContext)
        .await
        .unwrap();
    let (header, axioms, _) = opened.split();
    assert_eq!(header.imports().count(), 1);
    let axioms = drain(axioms).await;
    assert_eq!(axioms.len(), 1, "{axioms:?}");
    assert!(matches!(axioms[0], Axiom::ObjectPropertyAssertion { .. }));
}

/// Keeps the properties it is told of.
#[derive(Debug, Default)]
struct Assumed(std::sync::Mutex<Vec<(String, u64, PropertyReading)>>);

impl UndeclaredPropertyObserver for Assumed {
    fn undeclared(&self, property: UndeclaredProperty<'_>) {
        let name = property.property().as_str().to_owned();
        let told = (name, property.statements(), property.reading());
        self.0.lock().unwrap().push(told);
    }
}

/// `a` gives an individual a property that nothing declares; `b`, which `a`
/// imports, describes a class with it.
#[tokio::test]
async fn the_use_of_a_property_in_an_import_decides_without_loading_it() {
    for (domain, read) in [("", true), (" <{EX}p> rdfs:domain <{EX}C> .\n", false)] {
        let fixture = Fixture::new();
        let prefixes = "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
                        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n";
        fixture.write(
            "a.ttl",
            &format!(
                "{prefixes}<{EX}a> a owl:Ontology ; owl:imports <{EX}b> .\n\
                 <{EX}x> <{EX}p> <{EX}y> .\n"
            ),
        );
        let domain = domain.replace("{EX}", EX);
        fixture.write(
            "b.ttl",
            &format!(
                "{prefixes}<{EX}b> a owl:Ontology .\n\
                 <{EX}C> a owl:Class ; <{EX}p> <{EX}y> .\n{domain}"
            ),
        );
        let assumed = Arc::new(Assumed::default());
        let format = RdfFormat::new(TurtleFormat)
            .with_undeclared_properties(UndeclaredProperties::ReadAsAnnotation(assumed.clone()))
            .with_refusals(MappingRefusals::Skip(RefusalTally::default()));
        let loader = LocalLoader::reading(format)
            .directory(fixture.path())
            .build();
        let pool = common::pool(tiny_budget());
        let registry = SessionRegistry::new(pool.clone(), loader);
        let resolution = registry.resolve(&import("a")).await.unwrap();
        let axioms = drain(registry.items(&member(&resolution, "a")).await.unwrap()).await;
        assert_eq!(axioms.len(), usize::from(read), "{axioms:?}");
        let expected = (format!("{EX}p"), 1, PropertyReading::Annotation);
        let told = assumed.0.lock().unwrap().clone();
        assert_eq!(told, if read { vec![expected] } else { vec![] });
        let b = member(&resolution, "b");
        assert_eq!(pool.residency(&b), Residency::Evicted);
    }
}
