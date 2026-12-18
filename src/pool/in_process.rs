//! The pool value shared by every registry of a process.

use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicU64, Ordering},
};

use super::{ContentReport, MemoryBudget, PoolStats, state::PoolState};

/// The reference [`OntologyPool`](owl_structural_model::OntologyPool):
/// ontology annotations and axioms held in this process, once per [`DocumentDigest`](crate::DocumentDigest),
/// within a [`MemoryBudget`].
///
/// Cloning is cheap and yields the same pool: pass a clone to every registry
/// that should share memory. There is no global pool.
///
/// Eviction runs inside pool operations (admission, reload, release), never
/// in `Drop`. Unpinned ontologies that no stream is reading are evicted to
/// stubs, least recently used first; the next read reloads them through the
/// caller's loader and verifies the digest.
#[derive(Debug, Clone)]
pub struct InProcessPool {
    shared: Arc<Shared>,
}

/// State shared by the pool, its pins and its streams.
#[derive(Debug)]
pub(super) struct Shared {
    state: Mutex<PoolState>,
    budget: MemoryBudget,
    released_pins: AtomicU64,
    dropped_pins: AtomicU64,
}

impl InProcessPool {
    /// An empty pool that aims to keep at most `budget` of ontology
    /// annotations and axioms resident.
    #[must_use]
    pub fn new(budget: MemoryBudget) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::default(),
                budget,
                released_pins: AtomicU64::new(0),
                dropped_pins: AtomicU64::new(0),
            }),
        }
    }

    /// The budget given at construction.
    #[must_use]
    pub fn budget(&self) -> MemoryBudget {
        self.shared.budget
    }

    /// Counters and memory now.
    #[must_use]
    pub fn stats(&self) -> PoolStats {
        let stats = self.shared.lock().stats(self.shared.budget);
        stats.with_pin_releases(
            self.shared.released_pins.load(Ordering::Acquire),
            self.shared.dropped_pins.load(Ordering::Acquire),
        )
    }

    /// One report per content the pool has seen, in content order.
    #[must_use]
    pub fn contents(&self) -> Vec<ContentReport> {
        self.shared.lock().contents()
    }

    pub(super) fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }
}

impl Shared {
    /// The bookkeeping. The lock is never held across an await.
    pub(super) fn lock(&self) -> MutexGuard<'_, PoolState> {
        // A panic while holding the lock (a test-build thrash assertion)
        // leaves the bookkeeping consistent: every mutation completes
        // before any assertion.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn budget(&self) -> MemoryBudget {
        self.budget
    }

    pub(super) fn count_release(&self) {
        self.released_pins.fetch_add(1, Ordering::AcqRel);
    }

    pub(super) fn count_drop(&self) {
        self.dropped_pins.fetch_add(1, Ordering::AcqRel);
    }
}
