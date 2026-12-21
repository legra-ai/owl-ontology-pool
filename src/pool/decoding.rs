//! One decoded copy of a document, and its accounting.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use owl_structural_model::{ApproxBytes, DocumentItem};

use super::{flight::Flight, state::LoadKind, thrash::ThrashMonitor};

/// The body (ontology annotations and axioms) of one (content, context)
/// while resident, and the counters
/// that outlive eviction.
#[derive(Debug, Default)]
pub(super) struct Decoding {
    items: Option<Arc<Vec<DocumentItem>>>,
    size: ApproxBytes,
    measured: bool,
    oversized: bool,
    flight: Option<Arc<Flight>>,
    streams: Arc<AtomicUsize>,
    last_used: u64,
    /// Decodings that reached the end of their source: the first, and
    /// every later one.
    loads: u32,
    reloads: u32,
    /// Decodings from the source under way now.
    under_way: u32,
    monitor: ThrashMonitor,
}

impl Decoding {
    pub(super) fn items(&self) -> Option<&Arc<Vec<DocumentItem>>> {
        self.items.as_ref()
    }

    pub(super) fn size(&self) -> ApproxBytes {
        self.size
    }

    /// The size of the body, once a read of it has reached its end.
    pub(super) fn measured_size(&self) -> Option<ApproxBytes> {
        self.measured.then_some(self.size)
    }

    /// Record the size a complete read measured, whether or not the copy
    /// was kept.
    pub(super) fn measure(&mut self, size: ApproxBytes) {
        self.measured = true;
        if self.items.is_none() {
            self.size = size;
        }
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

    /// What a decoding that starts now is: the first load, or a reload.
    pub(super) fn next_kind(&self) -> LoadKind {
        if self.loads == 0 && self.reloads == 0 && self.under_way == 0 {
            LoadKind::Load
        } else {
            LoadKind::Reload
        }
    }

    /// A decoding from the source starts.
    pub(super) fn begin(&mut self) {
        self.under_way = self.under_way.saturating_add(1);
    }

    /// A decoding from the source ends without reaching the end.
    pub(super) fn end(&mut self) {
        self.under_way = self.under_way.saturating_sub(1);
    }

    /// A decoding from the source reached the end.
    pub(super) fn complete(&mut self, kind: LoadKind) {
        self.end();
        match kind {
            LoadKind::Load => self.loads = self.loads.saturating_add(1),
            LoadKind::Reload => self.reloads = self.reloads.saturating_add(1),
        }
    }

    /// Resident, not being read, and its content unpinned.
    pub(super) fn is_evictable(&self, pinned: bool) -> bool {
        self.items.is_some() && !pinned && self.streams.load(Ordering::Acquire) == 0
    }

    /// Record that a full read measured `size` bytes, over the budget.
    pub(super) fn mark_oversized(&mut self, size: ApproxBytes) {
        self.oversized = true;
        self.measured = true;
        self.size = size;
    }

    /// Hold `items` in memory, replacing any resident copy. Returns the
    /// bytes of the replaced copy.
    pub(super) fn install(
        &mut self,
        items: Arc<Vec<DocumentItem>>,
        size: ApproxBytes,
    ) -> ApproxBytes {
        let freed = self.evict();
        self.items = Some(items);
        self.measured = true;
        self.size = size;
        freed
    }

    /// Drop the body, keeping the counters. Returns the bytes freed.
    pub(super) fn evict(&mut self) -> ApproxBytes {
        match self.items.take() {
            Some(_) => self.size,
            None => ApproxBytes::ZERO,
        }
    }
}
