//! Pin release accounting and thrash detection.

mod common;

use std::{panic::AssertUnwindSafe, sync::Arc};

use common::{Fixture, drain, import, tiny_budget};
use owl_ontology_pool::{InProcessPool, TEST_ASSERTIONS};
use owl_structural_model::{OntologyLoader, OntologyPin, OntologyPool, RegistryError, Residency};

#[tokio::test]
async fn release_and_drop_are_counted_apart() {
    let fixture = Fixture::new();
    fixture.functional("a.ofn", "a", None, &[], &["A"]);
    fixture.functional("b.ofn", "b", None, &[], &["B"]);
    let loader = fixture.loader();
    let pool = InProcessPool::new(tiny_budget());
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
    let context = pool.declarations([]);
    drop(drain(pool.axioms(&loader, &handle_a, context).await.unwrap()).await);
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
    // The Drop only unpinned; the next pool operation evicts.
    let extra = pool.pin(&handle_a);
    extra.release().await.unwrap();
    assert_eq!(pool.residency(&handle_a), Residency::Evicted);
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
            match pool.axioms(&*loader, handle, pool.declarations([])).await {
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
    } else {
        let error = run.expect("no panic in production builds");
        assert!(
            matches!(error, Some(RegistryError::Thrashing { reloads, .. }) if reloads >= 4),
            "{error:?}"
        );
    }
}
