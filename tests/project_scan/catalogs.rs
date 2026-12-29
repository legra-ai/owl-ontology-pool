//! Protégé catalogs found in the project.

use std::path::PathBuf;

use owl_ontology_pool::{
    LoaderError, LocalLoader, ProjectDiagnostic, ProjectOntologies, ProjectScan, XmlCatalog,
};
use owl_structural_model::{DocumentSource, OntologyLoader};

use super::{
    common::{EX, Fixture, formats, import},
    ontology, relative,
};

/// Write a catalog with `entries` (name under `EX`, reference) to `folder`.
fn catalog(fixture: &Fixture, folder: &str, entries: &[(&str, &str)]) -> PathBuf {
    let entries: String = entries
        .iter()
        .map(|(name, uri)| format!("<uri name=\"{EX}{name}\" uri=\"{uri}\"/>"))
        .collect();
    fixture.write(
        &format!("{folder}/catalog-v001.xml"),
        &format!(
            "<catalog xmlns=\"urn:oasis:names:tc:entity:xmlns:xml:catalog\">{entries}</catalog>"
        ),
    )
}

fn choice(fixture: &Fixture, scan: &ProjectScan, name: &str) -> Option<String> {
    scan.choice(&import(name))
        .map(|it| relative(fixture, it.path()))
}

async fn located(fixture: &Fixture, name: &str) -> Result<Option<DocumentSource>, LoaderError> {
    let project = ProjectOntologies::within(fixture.path().join("project"), formats());
    let loader = LocalLoader::reading(formats()).project(project).build();
    loader.locate(&import(name)).await
}

#[tokio::test]
async fn a_catalog_adds_files_from_elsewhere() {
    let fixture = Fixture::new();
    ontology(&fixture, "project/a.ofn", "a");
    ontology(&fixture, "library/b.ofn", "b");
    catalog(
        &fixture,
        "project",
        &[
            ("b", "../library/b.ofn"),
            ("old-a", "a.ofn"),
            ("a", "../library/b.ofn"),
        ],
    );
    let project = ProjectOntologies::within(fixture.path().join("project"), formats());
    let scan = project.scan().await.unwrap();
    assert_eq!(scan.diagnostics().len(), 0);
    assert_eq!((scan.ontologies().len(), scan.elsewhere().len()), (1, 1));
    assert_eq!(
        choice(&fixture, &scan, "b").as_deref(),
        Some("library/b.ofn")
    );
    // Another name for a file of the project.
    assert_eq!(
        choice(&fixture, &scan, "old-a").as_deref(),
        Some("project/a.ofn")
    );
    // What the files of the project declare comes first.
    assert_eq!(
        choice(&fixture, &scan, "a").as_deref(),
        Some("project/a.ofn")
    );
    assert!(located(&fixture, "b").await.unwrap().is_some());
}

#[tokio::test]
async fn an_entry_without_a_file_is_a_diagnostic_and_the_search_goes_on() {
    let fixture = Fixture::new();
    ontology(&fixture, "project/a.ofn", "a");
    ontology(&fixture, "library/b.ofn", "b");
    catalog(
        &fixture,
        "project",
        &[
            ("a", "gone.ofn"),
            ("c", "gone.ofn"),
            ("b", "../library/b.ofn"),
        ],
    );
    let scan = ProjectOntologies::within(fixture.path().join("project"), formats())
        .scan()
        .await
        .unwrap();
    assert_eq!(scan.diagnostics().len(), 2);
    for diagnostic in scan.diagnostics() {
        assert!(matches!(diagnostic, ProjectDiagnostic::CatalogEntry { .. }));
    }
    assert_eq!(
        choice(&fixture, &scan, "a").as_deref(),
        Some("project/a.ofn")
    );
    assert_eq!(
        choice(&fixture, &scan, "b").as_deref(),
        Some("library/b.ofn")
    );
    // The error names the entry's file only for the IRI of that entry.
    match located(&fixture, "c").await {
        Err(LoaderError::NotFoundAmongUnreadable { unreadable, .. }) => {
            assert_eq!(unreadable, [fixture.path().join("project/gone.ofn")]);
        }
        other => panic!("expected NotFoundAmongUnreadable, got {other:?}"),
    }
    assert!(located(&fixture, "unknown").await.unwrap().is_none());
}

