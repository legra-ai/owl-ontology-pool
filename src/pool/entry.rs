//! One content's stub, and its axioms while resident.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use owl_structural_model::{Axiom, DeclarationFacts, OntologyHeader, OntologyId};

use super::{ApproxBytes, declarations::ScopeSignature, thrash::ThrashMonitor};

/// The pool's record of one content. The stub (identity, header, summary
/// facts, size, counters) outlives eviction; only `axioms` is dropped.
#[derive(Debug)]
pub(super) struct Entry {
    id: OntologyId,
    header: Option<OntologyHeader>,
    facts: Arc<DeclarationFacts>,
    axioms: Option<Arc<[Axiom]>>,
    scope: Option<ScopeSignature>,
    size: ApproxBytes,
    pins: Arc<AtomicUsize>,
    streams: Arc<AtomicUsize>,
    last_used: u64,
    loads: u32,
    reloads: u32,
    gate: Arc<tokio::sync::Mutex<()>>,
    monitor: ThrashMonitor,
}

impl Entry {
    /// A stub with nothing resident.
    pub(super) fn stub(id: OntologyId) -> Self {
        Self {
            id,
            header: None,
            facts: Arc::default(),
            axioms: None,
            scope: None,
            size: ApproxBytes::ZERO,
            pins: Arc::default(),
            streams: Arc::default(),
            last_used: 0,
            loads: 0,
            reloads: 0,
            gate: Arc::default(),
            monitor: ThrashMonitor::default(),
        }
    }

    pub(super) fn id(&self) -> &OntologyId {
        &self.id
    }

    pub(super) fn axioms(&self) -> Option<&Arc<[Axiom]>> {
        self.axioms.as_ref()
    }

    /// The axioms, if they are resident and were decoded under `scope`.
    pub(super) fn axioms_under(&self, scope: ScopeSignature) -> Option<&Arc<[Axiom]>> {
        self.axioms.as_ref().filter(|_| self.scope == Some(scope))
    }

    /// The header recorded at admission, once summarized.
    pub(super) fn header(&self) -> Option<&OntologyHeader> {
        self.header.as_ref()
    }

    pub(super) fn facts(&self) -> &Arc<DeclarationFacts> {
        &self.facts
    }

    /// Record what the loader's summary read.
    pub(super) fn summarize(&mut self, header: OntologyHeader, facts: DeclarationFacts) {
        self.header = Some(header);
        self.facts = Arc::new(facts);
    }

    pub(super) fn size(&self) -> ApproxBytes {
        self.size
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

    pub(super) fn pins(&self) -> &Arc<AtomicUsize> {
        &self.pins
    }

    pub(super) fn streams(&self) -> &Arc<AtomicUsize> {
        &self.streams
    }

    pub(super) fn gate(&self) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(&self.gate)
    }

    pub(super) fn monitor_mut(&mut self) -> &mut ThrashMonitor {
        &mut self.monitor
    }

    pub(super) fn touch(&mut self, tick: u64) {
        self.last_used = tick;
    }

    /// Resident, unpinned and not being read: the pool may evict it.
    pub(super) fn is_evictable(&self) -> bool {
        self.axioms.is_some()
            && self.pins.load(Ordering::Acquire) == 0
            && self.streams.load(Ordering::Acquire) == 0
    }

    /// Hold `axioms`, decoded under `scope`, in memory. Returns the bytes
    /// newly resident.
    pub(super) fn install(
        &mut self,
        axioms: Arc<[Axiom]>,
        size: ApproxBytes,
        scope: ScopeSignature,
    ) -> ApproxBytes {
        let added = if self.axioms.is_some() {
            size - self.size
        } else {
            size
        };
        self.axioms = Some(axioms);
        self.scope = Some(scope);
        self.size = size;
        added
    }

    pub(super) fn count_load(&mut self) {
        self.loads = self.loads.saturating_add(1);
    }

    pub(super) fn count_reload(&mut self) {
        self.reloads = self.reloads.saturating_add(1);
    }

    /// Drop the axioms, keeping the stub. Returns the bytes freed.
    pub(super) fn evict(&mut self) -> ApproxBytes {
        match self.axioms.take() {
            Some(_) => self.size,
            None => ApproxBytes::ZERO,
        }
    }
}
