//! Import resolution: catalogs, directories, version pins, cycles and
//! divergent ontologies.

#![cfg(feature = "local-files")]

mod common;

use common::{EX, Fixture, import, iri};
use owl_ontology_pool::{
    FileLocation, InProcessPool, LoaderError, LocalLoader, MemoryBudget, SessionRegistry,
    VersionPin, XmlCatalog,
};
use owl_structural_model::{ImportIri, OntologyRegistry, RegistryDiagnostic, RegistryError};

fn pool() -> InProcessPool {
    common::pool(MemoryBudget::mebibytes(16))
}

#[tokio::test]
async fn catalogs_and_chained_catalogs_resolve_imports() {
    let fixture = Fixture::new();
    fixture.functional("onto/a.ofn", "a", None, &["b"], &["A"]);
    fixture.functional("more/b.ofn", "b", None, &["missing"], &["B"]);
    let catalog = fixture.write(
        "catalog-v001.xml",
        &format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n\
             <catalog prefer=\"public\" xmlns=\"urn:oasis:names:tc:entity:xmlns:xml:catalog\">\n\
             <uri id=\"a\" name=\"{EX}a\" uri=\"onto/a.ofn\"/>\n\
             <nextCatalog catalog=\"more/catalog-v001.xml\"/>\n</catalog>\n"
        ),
    );
    fixture.write(
        "more/catalog-v001.xml",
        &format!(
            "<catalog xmlns=\"urn:oasis:names:tc:entity:xmlns:xml:catalog\">\
             <uri name=\"{EX}b\" uri=\"b.ofn\"/></catalog>"
        ),
    );
    let catalog = XmlCatalog::load(&catalog).await.unwrap();
    assert_eq!(catalog.len(), 2);
    let loader = LocalLoader::reading(common::formats())
        .catalog(catalog)
        .build();
    let registry = SessionRegistry::builder(pool(), loader).build();
    match registry.resolve(&import("a")).await {
        Err(RegistryError::ImportNotFound {
            importer,
            import: missing,
        }) => {
            assert_eq!(importer.ontology_iri(), Some(&iri("b")));
            assert_eq!(*missing, import("missing"));
        }
        other => panic!("expected ImportNotFound, got {other:?}"),
    }
    fixture.functional("more/missing.ofn", "missing", None, &[], &[]);
    fixture.write(
        "more/catalog-v001.xml",
        &format!(
            "<catalog xmlns=\"urn:oasis:names:tc:entity:xmlns:xml:catalog\">\
             <uri name=\"{EX}b\" uri=\"b.ofn\"/><uri name=\"{EX}missing\" uri=\"missing.ofn\"/></catalog>"
        ),
    );
    let catalog = XmlCatalog::load(&fixture.path().join("catalog-v001.xml"))
        .await
        .unwrap();
    let registry = SessionRegistry::builder(
        pool(),
        LocalLoader::reading(common::formats())
            .catalog(catalog)
            .build(),
    )
    .build();
    let resolution = registry.resolve(&import("a")).await.unwrap();
    assert_eq!(resolution.graph().components_in_dependency_order().len(), 3);
    assert_eq!(resolution.diagnostics().len(), 0);
}

#[tokio::test]
async fn catalog_references_are_uris_or_plain_paths() {
    let fixture = Fixture::new();
    let absolute = fixture.functional("far away/d.ofn", "d", None, &[], &[]);
    fixture.functional("sub dir/b.ofn", "b", None, &[], &[]);
    fixture.functional("sub dir/c.ofn", "c", None, &[], &[]);
    fixture.functional("a.ofn", "a", None, &["b", "c", "d"], &[]);
    let location = FileLocation::try_from_path(&absolute)
        .unwrap()
        .location()
        .unwrap();
    let catalog = fixture.write(
        "catalog-v001.xml",
        &format!(
            "<catalog xmlns=\"urn:oasis:names:tc:entity:xmlns:xml:catalog\">\
             <uri name=\"{EX}a\" uri=\"./a.ofn\"/>\
             <uri name=\"{EX}b\" uri=\"sub%20dir/b.ofn\"/>\
             <uri name=\"{EX}c\" uri=\"sub dir/c.ofn\"/>\
             <uri name=\"{EX}d\" uri=\"{}\"/></catalog>",
            location.iri()
        ),
    );
    let catalog = XmlCatalog::load(&catalog).await.unwrap();
    let loader = LocalLoader::reading(common::formats())
        .catalog(catalog)
        .build();
    let registry = SessionRegistry::builder(pool(), loader).build();
    let resolution = registry.resolve(&import("a")).await.unwrap();
    assert_eq!(resolution.graph().components_in_dependency_order().len(), 4);
}

