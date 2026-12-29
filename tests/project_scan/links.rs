//! Symbolic links are not followed.

use std::os::unix::fs::symlink;

use super::{
    common::{Fixture, formats},
    ontology, project_files,
};

#[tokio::test]
async fn loops_end_and_linked_files_are_not_read_twice() {
    let fixture = Fixture::new();
    fixture.write(".git/HEAD", "");
    ontology(&fixture, "a.ofn", "a");
    ontology(&fixture, "sub/b.ofn", "b");
    symlink(fixture.path(), fixture.path().join("sub/loop")).unwrap();
    symlink(
        fixture.path().join("a.ofn"),
        fixture.path().join("copy.ofn"),
    )
    .unwrap();
    assert_eq!(
        project_files(&fixture, "a.ofn").await,
        ["a.ofn", "sub/b.ofn"]
    );
    // The own folder is `sub`, named through a link.
    symlink(fixture.path().join("sub"), fixture.path().join("alias")).unwrap();
    assert_eq!(
        project_files(&fixture, "alias/b.ofn").await,
        ["a.ofn", "sub/b.ofn"]
    );
}

#[tokio::test]
async fn an_own_folder_linked_from_elsewhere_is_scanned() {
    let (fixture, elsewhere) = (Fixture::new(), Fixture::new());
    fixture.write(".git/HEAD", "");
    ontology(&fixture, "a.ofn", "a");
    ontology(&elsewhere, "x.ofn", "x");
    symlink(elsewhere.path(), fixture.path().join("linked")).unwrap();
    assert_eq!(project_files(&fixture, "a.ofn").await, ["a.ofn"]);
    assert_eq!(
        project_files(&fixture, "linked/x.ofn").await,
        ["a.ofn", "linked/x.ofn"]
    );
}

#[tokio::test]
async fn parent_steps_are_taken_before_the_project_is_looked_for() {
    let fixture = Fixture::new();
    fixture.write("one/.git/HEAD", "");
    fixture.write("two/.git/HEAD", "");
    ontology(&fixture, "one/a.ofn", "a");
    ontology(&fixture, "two/b.ofn", "b");
    let file = fixture.path().join("one/../two/b.ofn");
    let project = owl_ontology_pool::ProjectOntologies::of(&file, formats())
        .await
        .unwrap();
    assert!(project.folder().ends_with("two"));
    assert_eq!(project.scan().await.unwrap().ontologies().len(), 1);
}
