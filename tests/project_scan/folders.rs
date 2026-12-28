//! Which folder is scanned, and which files in it.

use owl_ontology_pool::ProjectOntologies;

use super::{
    common::{Fixture, formats},
    files, ontology, project_files, relative,
};

#[tokio::test]
async fn the_nearest_git_folder_is_the_project() {
    let fixture = Fixture::new();
    fixture.write(".git/HEAD", "");
    fixture.write("inner/.git", "gitdir: elsewhere");
    ontology(&fixture, "outer.ofn", "outer");
    ontology(&fixture, "inner/a/x.ofn", "x");
    ontology(&fixture, "inner/b/y.ofn", "y");
    assert_eq!(
        project_files(&fixture, "inner/a/x.ofn").await,
        ["inner/a/x.ofn", "inner/b/y.ofn"]
    );
    assert_eq!(project_files(&fixture, "outer.ofn").await.len(), 3);
}

#[tokio::test]
async fn without_git_only_the_own_folder_and_below_is_scanned() {
    let fixture = Fixture::new();
    ontology(&fixture, "outside.ofn", "outside");
    ontology(&fixture, "own/x.ofn", "x");
    ontology(&fixture, "own/below/y.ofn", "y");
    let project = ProjectOntologies::of(&fixture.path().join("own/x.ofn"), formats())
        .await
        .unwrap();
    if project.folder() != fixture.path().join("own") {
        // The temporary folder of this machine is in a repository.
        assert!(fixture.path().starts_with(project.folder()));
        return;
    }
    let scan = project.scan().await.unwrap();
    assert_eq!(files(&fixture, &scan), ["own/below/y.ofn", "own/x.ofn"]);
}

#[tokio::test]
async fn nested_ignore_files_and_negation_count() {
    let fixture = Fixture::new();
    fixture.write(".git/HEAD", "");
    fixture.write(".gitignore", "target/\n*.tmp.ofn\n/only-here.ofn\n");
    fixture.write("sub/.gitignore", "!kept.tmp.ofn\nprivate.ofn\n");
    for file in [
        "a.ofn",
        "a.tmp.ofn",
        "only-here.ofn",
        "target/out.ofn",
        "sub/kept.tmp.ofn",
        "sub/other.tmp.ofn",
        "sub/only-here.ofn",
        "sub/private.ofn",
        "sub/target/out.ofn",
        "private.ofn",
        ".hidden.ofn",
        ".hidden/x.ofn",
    ] {
        ontology(&fixture, file, "x");
    }
    assert_eq!(
        project_files(&fixture, "a.ofn").await,
        [
            "a.ofn",
            "private.ofn",
            "sub/kept.tmp.ofn",
            "sub/only-here.ofn"
        ]
    );
}

#[tokio::test]
async fn the_own_folder_is_scanned_even_if_it_is_ignored_or_hidden() {
    let fixture = Fixture::new();
    fixture.write(".git/HEAD", "");
    fixture.write(".gitignore", "target/\n");
    fixture.write("target/onto/.gitignore", "draft.ofn\n");
    for file in [
        "a.ofn",
        "target/other/z.ofn",
        "target/onto/x.ofn",
        "target/onto/draft.ofn",
        "target/onto/below/y.ofn",
        ".cache/h.ofn",
    ] {
        ontology(&fixture, file, "x");
    }
    assert_eq!(
        project_files(&fixture, "target/onto/x.ofn").await,
        ["a.ofn", "target/onto/below/y.ofn", "target/onto/x.ofn"]
    );
    assert_eq!(
        project_files(&fixture, ".cache/h.ofn").await,
        [".cache/h.ofn", "a.ofn"]
    );
}

#[tokio::test]
async fn a_named_folder_obeys_only_the_rules_inside_it() {
    let fixture = Fixture::new();
    fixture.write(".git/HEAD", "");
    fixture.write(".gitignore", "target/\n*.ofn\n");
    fixture.write("target/.hidden/.gitignore", "draft.ofn\n");
    ontology(&fixture, "target/.hidden/x.ofn", "x");
    ontology(&fixture, "target/.hidden/draft.ofn", "x");
    let named = ProjectOntologies::within(fixture.path().join("target/.hidden"), formats());
    let scan = named.scan().await.unwrap();
    assert_eq!(files(&fixture, &scan), ["target/.hidden/x.ofn"]);
}

#[tokio::test]
async fn a_file_in_a_new_folder_has_a_project_already() {
    let fixture = Fixture::new();
    fixture.write(".git/HEAD", "");
    ontology(&fixture, "a.ofn", "a");
    let project = ProjectOntologies::of(&fixture.path().join("not/yet/there.ofn"), formats())
        .await
        .unwrap();
    let scan = project.scan().await.unwrap();
    assert_eq!(files(&fixture, &scan), ["a.ofn"]);
    let unread: Vec<_> = scan.diagnostics().filter_map(|it| it.path()).collect();
    assert_eq!(unread.len(), 1);
    assert_eq!(relative(&fixture, unread[0]), "not/yet");
}
