//! Load the pinned FIBO imports closure through the registry with a budget
//! smaller than FIBO, and read it in dependency order without thrashing.
//! Slow and networked; see README.md for the command.

use std::path::Path;

use owl_ontology_pool_fibo::{FiboRun, RunConfig};

#[tokio::test(flavor = "current_thread")]
#[ignore = "downloads FIBO and runs for minutes; run explicitly"]
async fn fibo_closure_loads_through_the_registry_under_budget() {
    let cache = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let run = FiboRun::execute(RunConfig::from_env(cache))
        .await
        .unwrap_or_else(|error| panic!("FIBO run failed: {error}"));
    println!("{run}");

    let budget = run.after_scan.budget().limit().get();
    assert!(
        run.closure_bytes() > budget,
        "the budget must be smaller than FIBO"
    );
    assert!(run.after_scan.evictions() > 0, "the budget forces eviction");
    assert!(run.axioms > 0, "no axioms streamed");
    assert!(
        run.annotations > 0,
        "FIBO ontologies carry annotations of their own"
    );
    // Dependency order reads each ontology at most once more; thrash would
    // already have panicked (`PoolSettings::for_tests`).
    let stats = run.after_scan;
    assert_eq!(
        (stats.refused_loads(), stats.abandoned_loads()),
        (0, 0),
        "every read reached its end: {stats}"
    );
    let rereads: Vec<_> = run.contents.iter().filter(|c| c.reloads() > 1).collect();
    assert!(rereads.is_empty(), "reloaded more than once: {rereads:?}");
    assert!(
        run.contents.iter().all(|c| c.loads() == 1),
        "each content stored once"
    );
    assert_eq!(run.after_scan.dropped_pins(), 0);
    assert!(
        run.after_scan.peak() <= run.after_scan.budget().limit(),
        "peak residency within the budget: {}",
        run.after_scan
    );
}
