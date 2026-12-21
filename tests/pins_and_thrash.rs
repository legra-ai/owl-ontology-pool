//! Pin release accounting and thrash detection.

mod common;

use std::{panic::AssertUnwindSafe, sync::Arc};

use common::{Fixture, drain, import, tiny_budget};
use owl_ontology_pool::{InProcessPool, MemoryBudget, TEST_ASSERTIONS};
use owl_structural_model::{
    OntologyLoader, OntologyPin, OntologyPool, RegistryError, Residency, ThrashCause,
};

#[tokio::test]
async fn release_and_drop_are_counted_apart() {
    let fixture = Fixture::new();
    fixture.functional("a.ofn", "a", None, &[], &["A"]);
    fixture.functional("b.ofn", "b", None, &[], &["B"]);
    let loader = fixture.loader();
    let pool = InProcessPool::new(MemoryBudget::mebibytes(1));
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
        TEST_ASSERTIONS,
        "test builds assert on Drop"
    );

    let stats = pool.stats();
    assert_eq!((stats.released_pins(), stats.dropped_pins()), (1, 1));
    let extra = pool.pin(&handle_a);
    extra.release().await.unwrap();
    assert_eq!(pool.stats().released_pins(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn alternating_reloads_under_a_tiny_budget_thrash() {
    let fixture = Fixture::new();
    for name in ["a", "b"] {
        fixture.functional(&format!("{name}.ofn"), name, None, &[], &["X", "Y", "Z"]);
    }
    let loader = Arc::new(fixture.loader());
    let pool = InProcessPool::new(tiny_budget());
    let mut handles = Vec::new();
    for name in ["a", "b"] {
        let source = loader.locate(&import(name)).await.unwrap().unwrap();
        let (pin, _) = pool.admit(&*loader, source).await.unwrap().into_parts();
        handles.push(pin.handle().clone());
        pin.release().await.unwrap();
    }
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
    if TEST_ASSERTIONS {
        let panic = run.expect_err("test builds panic on thrash").into_panic();
        let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(message.contains("thrashing on"), "{message}");
        assert!(message.contains("reloads in"), "{message}");
        assert!(message.contains("budget 0.0 MiB"), "{message}");
        assert!(
            message.contains("is larger than the budget"),
            "the message says which of budget and visiting order is wrong: {message}"
        );
    } else {
        let error = run.expect("no panic in production builds");
        let Some(RegistryError::Thrashing { report, .. }) = error else {
            panic!("expected thrashing, got {error:?}");
        };
        assert!(report.reloads() >= 4, "{report}");
        assert_eq!(report.budget(), tiny_budget());
        assert_eq!(report.cause(), ThrashCause::OntologyExceedsBudget);
    }
}
