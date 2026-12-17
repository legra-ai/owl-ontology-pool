//! Deduplication, eviction, reload and digest verification of the pool.

mod common;

use common::{Fixture, drain, import, tiny_budget};
use owl_ontology_pool::{InProcessPool, MemoryBudget};
use owl_structural_model::{OntologyPin, OntologyPool, OntologyRegistry, RegistryError, Residency};

fn handles(
    resolution: &owl_structural_model::Resolution<owl_ontology_pool::DocumentDigest>,
) -> Vec<owl_structural_model::OntologyHandle<owl_ontology_pool::DocumentDigest>> {
    resolution
        .graph()
        .components_in_dependency_order()
        .flat_map(|component| component.members().cloned())
        .collect()
}

#[tokio::test]
async fn two_registries_share_one_copy_per_content() {
    let first = Fixture::new();
    let second = Fixture::new();
    for fixture in [&first, &second] {
        fixture.functional("a.ofn", "a", None, &["b"], &["A1", "A2"]);
        fixture.functional("b.ofn", "b", None, &[], &["B1"]);
    }
    let pool = InProcessPool::new(MemoryBudget::mebibytes(64));
    let (first, second) = (first.registry(&pool), second.registry(&pool));
    let one = first.resolve(&import("a")).await.unwrap();
    let two = second.resolve(&import("a")).await.unwrap();
    assert_eq!(pool.stats().loads(), 0, "resolution decodes no axioms");
    for (registry, resolution) in [(&first, &one), (&second, &two)] {
        for handle in handles(resolution) {
            drain(registry.axioms(&handle).await.unwrap()).await;
        }
    }

    let digests = |r| handles(r).iter().map(|h| *h.content()).collect::<Vec<_>>();
    assert_eq!(
        digests(&one),
        digests(&two),
        "identical bytes, identical content"
    );
    assert_ne!(
        handles(&one)[0].source(),
        handles(&two)[0].source(),
        "different locations"
    );
    let stats = pool.stats();
    assert_eq!(pool.contents().len(), 2);
    assert_eq!(stats.loads(), 2);
    assert_eq!(stats.deduplicated(), 2);
    assert_eq!(stats.released_pins(), 4);
    assert_eq!(stats.dropped_pins(), 0);
}

#[tokio::test]
async fn evicted_ontologies_reload_once_in_dependency_order() {
    let fixture = Fixture::new();
    fixture.functional("a.ofn", "a", None, &["b", "c"], &["A"]);
    fixture.functional("b.ofn", "b", None, &["c"], &["B"]);
    fixture.functional("c.ofn", "c", None, &[], &["C1", "C2"]);
    let pool = InProcessPool::new(tiny_budget());
    let registry = fixture.registry(&pool);
    let resolution = registry.resolve(&import("a")).await.unwrap();
    let handles = handles(&resolution);
    assert_eq!(handles.len(), 3);
    for handle in &handles {
        assert_eq!(registry.pool().residency(handle), Residency::Evicted);
    }
    let mut counts = Vec::new();
    for handle in &handles {
        counts.push(drain(registry.axioms(handle).await.unwrap()).await.len());
    }
    assert_eq!(counts, [2, 1, 1], "dependency order: c, b, a");
    assert_eq!((pool.stats().loads(), pool.stats().reloads()), (3, 0));
    for handle in &handles {
        drain(registry.axioms(handle).await.unwrap()).await;
    }
    let stats = pool.stats();
    assert_eq!((stats.loads(), stats.reloads()), (3, 3));
    assert!(stats.evictions() >= 5);
    assert!(pool.contents().iter().all(|c| c.reloads() == 1));
}

#[tokio::test]
async fn a_stream_keeps_its_ontology_resident() {
    let fixture = Fixture::new();
    fixture.functional("a.ofn", "a", None, &["b"], &["A"]);
    fixture.functional("b.ofn", "b", None, &[], &["B"]);
    let pool = InProcessPool::new(tiny_budget());
    let registry = fixture.registry(&pool);
    let handles = handles(&registry.resolve(&import("a")).await.unwrap());
    let reading = registry.axioms(&handles[0]).await.unwrap();
    let other = registry.axioms(&handles[1]).await.unwrap();
    assert_eq!(pool.residency(&handles[0]), Residency::Resident);
    drop((reading, other));
    let _ = drain(registry.axioms(&handles[0]).await.unwrap()).await;
    assert_eq!(pool.residency(&handles[1]), Residency::Evicted);
}

#[tokio::test]
async fn a_reload_of_changed_bytes_fails_with_content_changed() {
    let fixture = Fixture::new();
    let path = fixture.functional("a.ofn", "a", None, &[], &["A"]);
    let pool = InProcessPool::new(tiny_budget());
    let registry = fixture.registry(&pool);
    let handle = handles(&registry.resolve(&import("a")).await.unwrap()).remove(0);
    assert_eq!(
        drain(registry.axioms(&handle).await.unwrap()).await.len(),
        1
    );
    // Releasing a pin lets the pool evict down to its budget.
    registry.pool().pin(&handle).release().await.unwrap();
    assert_eq!(registry.pool().residency(&handle), Residency::Evicted);

    std::fs::write(
        &path,
        common::OntologyText::functional("a", None, &[], &["A", "Extra"]),
    )
    .unwrap();
    match registry.axioms(&handle).await {
        Err(RegistryError::ContentChanged {
            source_doc,
            expected,
            found,
        }) => {
            assert_eq!(*source_doc, *handle.source());
            assert_eq!(expected, *handle.content());
            assert_ne!(found, expected);
        }
        other => panic!("expected ContentChanged, got {other:?}"),
    }
}
