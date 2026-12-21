//! The pool value shared by every registry of a process.

use std::{
    fmt,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use owl_structural_model::{DeclarationFacts, MemoryBudget};

use super::{ContentKey, ContentReport, PoolStats, state::PoolState};
use crate::DocumentDigest;

/// An [`OntologyPool`](owl_structural_model::OntologyPool) that holds
/// ontology annotations and axioms in this process, once per content
/// identity `C`, within a [`MemoryBudget`].
///
/// `C` is any [`ContentKey`]; `D` is what a stub keeps of one document's
/// declarations, any
/// [`DeclarationContext`](owl_structural_model::DeclarationContext). The
/// pool works with every loader whose fingerprint converts to `C`
/// ([`FromFingerprint`](owl_structural_model::FromFingerprint)) and whose
/// declarations convert to `D`. [`InProcessPool`] is the instantiation for
/// documents identified by a digest of their bytes.
///
/// Cloning is cheap and yields the same pool: pass a clone to every registry
/// that should share memory. There is no global pool.
///
/// Eviction runs inside pool operations (admission, reload, release), never
/// in `Drop`. Unpinned ontologies that no stream is reading are evicted to
/// stubs, least recently used first; the next read reloads them through the
/// caller's loader and verifies the content identity.
pub struct ContentPool<C, D> {
    shared: Arc<Shared<C, D>>,
}

/// The reference pool for byte documents: a [`ContentPool`] keyed by
/// [`DocumentDigest`], whose stubs keep each document's declarations in
/// memory as [`DeclarationFacts`].
pub type InProcessPool = ContentPool<DocumentDigest, DeclarationFacts>;

/// State shared by the pool, its pins and its streams.
pub(super) struct Shared<C, D> {
    state: Mutex<PoolState<C, D>>,
    budget: MemoryBudget,
    released_pins: AtomicU64,
    dropped_pins: AtomicU64,
}

impl<C, D> Clone for ContentPool<C, D> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<C: ContentKey, D> ContentPool<C, D> {
    /// An empty pool that aims to keep at most `budget` of ontology
    /// annotations and axioms resident.
    #[must_use]
    pub fn new(budget: MemoryBudget) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(PoolState::new()),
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
    pub fn contents(&self) -> Vec<ContentReport<C>> {
        self.shared.lock().contents()
    }

    pub(super) fn shared(&self) -> &Arc<Shared<C, D>> {
        &self.shared
    }
}

impl<C: ContentKey, D> fmt::Debug for ContentPool<C, D> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ContentPool")
            .field("stats", &self.stats())
            .finish()
    }
}

impl<C, D> fmt::Debug for Shared<C, D> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Shared")
            .field("budget", &self.budget)
            .finish_non_exhaustive()
    }
}

impl<C, D> Shared<C, D> {
    /// The bookkeeping. The lock is never held across an await.
    pub(super) fn lock(&self) -> MutexGuard<'_, PoolState<C, D>> {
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
