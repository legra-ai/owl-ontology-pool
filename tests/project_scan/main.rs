//! Finding the ontologies of a project by reading its files.

#![cfg(feature = "owl-functional")]

#[path = "../common/mod.rs"]
mod common;

mod catalogs;
mod folders;
#[cfg(unix)]
mod links;
mod loading;
mod locators;
#[cfg(all(feature = "rdf-xml", feature = "turtle"))]
mod rdf;
mod refresh;
#[cfg(unix)]
mod special_files;
mod terms;

use std::path::Path;

use common::Fixture;
use owl_ontology_pool::{ProjectOntologies, ProjectScan};

/// The scanned files below the fixture, with `/` between folders.
fn files(fixture: &Fixture, scan: &ProjectScan) -> Vec<String> {
    scan.ontologies()
        .map(|ontology| relative(fixture, ontology.path()))
        .collect()
}

fn relative(fixture: &Fixture, path: &Path) -> String {
    let relative = path.strip_prefix(fixture.path()).expect("in the fixture");
    let steps: Vec<_> = relative
        .iter()
        .map(|step| step.to_str().expect("Unicode"))
        .collect();
    steps.join("/")
}

/// The files the project of `file` holds.
async fn project_files(fixture: &Fixture, file: &str) -> Vec<String> {
    let project = ProjectOntologies::of(&fixture.path().join(file)).await;
    let scan = project.expect("project").scan().await.expect("scan");
    assert_eq!(
        scan.diagnostics().len(),
        0,
        "{:?}",
        scan.diagnostics().next()
    );
    files(fixture, &scan)
}

/// A minimal ontology called `name` in `file`.
fn ontology(fixture: &Fixture, file: &str, name: &str) {
    fixture.functional(file, name, None, &[], &[]);
}
