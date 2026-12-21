//! The pool core is reusable: instantiated here with a composite content
//! identity (a graph at a commit) and a loader that reads an in-memory
//! store, not files. Sharing, eviction to stubs, reload, content
//! verification, thrash detection and the catalog-free session registry all
//! work unchanged, and declarations are looked up in the store instead of
//! being held on the stubs.

mod common;
mod stored_graphs;

use std::sync::{Arc, atomic::Ordering};

use common::{drain, drain_items};
use futures_util::{StreamExt, future::join_all};
use owl_ontology_pool::{
    ContentPool, FaultResponse, MemoryBudget, PoolSettings, PoolStats, SessionRegistry,
};
use owl_structural_model::{
    Axiom, ImportIri, OntologyHandle, OntologyPin, OntologyPool, OntologyRegistry, RegistryError,
    Residency, ThrashCause,
};
use stored_graphs::{GraphAtCommit, GraphLoader, Store, StoredDeclarations, StoredGraph, iri};

/// The pool of this test: keyed by a composite identity, with stubs that
/// keep a storage reference.
type GraphPool = ContentPool<GraphAtCommit, StoredDeclarations>;
type Registry = SessionRegistry<GraphLoader, GraphPool>;

/// `a` imports `b` and says its first class is a subclass of `b`'s.
fn store() -> Arc<Store> {
    let store = Arc::new(Store::default());
    let classes = |name: &str| (0..40).map(|n| format!("{name}#C{n}")).collect();
    store.put(
        "a",
        StoredGraph {
            commit: 1,
            imports: vec!["b"],
            classes: classes("a"),
            uses: vec!["b#C0", "nowhere#C0"],
        },
    );
    store.put(
        "b",
        StoredGraph {
            commit: 1,
            classes: classes("b"),
            ..StoredGraph::default()
        },
    );
    store
}

/// A pool for tests: it panics on thrashing and on forgotten pins.
fn pool(budget: MemoryBudget) -> GraphPool {
    GraphPool::from_config(&PoolSettings::for_tests(budget))
}

fn registry(pool: &GraphPool, store: &Arc<Store>) -> Registry {
    SessionRegistry::builder(pool.clone(), GraphLoader::new(store)).build()
}

/// The handles of the closure of `a`: `b` first, then `a`.
async fn closure(registry: &Registry) -> [OntologyHandle<GraphAtCommit>; 2] {
    let resolution = registry
        .resolve(&ImportIri::new(iri("a")))
        .await
        .expect("resolves");
    let handles: Vec<_> = resolution
        .graph()
        .components_in_dependency_order()
        .flat_map(|component| component.members().cloned())
        .collect();
    handles.try_into().expect("two graphs")
}

async fn read(registry: &Registry, handle: &OntologyHandle<GraphAtCommit>) -> Vec<Axiom> {
    drain(registry.items(handle).await.expect("readable")).await
}

/// A budget that holds the larger graph of the closure, and not both.
async fn one_graph_budget(store: &Arc<Store>) -> MemoryBudget {
    let pool = pool(MemoryBudget::mebibytes(16));
    let registry = registry(&pool, store);
    for handle in closure(&registry).await {
        read(&registry, &handle).await;
    }
    let largest = pool
        .contents()
        .iter()
        .map(|content| content.size().get())
        .max()
        .expect("two contents");
    MemoryBudget::bytes(largest + 64)
}

#[tokio::test]
async fn content_is_keyed_by_the_composite_identity_and_stored_once() {
    let store = store();
    let pool = pool(MemoryBudget::mebibytes(16));
    let first = registry(&pool, &store);
    let [b, a] = closure(&first).await;
    assert_eq!((b.content().commit, a.content().commit), ([1; 36], [1; 36]));
    assert_ne!(b.content().graph, a.content().graph);
    assert!(size_of::<GraphAtCommit>() > 32, "not a 32-byte digest");
    assert_eq!(read(&first, &b).await.len(), 40);
    assert_eq!(
        read(&first, &a).await.len(),
        41,
        "40 declarations and one subclass axiom"
    );

    // A second session over the same pool resolves the same graphs: nothing
    // is summarized or decoded again.
    let second = registry(&pool, &store);
    let [b_again, a_again] = closure(&second).await;
    assert_eq!(
        (b_again.content(), a_again.content()),
        (b.content(), a.content())
    );
    assert_eq!(second.loader().summaries.load(Ordering::Relaxed), 0);
    read(&second, &a_again).await;
    assert_eq!(second.loader().opens.load(Ordering::Relaxed), 0);
    let stats = pool.stats();
    assert_eq!(
        (stats.loads(), stats.reloads(), stats.deduplicated()),
        (2, 0, 2),
        "{stats}"
    );
}