#[tokio::test]
async fn several_versions_need_a_pin_and_the_pin_holds_for_the_session() {
    let fixture = Fixture::new();
    fixture.functional("a.ofn", "a", None, &["b"], &["A"]);
    fixture.functional("b1.ofn", "b", Some("b/1"), &[], &["Old"]);
    fixture.functional("b2.ofn", "b", Some("b/2"), &[], &["New"]);

    let unpinned = fixture.registry(&pool()).resolve(&import("a")).await;
    assert!(
        matches!(
            unpinned,
            Err(RegistryError::Source(LoaderError::AmbiguousImport { ref candidates, .. }))
                if candidates.len() == 2
        ),
        "{unpinned:?}"
    );

    let shared = pool();
    let registry = SessionRegistry::builder(shared.clone(), fixture.loader())
        .pin_version(VersionPin::new(iri("b"), iri("b/2")))
        .build();
    let first = registry.resolve(&import("a")).await.unwrap();
    let pinned = first
        .graph()
        .components_in_dependency_order()
        .next()
        .unwrap()
        .members()
        .next()
        .unwrap()
        .clone();
    assert_eq!(pinned.id().version_iri(), Some(&iri("b/2")));
    let loads = shared.stats().loads();
    assert_eq!(registry.resolve(&import("a")).await.unwrap(), first);
    assert_eq!(
        shared.stats().loads(),
        loads,
        "pinned imports are not admitted again"
    );
}

#[tokio::test]
async fn two_versions_in_one_closure_are_divergent() {
    let fixture = Fixture::new();
    fixture.functional("a.ofn", "a", None, &["b/1", "c"], &["A"]);
    fixture.functional("c.ofn", "c", None, &["b/2"], &["C"]);
    fixture.functional("b1.ofn", "b", Some("b/1"), &[], &["Old"]);
    fixture.functional("b2.ofn", "b", Some("b/2"), &[], &["New"]);
    let resolution = fixture
        .registry(&pool())
        .resolve(&import("a"))
        .await
        .unwrap();
    let diagnostics: Vec<_> = resolution.diagnostics().collect();
    assert_eq!(diagnostics.len(), 1);
    let RegistryDiagnostic::DivergentOntology {
        ontology_iri,
        variants,
    } = diagnostics[0]
    else {
        panic!("unexpected diagnostic {:?}", diagnostics[0]);
    };
    assert_eq!(*ontology_iri, iri("b"));
    let versions: Vec<_> = variants.iter().map(|v| v.version_iri().cloned()).collect();
    assert_eq!(versions, [Some(iri("b/1")), Some(iri("b/2"))]);
}

#[tokio::test]
async fn import_cycles_condense_into_one_component() {
    let fixture = Fixture::new();
    fixture.functional("a.ofn", "a", None, &["b"], &["A"]);
    fixture.functional("b.ofn", "b", None, &["a"], &["B"]);
    let resolution = fixture
        .registry(&pool())
        .resolve(&import("a"))
        .await
        .unwrap();
    let components: Vec<_> = resolution
        .graph()
        .components_in_dependency_order()
        .collect();
    assert_eq!(components.len(), 1);
    assert!(components[0].is_cycle());
    let members: Vec<_> = components[0]
        .members()
        .map(|m| m.id().ontology_iri().cloned())
        .collect();
    assert_eq!(members, [Some(iri("a")), Some(iri("b"))]);
}

#[tokio::test]
async fn a_root_can_be_named_by_its_file() {
    let fixture = Fixture::new();
    let path = fixture.functional("a.ofn", "a", None, &[], &["A"]);
    let file = owl_ontology_pool::FileLocation::try_from_path(&path).unwrap();
    let root = owl_structural_model::ImportIri::new(file.location().unwrap().iri().clone());
    let registry =
        SessionRegistry::builder(pool(), LocalLoader::reading(common::formats()).build()).build();
    let resolution = registry.resolve(&root).await.unwrap();
    assert_eq!(
        resolution
            .graph()
            .root_component()
            .members()
            .next()
            .unwrap()
            .id()
            .ontology_iri(),
        Some(&iri("a"))
    );
}

#[tokio::test]
async fn a_missing_root_is_not_a_missing_import() {
    let fixture = Fixture::new();
    fixture.functional("a.ofn", "a", None, &[], &["A"]);
    match fixture.registry(&pool()).resolve(&import("nowhere")).await {
        Err(RegistryError::RootNotFound { root }) => assert_eq!(*root, import("nowhere")),
        other => panic!("expected RootNotFound, got {other:?}"),
    }
}

#[tokio::test]
async fn an_import_that_is_not_found_is_named_with_the_places_its_document_states() {
    let fixture = Fixture::new();
    let shop = fixture.write(
        "shop.owjl",
        &format!(
            "{{\"owlJson\":\"1\",\"ontology\":\"<{EX}shop>\",\
             \"imports\":[[\"<{EX}sales>\",\"copies/sales.ofn\"]]}}\n"
        ),
    );
    // It is there, and nothing opens it: a document doesn't say what to read.
    fixture.functional("copies/sales.ofn", "sales", None, &[], &[]);
    let loader = LocalLoader::reading(common::formats()).build();
    let registry = SessionRegistry::builder(pool(), loader).build();
    let root = FileLocation::try_from_path(&shop).unwrap();
    let root = ImportIri::new(root.location().unwrap().iri().clone());
    let error = registry.resolve(&root).await.unwrap_err();
    assert!(
        matches!(&error, RegistryError::ImportNotFound { import: missing, .. }
            if **missing == import("sales")),
        "{error:?}"
    );
    let message = error.to_string();
    assert!(
        message.contains("a copy is at copies/sales.ofn"),
        "{message}"
    );
}
