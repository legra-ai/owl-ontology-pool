//! Scan a FIBO tree for its ontologies, without its catalog, and check every
//! name against a complete read of the document. See README.md for the
//! command.

use std::{path::Path, time::Instant};

use futures_util::StreamExt;
use owl_ontology_pool::{LocalLoader, ProjectOntologies};
use owl_ontology_pool_fibo::{FiboRelease, PeakRss, formats::formats};
use owl_structural_model::OntologyLoader;

#[tokio::test(flavor = "current_thread")]
#[ignore = "downloads FIBO unless FIBO_DIR names a tree; run explicitly"]
async fn a_scan_finds_every_fibo_ontology_under_its_name() {
    let tree = std::env::var_os("FIBO_DIR").map_or_else(
        || {
            FiboRelease::PINNED
                .checkout(Path::new(env!("CARGO_TARGET_TMPDIR")))
                .expect("FIBO")
        },
        Into::into,
    );
    let project = ProjectOntologies::within(&tree, formats());
    let before = PeakRss::now().expect("resident set size");
    let started = Instant::now();
    let scan = project.scan().await.expect("scan");
    let first = started.elapsed();
    let after = PeakRss::now().expect("resident set size");
    let started = Instant::now();
    project.refresh().await.expect("refresh");
    println!(
        "ontologies {}, diagnostics {}, first scan {first:?}, refresh {:?}, \
         peak RSS {:.1} MiB before, {:.1} MiB after",
        scan.ontologies().len(),
        scan.diagnostics().len(),
        started.elapsed(),
        before.mebibytes(),
        after.mebibytes(),
    );
    for diagnostic in scan.diagnostics() {
        println!("{diagnostic}");
    }
    assert!(
        scan.ontologies().len() > 180,
        "FIBO has about 300 documents"
    );
    let loader = LocalLoader::reading(formats()).build();
    let started = Instant::now();
    let (mut declarations, mut by_namespace) = (0, 0);
    // The declarations whose document the namespace does not name.
    let mut missed = Vec::new();
    for ontology in scan.ontologies() {
        let summary = loader.summarize(ontology.source()).await.expect("document");
        assert_eq!(summary.header().id(), ontology.id(), "{ontology:?}");
        for (term, _) in summary.declarations().iter() {
            let term = term.to_owned();
            declarations += 1;
            if scan.candidates_for_term(&term).any(|it| it == ontology) {
                by_namespace += 1;
            } else {
                missed.push(term);
            }
        }
    }
    println!(
        "complete read {:?}; of {declarations} declarations {by_namespace} are found by the namespace",
        started.elapsed()
    );
    let (mut unknown, mut also_declared, mut only_named) = (0, 0, 0);
    for term in &missed {
        let mut kinds = Vec::new();
        for candidate in scan.candidates_for_term(term) {
            kinds.push(
                candidate
                    .declared_kinds(&formats(), term)
                    .await
                    .expect("document"),
            );
        }
        match kinds.as_slice() {
            [] => unknown += 1,
            kinds if kinds.iter().any(|it| !it.is_empty()) => also_declared += 1,
            _ => only_named += 1,
        }
    }
    println!(
        "of the other {}: {unknown} without a candidate, {also_declared} with a candidate that \
         declares the term too, {only_named} with candidates that do not",
        missed.len()
    );
    let term = missed
        .pop()
        .expect("FIBO declares terms of other namespaces");
    let formats = formats();
    let started = Instant::now();
    let found = scan
        .declaring_term(&formats, &term)
        .collect::<Vec<_>>()
        .await;
    assert!(!found.is_empty() && found.iter().all(Result::is_ok));
    println!(
        "search of every document for one term {:?}",
        started.elapsed()
    );
}