#[tokio::test]
async fn imported_declarations_are_looked_up_in_the_store_and_never_decoded() {
    let store = store();
    let pool = pool(MemoryBudget::mebibytes(16));
    let registry = registry(&pool, &store);
    let [b, a] = closure(&registry).await;
    assert_eq!(
        store.lookups.load(Ordering::Relaxed),
        0,
        "admission looks nothing up"
    );
    let axioms = read(&registry, &a).await;
    let typed: Vec<_> = axioms
        .iter()
        .filter(|axiom| matches!(axiom, Axiom::SubClassOf { .. }))
        .collect();
    assert_eq!(
        typed.len(),
        1,
        "only the class the import declares: {typed:?}"
    );
    assert_eq!(
        store.lookups.load(Ordering::Relaxed),
        2,
        "one lookup per used IRI in the one graph of the scope"
    );
    assert_eq!(
        pool.residency(&b),
        Residency::Evicted,
        "the import was never decoded"
    );
    assert_eq!(registry.loader().opens.load(Ordering::Relaxed), 1);
}

#[tokio::test]
async fn a_body_keeps_the_order_of_its_source() {
    let store = store();
    let pool = pool(MemoryBudget::mebibytes(16));
    let registry = registry(&pool, &store);
    let [b, _] = closure(&registry).await;
    for _ in 0..2 {
        let body = drain_items(registry.items(&b).await.expect("readable")).await;
        assert!(body[0].as_axiom().is_some(), "an axiom first");
        assert!(
            body[1].as_ontology_annotation().is_some(),
            "then the annotation"
        );
        assert_eq!(body.len(), 41);
    }
}

#[tokio::test]
async fn a_budget_for_one_graph_evicts_to_stubs_and_reloads() {
    let store = store();
    let budget = one_graph_budget(&store).await;
    let pool = pool(budget);
    let registry = registry(&pool, &store);
    let [b, a] = closure(&registry).await;
    read(&registry, &b).await;
    assert_eq!(pool.residency(&b), Residency::Resident);
    read(&registry, &a).await;
    assert_eq!(pool.residency(&b), Residency::Evicted, "the stub remains");
    assert_eq!(
        read(&registry, &b).await.len(),
        40,
        "reloaded from the store"
    );
    let stats: PoolStats = pool.stats();
    assert_eq!((stats.loads(), stats.reloads()), (2, 1), "{stats}");
    assert!(stats.evictions() >= 2, "{stats}");
    assert!(stats.peak() <= budget.limit(), "{stats}");
}

#[tokio::test]
async fn a_pin_keeps_a_graph_resident_past_the_budget() {
    let store = store();
    let pool = pool(one_graph_budget(&store).await);
    let registry = registry(&pool, &store);
    let [b, a] = closure(&registry).await;
    let pin = pool.pin(&b);
    read(&registry, &b).await;
    read(&registry, &a).await;
    assert_eq!(pool.residency(&b), Residency::Resident, "pinned");
    pin.release().await.expect("infallible");
    read(&registry, &a).await;
    assert_eq!(pool.stats().dropped_pins(), 0);
}

#[tokio::test]
async fn a_graph_at_another_commit_is_refused_before_decoding() {
    let store = store();
    let pool = pool(one_graph_budget(&store).await);
    let registry = registry(&pool, &store);
    let [b, a] = closure(&registry).await;
    read(&registry, &b).await;
    read(&registry, &a).await;
    store.commit("b");
    let opens = registry.loader().opens.load(Ordering::Relaxed);
    let Err(RegistryError::ContentChanged {
        expected, found, ..
    }) = registry.items(&b).await
    else {
        panic!("a reload at another commit must be refused");
    };
    assert_eq!((expected.commit, found.commit), ([1; 36], [2; 36]));
    assert_eq!(expected.graph, found.graph);
    assert_eq!(
        registry.loader().opens.load(Ordering::Relaxed),
        opens,
        "nothing decoded"
    );
    let stats = pool.stats();
    assert_eq!(
        (stats.loads(), stats.reloads(), stats.refused_loads()),
        (2, 0, 1),
        "a refused read is not a load: {stats}"
    );
}

