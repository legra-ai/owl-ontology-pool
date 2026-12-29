//! The declarations on the stubs count towards the budget: they push bodies
//! out, stand separately in the statistics, and never stop the pool.

#![cfg(feature = "local-files")]

mod common;

use common::{Fixture, Formats, drain, import};
use owl_ontology_pool::{
    DocumentDigest, InProcessPool, LocalLoader, MemoryBudget, PoolStats, SessionRegistry,
};
use owl_structural_model::{
    ApproxBytes, OntologyHandle, OntologyPool, OntologyRegistry, Residency,
};

/// Two ontologies that import nothing, of `classes` classes each.
fn two(classes: usize) -> Fixture {
    let names: Vec<String> = (0..classes).map(|n| format!("Class{n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let fixture = Fixture::new();
    for name in ["a", "b"] {
        fixture.functional(&format!("{name}.ofn"), name, None, &[], &names);
    }
    fixture
}

/// One session over `fixture` and a pool of its own.
struct Session {
    pool: InProcessPool,
    registry: SessionRegistry<LocalLoader<Formats>>,
}

impl Session {
    fn new(fixture: &Fixture, budget: MemoryBudget) -> Self {
        let pool = common::pool(budget);
        let registry = fixture.registry(&pool);
        Self { pool, registry }
    }

    fn stats(&self) -> PoolStats {
        self.pool.stats()
    }

    async fn admit(&self, name: &str) -> OntologyHandle<DocumentDigest> {
        let resolution = self.registry.resolve(&import(name)).await;
        let resolution = resolution.expect("resolves");
        resolution
            .graph()
            .components_in_dependency_order()
            .find_map(|component| component.members().next().cloned())
            .expect("one ontology")
    }

    async fn admit_both(&self) -> [OntologyHandle<DocumentDigest>; 2] {
        [self.admit("a").await, self.admit("b").await]
    }

    async fn read(&self, handle: &OntologyHandle<DocumentDigest>) {
        let items = self.registry.items(handle).await.expect("readable");
        assert_eq!(drain(items).await.len(), 50);
    }
}

/// What a pool without pressure uses for both ontologies.
async fn roomy(fixture: &Fixture) -> PoolStats {
    let session = Session::new(fixture, MemoryBudget::mebibytes(16));
    for handle in &session.admit_both().await {
        session.read(handle).await;
    }
    session.stats()
}

fn budget(bytes: ApproxBytes) -> MemoryBudget {
    MemoryBudget::bytes(bytes.get())
}

#[tokio::test]
async fn declarations_stand_beside_the_bodies_and_count_once() {
    let fixture = two(50);
    let session = Session::new(&fixture, MemoryBudget::mebibytes(16));
    session.admit("a").await;
    let one = session.stats();
    assert!(one.declarations() > ApproxBytes::ZERO, "{one}");
    assert_eq!(one.resident(), ApproxBytes::ZERO, "{one}");
    assert!(!one.declarations_exceed_budget());

    // Another session of the same pool.
    let other = fixture.registry(&session.pool);
    other.resolve(&import("a")).await.expect("resolves");
    assert_eq!(session.stats().deduplicated(), 1);
    assert_eq!(session.stats().declarations(), one.declarations());

    session.admit("b").await;
    assert_eq!(
        session.stats().declarations(),
        one.declarations() + one.declarations(),
        "tables of the same names"
    );
    assert!(session.stats().to_string().contains("declarations 0.0 MiB"));
}

#[tokio::test]
async fn bodies_have_only_what_the_declarations_leave() {
    let fixture = two(50);
    let all = roomy(&fixture).await;
    assert_eq!(all.evictions(), 0, "{all}");

    for (budget, evictions) in [
        (budget(all.resident() + all.declarations()), 0),
        (budget(all.resident()), 1),
    ] {
        let session = Session::new(&fixture, budget);
        for handle in &session.admit_both().await {
            session.read(handle).await;
        }
        let stats = session.stats();
        assert_eq!(stats.evictions(), evictions, "{stats}");
        assert!(
            stats.peak() + stats.declarations() <= budget.limit(),
            "{stats}"
        );
    }
}

#[tokio::test]
async fn an_admission_evicts_a_body_for_its_declarations() {
    let fixture = two(50);
    let all = roomy(&fixture).await;
    let half = |bytes: ApproxBytes| bytes.get() / 2;
    let session = Session::new(
        &fixture,
        MemoryBudget::bytes(half(all.resident()) + half(all.declarations())),
    );
    let a = session.admit("a").await;
    session.read(&a).await;
    assert_eq!(
        session.pool.residency(&a),
        Residency::Resident,
        "{}",
        session.stats()
    );
    session.admit("b").await;
    assert_eq!(
        session.pool.residency(&a),
        Residency::Evicted,
        "{}",
        session.stats()
    );
}

#[tokio::test]
async fn the_pool_goes_on_when_the_declarations_alone_are_above_the_budget() {
    let fixture = two(50);
    let all = roomy(&fixture).await;
    let session = Session::new(&fixture, MemoryBudget::bytes(all.declarations().get() - 1));
    for handle in &session.admit_both().await {
        session.read(handle).await;
        assert_eq!(session.pool.residency(handle), Residency::Evicted);
    }
    let stats = session.stats();
    assert!(stats.declarations_exceed_budget(), "{stats}");
    assert_eq!(stats.declarations(), all.declarations());
    assert_eq!(stats.peak(), ApproxBytes::ZERO, "{stats}");
    assert_eq!(stats.loads(), 2, "{stats}");
}
