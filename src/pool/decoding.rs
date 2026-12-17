//! One decoded copy of a document, and its accounting.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use owl_structural_model::Axiom;

use super::{ApproxBytes, flight::Flight, thrash::ThrashMonitor};

/// The axioms of one (content, context) while resident, and the counters
/// that outlive eviction.
#[derive(Debug, Default)]
pub(super) struct Decoding {
    axioms: Option<Arc<Vec<Axiom>>>,
    size: ApproxBytes,
    oversized: bool,
    flight: Option<Arc<Flight>>,
    streams: Arc<AtomicUsize>,
    last_used: u64,
    loads: u32,
    reloads: u32,
    monitor: ThrashMonitor,
}

impl Decoding {
    pub(super) fn axioms(&self) -> Option<&Arc<Vec<Axiom>>> {
        self.axioms.as_ref()
    }

    pub(super) fn size(&self) -> ApproxBytes {
        self.size
    }

    /// The load in flight, which concurrent readers share.
    pub(super) fn flight(&self) -> Option<&Arc<Flight>> {
        self.flight.as_ref()
    }

    pub(super) fn set_flight(&mut self, flight: Option<Arc<Flight>>) {
        self.flight = flight;
    }

    /// Larger than the budget: never resident, always streamed through.
    pub(super) fn is_oversized(&self) -> bool {
        self.oversized
    }

    pub(super) fn last_used(&self) -> u64 {
        self.last_used
    }

    pub(super) fn loads(&self) -> u32 {
        self.loads
    }

    pub(super) fn reloads(&self) -> u32 {
        self.reloads
    }

    pub(super) fn streams(&self) -> &Arc<AtomicUsize> {
        &self.streams
    }

    pub(super) fn monitor_mut(&mut self) -> &mut ThrashMonitor {
        &mut self.monitor
    }

    pub(super) fn touch(&mut self, tick: u64) {
        self.last_used = tick;
    }

    pub(super) fn count_load(&mut self) {
        self.loads = self.loads.saturating_add(1);
    }

    pub(super) fn count_reload(&mut self) {
        self.reloads = self.reloads.saturating_add(1);
    }

    /// Resident, not being read, and its content unpinned.
    pub(super) fn is_evictable(&self, pinned: bool) -> bool {
        self.axioms.is_some() && !pinned && self.streams.load(Ordering::Acquire) == 0
    }

    /// Record that a full read measured `size` bytes, over the budget.
    pub(super) fn mark_oversized(&mut self, size: ApproxBytes) {
        self.oversized = true;
        self.size = size;
    }

    /// Hold `axioms` in memory, replacing any resident copy. Returns the
    /// bytes of the replaced copy.
    pub(super) fn install(&mut self, axioms: Arc<Vec<Axiom>>, size: ApproxBytes) -> ApproxBytes {
        let freed = self.evict();
        self.axioms = Some(axioms);
        self.size = size;
        freed
    }

    /// Drop the axioms, keeping the counters. Returns the bytes freed.
    pub(super) fn evict(&mut self) -> ApproxBytes {
        match self.axioms.take() {
            Some(_) => self.size,
            None => ApproxBytes::ZERO,
        }
    }
}