#[tokio::test]
async fn a_first_read_refused_for_changed_content_counts_no_load() {
    let store = store();
    let pool = pool(MemoryBudget::mebibytes(16));
    let registry = registry(&pool, &store);
    let [b, _] = closure(&registry).await;
    store.commit("b");
    let refused = registry.items(&b).await;
    assert!(
        matches!(refused, Err(RegistryError::ContentChanged { .. })),
        "{refused:?}"
    );
    let stats = pool.stats();
    assert_eq!(
        (stats.loads(), stats.reloads(), stats.refused_loads()),
        (0, 0, 1),
        "{stats}"
    );
    let report = &pool.contents()[0];
    assert_eq!((report.loads(), report.reloads()), (0, 0));
}

#[tokio::test]
async fn a_read_dropped_part_way_is_abandoned_and_the_next_complete_one_is_the_load() {
    let store = store();
    let pool = pool(MemoryBudget::mebibytes(16));
    let registry = registry(&pool, &store);
    let [b, _] = closure(&registry).await;
    let mut partial = registry.items(&b).await.expect("readable");
    assert!(partial.next().await.is_some());
    drop(partial);
    let stats = pool.stats();
    assert_eq!(
        (stats.loads(), stats.abandoned_loads()),
        (0, 1),
        "nothing completed yet: {stats}"
    );
    assert_eq!(read(&registry, &b).await.len(), 40);
    let stats = pool.stats();
    assert_eq!(
        (stats.loads(), stats.reloads(), stats.abandoned_loads()),
        (1, 0, 1),
        "{stats}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_first_readers_share_one_load() {
    let store = store();
    let pool = pool(MemoryBudget::mebibytes(16));
    let registry = registry(&pool, &store);
    let [b, _] = closure(&registry).await;
    let mut streams = Vec::new();
    for _ in 0..8 {
        streams.push(registry.items(&b).await.expect("readable"));
    }
    let lengths = join_all(
        streams
            .into_iter()
            .map(|stream| async { drain(stream).await.len() }),
    )
    .await;
    assert_eq!(lengths, vec![40; 8]);
    assert_eq!(registry.loader().opens.load(Ordering::Relaxed), 1);
    let stats = pool.stats();
    assert_eq!((stats.loads(), stats.reloads()), (1, 0), "{stats}");
}

#[tokio::test]
async fn a_scope_with_a_graph_the_pool_never_admitted_is_refused() {
    let store = store();
    let admitted = pool(MemoryBudget::mebibytes(16));
    let [b, _] = closure(&registry(&admitted, &store)).await;
    let other = pool(MemoryBudget::mebibytes(16));
    let loader = GraphLoader::new(&store);
    let failure = other
        .declarations(&loader, std::slice::from_ref(&b))
        .await
        .expect_err("another pool's handle");
    assert!(
        matches!(failure, RegistryError::NotAdmitted { .. }),
        "{failure:?}"
    );
}

type Thrashed = Option<RegistryError<stored_graphs::MissingGraph, GraphAtCommit>>;

async fn alternate_until_refused(
    budget: MemoryBudget,
    response: FaultResponse,
) -> Result<Thrashed, tokio::task::JoinError> {
    let store = store();
    let pool = GraphPool::from_config(&PoolSettings::new(budget).with_fault_response(response));
    let registry = Arc::new(registry(&pool, &store));
    let handles = closure(&registry).await;
    tokio::spawn(async move {
        for round in 0..1_000_000_usize {
            match registry.items(&handles[round % 2]).await {
                Ok(stream) => drop(drain(stream).await),
                Err(error) => return Some(error),
            }
        }
        None
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn alternating_reloads_thrash_and_the_error_names_the_budget() {
    let budget = MemoryBudget::bytes(1);
    let run = alternate_until_refused(budget, FaultResponse::Report).await;
    let Some(RegistryError::Thrashing { report, .. }) = run.expect("no panic") else {
        panic!("expected thrashing");
    };
    assert_eq!(report.budget(), budget);
    assert_eq!(report.cause(), ThrashCause::OntologyExceedsBudget);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pool_built_to_panic_panics_on_thrash() {
    let run = alternate_until_refused(MemoryBudget::bytes(1), FaultResponse::Panic).await;
    let panic = run.expect_err("built to panic").into_panic();
    let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
    for part in [
        "thrashing on http://example.org/",
        "reloads in",
        "budget 0.0 MiB",
        "larger than the budget",
    ] {
        assert!(message.contains(part), "{part:?} missing in {message}");
    }
}
