//! When files are read.

use std::sync::Arc;

use owl_ontology_pool::{LoaderError, ProjectOntologies};

use super::{
    common::{Fixture, formats, import},
    ontology,
};

#[tokio::test]
async fn files_are_read_once_and_again_on_refresh() {
    let fixture = Fixture::new();
    ontology(&fixture, "a.ofn", "a");
    let project = ProjectOntologies::within(fixture.path(), formats());
    let shared = project.clone();
    let (first, second) = tokio::join!(project.scan(), shared.scan());
    let (first, second) = (first.unwrap(), second.unwrap());
    assert!(Arc::ptr_eq(&first, &second), "one scan serves both");

    ontology(&fixture, "b.ofn", "b");
    std::fs::remove_file(fixture.path().join("a.ofn")).unwrap();
    assert!(Arc::ptr_eq(&first, &shared.scan().await.unwrap()));
    let refreshed = project.refresh().await.unwrap();
    assert!(Arc::ptr_eq(&refreshed, &shared.scan().await.unwrap()));
    assert_eq!(refreshed.candidates(&import("a")).len(), 0);
    assert_eq!(refreshed.candidates(&import("b")).len(), 1);
    assert_eq!(
        first.candidates(&import("a")).len(),
        1,
        "a result never changes"
    );
}

#[tokio::test]
async fn a_failed_refresh_keeps_the_earlier_result() {
    let fixture = Fixture::new();
    ontology(&fixture, "sub/a.ofn", "a");
    let project = ProjectOntologies::within(fixture.path().join("sub"), formats());
    project.scan().await.unwrap();
    std::fs::remove_dir_all(fixture.path().join("sub")).unwrap();
    assert!(matches!(
        project.refresh().await,
        Err(LoaderError::Io { .. })
    ));
    assert_eq!(project.scan().await.unwrap().ontologies().len(), 1);
}
