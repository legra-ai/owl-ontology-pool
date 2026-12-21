//! Pin release accounting and thrash detection.

#![cfg(feature = "owl-functional")]

mod common;

use std::{panic::AssertUnwindSafe, sync::Arc};

use common::{Fixture, drain, import, tiny_budget};
use owl_ontology_pool::{FaultResponse, InProcessPool, MemoryBudget, PoolSettings};
use owl_structural_model::{
    OntologyLoader, OntologyPin, OntologyPool, RegistryError, Residency, ThrashCause,
};

/// A pool that responds to faults with `response`.
fn pool(budget: MemoryBudget, response: FaultResponse) -> InProcessPool {
    InProcessPool::from_config(&PoolSettings::new(budget).with_fault_response(response))
}

#[tokio::test]
async fn release_and_drop_are_counted_apart() {
    for response in [FaultResponse::Report, FaultResponse::Panic] {
        release_and_drop(response).await;
    }
}

#[test]
fn a_pool_reports_faults_unless_it_is_built_to_panic() {
    let budget = MemoryBudget::mebibytes(1);
    assert_eq!(
        InProcessPool::new(budget).fault_response(),
        FaultResponse::Report
    );
    assert_eq!(
        common::pool(budget).fault_response(),
        FaultResponse::Panic,
        "the pool of this crate's tests"
    );
}

async fn release_and_drop(response: FaultResponse) {
    let fixture = Fixture::new();
    fixture.functional("a.ofn", "a", None, &[], &["A"]);
    fixture.functional("b.ofn", "b", None, &[], &["B"]);
    let loader = fixture.loader();
    let pool = pool(MemoryBudget::mebibytes(1), response);
    let source = |name| {
        let loader = &loader;
        async move { loader.locate(&import(name)).await.unwrap().unwrap() }
    };
    let (pin_a, _) = pool
        .admit(&loader, source("a").await)
        .await
        .unwrap()
        .into_parts();
    let handle_a = pin_a.handle().clone();
    let (pin_b, _) = pool
        .admit(&loader, source("b").await)
        .await
        .unwrap()
        .into_parts();
    assert_eq!(
        pool.residency(&handle_a),
        Residency::Evicted,
        "admission records the stub only"
    );
    let context = pool.declarations(&loader, &[]).await.unwrap();
    drop(drain(pool.items(&loader, &handle_a, context).await.unwrap()).await);
    assert_eq!(pool.residency(&handle_a), Residency::Resident, "pinned");

    pin_b.release().await.unwrap();
    let dropped = std::panic::catch_unwind(AssertUnwindSafe(|| drop(pin_a)));
    assert_eq!(
        dropped.is_err(),
        response.panics(),
        "only a pool built to panic panics on Drop"
    );

    let stats = pool.stats();
    assert_eq!((stats.released_pins(), stats.dropped_pins()), (1, 1));
    let extra = pool.pin(&handle_a);
    extra.release().await.unwrap();
    assert_eq!(pool.stats().released_pins(), 2);
}

type Thrashed =
    Option<RegistryError<owl_ontology_pool::LoaderError, owl_ontology_pool::DocumentDigest>>;

/// Read two ontologies in turn under a budget that holds neither, until
/// the pool refuses.
async fn alternate_until_refused(
    response: FaultResponse,
) -> Result<Thrashed, tokio::task::JoinError> {
    let fixture = Fixture::new();
    for name in ["a", "b"] {
        fixture.functional(&format!("{name}.ofn"), name, None, &[], &["X", "Y", "Z"]);
    }
    let loader = Arc::new(fixture.loader());
    let pool = pool(tiny_budget(), response);
    let mut handles = Vec::new();
    for name in ["a", "b"] {
        let source = loader.locate(&import(name)).await.unwrap().unwrap();
        let (pin, _) = pool.admit(&*loader, source).await.unwrap().into_parts();
        handles.push(pin.handle().clone());
        pin.release().await.unwrap();
    }
    let stats_pool = pool.clone();
    let run = tokio::spawn(async move {
        for round in 0..1_000_000_u32 {
            let handle = &handles[(round % 2) as usize];
            let context = pool.declarations(&*loader, &[]).await.unwrap();
            match pool.items(&*loader, handle, context).await {
                Ok(stream) => drop(drain(stream).await),
                Err(error) => return Some(error),
            }
        }
        None
    })
    .await;
    let stats = stats_pool.stats();
    assert_eq!(stats.refused_loads(), 1, "the thrashing read: {stats}");
    assert_eq!(stats.loads(), 2, "{stats}");
    assert!(stats.reloads() >= 3, "{stats}");
    run
}

#[tokio::test(flavor = "multi_thread")]
async fn thrashing_is_a_typed_fatal_error() {
    let error = alternate_until_refused(FaultResponse::Report)
        .await
        .expect("a reporting pool does not panic");
    let Some(RegistryError::Thrashing { report, .. }) = error else {
        panic!("expected thrashing, got {error:?}");
    };
    assert!(report.reloads() >= 4, "{report}");
    assert_eq!(report.budget(), tiny_budget());
    assert_eq!(report.cause(), ThrashCause::OntologyExceedsBudget);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pool_built_to_panic_fails_the_test_that_thrashes() {
    let panic = alternate_until_refused(FaultResponse::Panic)
        .await
        .expect_err("a pool built to panic panics on thrash")
        .into_panic();
    let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(message.contains("thrashing on"), "{message}");
    assert!(message.contains("reloads in"), "{message}");
    assert!(message.contains("budget 0.0 MiB"), "{message}");
    assert!(
        message.contains("is larger than the budget"),
        "the message says which of budget and visiting order is wrong: {message}"
    );
}
