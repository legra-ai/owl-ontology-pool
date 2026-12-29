//! Concurrent first reads share one load; in-flight copies count against
//! the budget.

#![cfg(feature = "local-files")]

mod common;

use common::{Fixture, drain, import};
use futures_util::future::join_all;
use owl_ontology_pool::{InProcessPool, MemoryBudget};
use owl_structural_model::OntologyRegistry;

const READERS: usize = 8;

fn fixture_with(classes: usize) -> Fixture {
    let fixture = Fixture::new();
    let names: Vec<String> = (0..classes).map(|n| format!("C{n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    fixture.functional("big.ofn", "big", None, &[], &names);
    fixture
}

/// Open `READERS` streams before any is pulled, then drain them together.
async fn read_concurrently(fixture: &Fixture, pool: &InProcessPool, classes: usize) {
    let registry = fixture.registry(pool);
    let resolution = registry.resolve(&import("big")).await.unwrap();
    let handle = resolution
        .graph()
        .components_in_dependency_order()
        .flat_map(|component| component.members().cloned())
        .next()
        .unwrap();
    let mut streams = Vec::new();
    for _ in 0..READERS {
        streams.push(registry.items(&handle).await.unwrap());
    }
    let lengths = join_all(
        streams
            .into_iter()
            .map(|stream| async { drain(stream).await.len() }),
    )
    .await;
    assert_eq!(lengths, vec![classes; READERS]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_first_readers_decode_once() {
    let fixture = fixture_with(200);
    let budget = MemoryBudget::mebibytes(16);
    let pool = common::pool(budget);
    read_concurrently(&fixture, &pool, 200).await;
    let stats = pool.stats();
    assert_eq!((stats.loads(), stats.reloads()), (1, 0), "{stats}");
    assert!(stats.peak() <= budget.limit(), "{stats}");
    assert_eq!(
        stats.peak(),
        stats.resident(),
        "one copy, now resident: {stats}"
    );
    assert!(pool.contents()[0].is_resident());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn in_flight_copies_never_exceed_the_budget() {
    let fixture = fixture_with(400);
    let tables = common::pool(MemoryBudget::mebibytes(16));
    let registry = fixture.registry(&tables);
    registry.resolve(&import("big")).await.unwrap();
    // Beside the declarations there is room for a part of the body only.
    let tables = tables.stats().declarations();
    let budget = MemoryBudget::bytes(tables.get() + 8192);
    let pool = common::pool(budget);
    read_concurrently(&fixture, &pool, 400).await;
    let stats = pool.stats();
    assert!(stats.peak() + tables <= budget.limit(), "{stats}");
    assert!(
        stats.peak().get() > 0,
        "the in-flight copy was counted: {stats}"
    );
    assert_eq!(stats.resident().get(), 0, "{stats}");
    let report = &pool.contents()[0];
    assert!(report.size() > budget.limit(), "measured {}", report.size());
    assert!(!report.is_resident());
}
