//! Pins: keep an ontology resident until released.

use std::{
    convert::Infallible,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use owl_structural_model::{OntologyHandle, OntologyPin, RegistryResult};

use super::{ApproxBytes, in_process::Shared};
use crate::DocumentDigest;

/// A pin on one ontology of an [`InProcessPool`](crate::InProcessPool): while
/// it is held the pool does not evict the ontology.
///
/// Release it with [`OntologyPin::release`] (or [`PoolPin::unpin`]), which
/// also lets the pool evict down to its budget. Dropping it instead only
/// decrements the pin count and counts a dropped pin; in test builds it also
/// fails an assertion, because a forgotten pin is a bug.
#[derive(Debug)]
pub struct PoolPin {
    handle: OntologyHandle<DocumentDigest>,
    count: Arc<AtomicUsize>,
    shared: Arc<Shared>,
    armed: bool,
}

impl PoolPin {
    /// Pin; the caller holds the pool lock, so eviction cannot interleave.
    pub(super) fn new(
        handle: OntologyHandle<DocumentDigest>,
        count: &Arc<AtomicUsize>,
        shared: &Arc<Shared>,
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

impl OntologyPin<DocumentDigest> for PoolPin {
    type Error = Infallible;

    fn handle(&self) -> &OntologyHandle<DocumentDigest> {
        &self.handle
    }

    async fn release(self) -> RegistryResult<(), Self::Error, DocumentDigest> {
        self.unpin().await;
        Ok(())
    }
}

impl Drop for PoolPin {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        self.count.fetch_sub(1, Ordering::AcqRel);
        self.shared.count_drop();
        if crate::TEST_ASSERTIONS && !std::thread::panicking() {
            panic!(
                "pin on {:?} ({}) released by Drop; call release()",
                self.handle.id(),
                self.handle.content()
            );
        }
    }
}
