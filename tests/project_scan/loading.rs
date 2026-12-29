//! Imports found through the scan.

use owl_ontology_pool::{
    LoaderError, LocalLoader, MemoryBudget, ProjectOntologies, SessionRegistry,
};
use owl_structural_model::{OntologyLoader, OntologyRegistry, RegistryError};

use super::{
    common::{self, Fixture, formats, import},
    ontology, relative,
};

#[tokio::test]
async fn a_closure_loads_from_the_project_of_its_root() {
    let fixture = Fixture::new();
    fixture.write(".git/HEAD", "");
    let root = fixture.functional("apps/a.ofn", "a", None, &["b"], &[]);
    ontology(&fixture, "library/b.ofn", "b");
    let project = ProjectOntologies::of(&root, formats()).await.unwrap();
    let loader = LocalLoader::reading(formats()).project(project).build();
    let registry = SessionRegistry::new(common::pool(MemoryBudget::mebibytes(1)), loader);
    let resolution = registry.resolve(&import("a")).await.unwrap();
    assert_eq!(resolution.graph().components_in_dependency_order().len(), 2);
}

#[tokio::test]
async fn every_file_with_an_iri_is_a_candidate_and_an_import_of_it_is_ambiguous() {
    let fixture = Fixture::new();
    for file in ["z.ofn", "b/x.ofn", "a/x.ofn"] {
        ontology(&fixture, file, "x");
    }
    let project = ProjectOntologies::within(fixture.path(), formats());
    let scan = project.scan().await.unwrap();
    let candidates: Vec<_> = scan
        .candidates(&import("x"))
        .map(|it| relative(&fixture, it.path()))
        .collect();
    assert_eq!(candidates, ["a/x.ofn", "b/x.ofn", "z.ofn"]);
    // A folder named twice does not count twice.
    let loader = LocalLoader::reading(formats())
        .project(project)
        .directory(fixture.path().join("a"))
        .build();
    match loader.locate(&import("x")).await {
        Err(LoaderError::AmbiguousImport { candidates, .. }) => assert_eq!(candidates.len(), 3),
        other => panic!("expected AmbiguousImport, got {other:?}"),
    }
}

#[tokio::test]
async fn a_missing_import_names_the_files_that_could_not_be_read() {
    let fixture = Fixture::new();
    fixture.functional("a.ofn", "a", None, &["b"], &[]);
    let registry =
        || SessionRegistry::new(common::pool(MemoryBudget::mebibytes(1)), fixture.loader());
    assert!(matches!(
        registry().resolve(&import("a")).await,
        Err(RegistryError::ImportNotFound { .. })
    ));
    let broken = fixture.write("b.ofn", "Ontology(<http://example.org/b> oops");
    let error = registry().resolve(&import("a")).await.unwrap_err();
    assert!(error.to_string().contains("b.ofn"), "{error}");
    match error {
        RegistryError::Source(LoaderError::NotFoundAmongUnreadable {
            import: missing,
            unreadable,
        }) => {
            assert_eq!(*missing, import("b"));
            assert_eq!(unreadable, [broken]);
        }
        other => panic!("expected NotFoundAmongUnreadable, got {other:?}"),
    }
}

#[tokio::test]
async fn a_folder_that_does_not_exist_is_an_error() {
    let fixture = Fixture::new();
    let loader = LocalLoader::reading(formats())
        .directory(fixture.path().join("nowhere"))
        .build();
    assert!(matches!(
        loader.locate(&import("a")).await,
        Err(LoaderError::Io { .. })
    ));
}
