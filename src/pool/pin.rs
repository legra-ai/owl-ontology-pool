//! Pins: keep an ontology resident until released.

use std::{
    convert::Infallible,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use owl_structural_model::{ApproxBytes, OntologyHandle, OntologyPin};

use super::{ContentKey, content_pool::Shared};

/// A pin on one ontology of a [`ContentPool`](crate::ContentPool): while
/// it is held the pool does not evict the ontology.
///
/// Release it with [`OntologyPin::release`] (or [`PoolPin::unpin`]), which
/// also lets the pool evict down to its budget. Dropping it instead only
/// decrements the pin count and counts a dropped pin; a pool built with
/// [`FaultResponse::Panic`](super::FaultResponse::Panic) also panics there,
/// because a forgotten pin is a bug a test should not pass with.
pub struct PoolPin<C, D> {
    handle: OntologyHandle<C>,
    count: Arc<AtomicUsize>,
    shared: Arc<Shared<C, D>>,
    armed: bool,
}

impl<C: ContentKey, D> PoolPin<C, D> {
    /// Pin; the caller holds the pool lock, so eviction cannot interleave.
    pub(super) fn new(
        handle: OntologyHandle<C>,
        count: &Arc<AtomicUsize>,
        shared: &Arc<Shared<C, D>>,
    ) -> Self {
        count.fetch_add(1, Ordering::AcqRel);
        Self {
            handle,
            count: Arc::clone(count),
            shared: Arc::clone(shared),
            armed: true,
        }
    }

    /// Unpin, then evict down to the budget. Never fails.
    pub async fn unpin(mut self) {
        self.armed = false;
        self.count.fetch_sub(1, Ordering::AcqRel);
        self.shared.count_release();
        let budget = self.shared.budget();
        self.shared.lock().enforce(budget, ApproxBytes::ZERO);
    }
}

impl<C: ContentKey, D: Send + Sync> OntologyPin<C> for PoolPin<C, D> {
    type Error = Infallible;

    fn handle(&self) -> &OntologyHandle<C> {
        &self.handle
    }

    async fn release(self) -> Result<(), Self::Error> {
        self.unpin().await;
        Ok(())
    }
}

impl<C: std::fmt::Debug, D> std::fmt::Debug for PoolPin<C, D> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PoolPin")
            .field("handle", &self.handle)
            .field("armed", &self.armed)
            .finish_non_exhaustive()
    }
}

impl<C, D> Drop for PoolPin<C, D> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        self.count.fetch_sub(1, Ordering::AcqRel);
        self.shared.count_drop();
        if self.shared.fault_response().panics() && !std::thread::panicking() {
            panic!(
                "pin on {} released by Drop; call release()",
                self.handle.id()
            );
        }
    }
}