#[tokio::test]
async fn a_catalog_above_all_copies_decides_and_one_beside_a_copy_does_not() {
    let fixture = Fixture::new();
    for file in ["project/shop/x.ofn", "project/shop/archive/x.ofn"] {
        ontology(&fixture, file, "x");
    }
    // Protégé wrote it when the archived file was opened.
    catalog(&fixture, "project/shop/archive", &[("x", "x.ofn")]);
    assert!(matches!(
        located(&fixture, "x").await,
        Err(LoaderError::AmbiguousImport { candidates, .. }) if candidates.len() == 2
    ));

    let project = ProjectOntologies::within(fixture.path().join("project"), formats());
    catalog(&fixture, "project", &[("x", "shop/archive/x.ofn")]);
    let scan = project.refresh().await.unwrap();
    assert_eq!(
        choice(&fixture, &scan, "x").as_deref(),
        Some("project/shop/archive/x.ofn")
    );
    // The deepest catalog above both wins.
    catalog(&fixture, "project/shop", &[("x", "x.ofn")]);
    let scan = project.refresh().await.unwrap();
    assert_eq!(
        choice(&fixture, &scan, "x").as_deref(),
        Some("project/shop/x.ofn")
    );
    assert_eq!(
        scan.candidates(&import("x")).len(),
        2,
        "both stay candidates"
    );
    assert!(located(&fixture, "x").await.unwrap().is_some());
}

#[tokio::test]
async fn catalogs_that_name_different_files_elsewhere_leave_it_open() {
    let fixture = Fixture::new();
    ontology(&fixture, "library/1.ofn", "x");
    ontology(&fixture, "library/2.ofn", "x");
    catalog(&fixture, "project/a", &[("x", "../../library/1.ofn")]);
    catalog(&fixture, "project/b", &[("x", "../../library/2.ofn")]);
    assert!(matches!(
        located(&fixture, "x").await,
        Err(LoaderError::AmbiguousImport { candidates, .. }) if candidates.len() == 2
    ));
}

#[tokio::test]
async fn broken_and_circular_catalogs_do_not_stop_the_scan() {
    let fixture = Fixture::new();
    ontology(&fixture, "project/a.ofn", "a");
    ontology(&fixture, "library/b.ofn", "b");
    fixture.write(
        "project/broken/catalog-v001.xml",
        "<catalog><uri name=</catalog>",
    );
    fixture.write(
        "project/catalog-v001.xml",
        &format!(
            "<catalog><nextCatalog catalog=\"catalog-v001.xml\"/>\
             <nextCatalog catalog=\"nowhere.xml\"/>\
             <uri name=\"{EX}b\" uri=\"../library/b.ofn\"/></catalog>"
        ),
    );
    let scan = ProjectOntologies::within(fixture.path().join("project"), formats())
        .scan()
        .await
        .unwrap();
    assert_eq!(scan.ontologies().len(), 1);
    assert_eq!(
        choice(&fixture, &scan, "b").as_deref(),
        Some("library/b.ofn")
    );
    let unread: Vec<_> = scan
        .diagnostics()
        .map(|diagnostic| {
            assert!(matches!(diagnostic, ProjectDiagnostic::Catalog(_)));
            relative(&fixture, diagnostic.path().unwrap())
        })
        .collect();
    assert_eq!(
        unread,
        ["project/broken/catalog-v001.xml", "project/nowhere.xml"]
    );
}

#[tokio::test]
async fn a_catalog_over_its_limit_is_a_diagnostic() {
    const LIMIT: usize = 16 * 1024 * 1024;
    let fixture = Fixture::new();
    ontology(&fixture, "library/b.ofn", "b");
    let text = format!("<catalog><uri name=\"{EX}b\" uri=\"../library/b.ofn\"/></catalog>");
    // Exactly the limit is read, one byte more is not.
    for (size, is_read) in [(LIMIT, true), (LIMIT + 1, false)] {
        fixture.write(
            "project/catalog-v001.xml",
            &(text.clone() + &" ".repeat(size - text.len())),
        );
        let project = ProjectOntologies::within(fixture.path().join("project"), formats());
        let scan = project.scan().await.unwrap();
        assert_eq!(scan.elsewhere().len(), usize::from(is_read));
        let too_large = |it| matches!(it, &ProjectDiagnostic::CatalogTooLarge { .. });
        assert_eq!(scan.diagnostics().len(), usize::from(!is_read));
        assert!(scan.diagnostics().all(too_large));
        let loaded = XmlCatalog::load(&fixture.path().join("project/catalog-v001.xml")).await;
        match loaded {
            Ok(catalog) => assert!(is_read && catalog.len() == 1),
            Err(LoaderError::CatalogTooLarge { .. }) => assert!(!is_read),
            Err(other) => panic!("{other}"),
        }
    }
}
