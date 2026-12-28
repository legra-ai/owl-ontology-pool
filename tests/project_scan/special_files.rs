//! Catalogs and ignore files that name or are something without an end.

use std::{fs::OpenOptions, path::Path, process::Command, sync::Arc, time::Duration};

use owl_ontology_pool::{
    LoaderError, ProjectDiagnostic, ProjectOntologies, ProjectScan, XmlCatalog,
};

use super::{
    common::{Fixture, formats},
    files, ontology, relative,
};

fn pipe(fixture: &Fixture, name: &str) {
    let made = Command::new("mkfifo")
        .arg(fixture.path().join(name))
        .status();
    assert!(made.expect("mkfifo").success());
}

/// The scan of the fixture, which must not wait for a writer of `pipe`.
async fn scan(fixture: &Fixture, pipe: &str) -> Arc<ProjectScan> {
    let project = ProjectOntologies::within(fixture.path(), formats());
    let scan = tokio::time::timeout(Duration::from_secs(20), project.scan()).await;
    if scan.is_err() {
        release(&fixture.path().join(pipe));
    }
    scan.expect("the scan waits for a named pipe")
        .expect("scan")
}

/// Let a thread go on that waits in opening `pipe`; the test could not end.
fn release(pipe: &Path) {
    let _ = OpenOptions::new().read(true).write(true).open(pipe);
}

fn not_regular(fixture: &Fixture, scan: &ProjectScan) -> Vec<String> {
    scan.diagnostics()
        .map(|it| match it {
            ProjectDiagnostic::NotARegularFile(path) => relative(fixture, path),
            other => panic!("{other}"),
        })
        .collect()
}

#[tokio::test]
async fn an_entry_that_names_a_pipe_or_folder_is_a_diagnostic() {
    // The format of the first is told by its name, of the second by its bytes.
    for name in ["pipe.ofn", "pipe.owl"] {
        let fixture = Fixture::new();
        ontology(&fixture, "a.ofn", "a");
        ontology(&fixture, "folder.ofn/c.ofn", "c");
        pipe(&fixture, name);
        fixture.write(
            "catalog-v001.xml",
            &format!(
                "<catalog><uri name=\"http://example.org/b\" uri=\"{name}\"/>\
                 <uri name=\"http://example.org/d\" uri=\"folder.ofn\"/></catalog>"
            ),
        );
        let scan = scan(&fixture, name).await;
        assert_eq!(not_regular(&fixture, &scan), ["folder.ofn", name]);
        assert_eq!(files(&fixture, &scan), ["a.ofn", "folder.ofn/c.ofn"]);
    }
}

#[tokio::test]
async fn a_next_catalog_that_is_a_pipe_is_a_diagnostic() {
    let fixture = Fixture::new();
    ontology(&fixture, "a.ofn", "a");
    pipe(&fixture, "next.xml");
    // Two catalogs chain to it; it is looked at and reported once.
    fixture.write(
        "catalog-v001.xml",
        "<catalog><nextCatalog catalog=\"next.xml\"/></catalog>",
    );
    let nested = "<catalog><nextCatalog catalog=\"../next.xml\"/></catalog>";
    let nested = fixture.write("nested/catalog-v001.xml", nested);
    let scan = scan(&fixture, "next.xml").await;
    assert_eq!(not_regular(&fixture, &scan), ["next.xml"]);
    assert_eq!(files(&fixture, &scan), ["a.ofn"]);
    let error = XmlCatalog::load(&nested).await.unwrap_err();
    assert!(matches!(error, LoaderError::NotARegularFile(_)), "{error}");
}

#[tokio::test]
async fn an_ignore_file_that_is_a_pipe_is_a_diagnostic() {
    let fixture = Fixture::new();
    ontology(&fixture, "a.ofn", "a");
    pipe(&fixture, ".gitignore");
    let scan = scan(&fixture, ".gitignore").await;
    let diagnostics: Vec<_> = scan.diagnostics().collect();
    assert!(
        matches!(
            diagnostics.as_slice(),
            [ProjectDiagnostic::IgnoreFile(LoaderError::NotARegularFile(
                _
            ))]
        ),
        "{diagnostics:?}"
    );
    assert_eq!(files(&fixture, &scan), ["a.ofn"]);
}

#[tokio::test]
async fn a_catalog_may_name_a_link_to_a_regular_file() {
    let fixture = Fixture::new();
    ontology(&fixture, "library/b.ofn", "b");
    fixture.write("project/.gitignore", "");
    std::os::unix::fs::symlink(
        fixture.path().join("library/b.ofn"),
        fixture.path().join("project/b.ofn"),
    )
    .unwrap();
    fixture.write(
        "project/catalog-v001.xml",
        "<catalog><uri name=\"http://example.org/b\" uri=\"b.ofn\"/></catalog>",
    );
    let project = ProjectOntologies::within(fixture.path().join("project"), formats());
    let scan = project.scan().await.unwrap();
    assert_eq!(scan.diagnostics().len(), 0);
    assert_eq!(scan.elsewhere().len(), 1);
}
