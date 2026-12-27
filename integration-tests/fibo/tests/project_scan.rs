//! Scan a FIBO tree for its ontologies, without its catalog, and check every
//! name against a complete read of the document. See README.md for the
//! command.

use std::{path::Path, time::Instant};

use futures_util::StreamExt;
use owl_ontology_pool::{LocalLoader, ProjectOntologies};
use owl_ontology_pool_fibo::{FiboRelease, PeakRss};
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
    let project = ProjectOntologies::within(&tree);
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
    let loader = LocalLoader::builder().build();
    let started = Instant::now();
    let (mut terms, mut by_namespace) = (0, 0);
    let mut last = None;
    for ontology in scan.ontologies() {
        let summary = loader.summarize(ontology.source()).await.expect("document");
        let (header, declarations) = summary.into_parts();
        assert_eq!(header.id(), ontology.id(), "{ontology:?}");
        for (term, _) in declarations.iter() {
            terms += 1;
            by_namespace += usize::from(scan.candidates_for_term(term).any(|it| it == ontology));
            last = Some(term.clone());
        }
    }
    println!(
        "complete read {:?}; of {terms} declarations {by_namespace} are found by the namespace",
        started.elapsed()
    );
    let term = last.expect("FIBO declares terms");
    let started = Instant::now();
    let found = scan.declaring_term(&term).collect::<Vec<_>>().await;
    assert!(!found.is_empty() && found.iter().all(Result::is_ok));
    println!(
        "search of every document for one term {:?}",
        started.elapsed()
    );
}
