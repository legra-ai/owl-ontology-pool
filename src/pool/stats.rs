//! Snapshots of what a pool has done.

use std::fmt;

use owl_structural_model::OntologyId;

use super::{ApproxBytes, MemoryBudget};
use crate::DocumentDigest;

/// Counters and memory of one pool at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolStats {
    budget: MemoryBudget,
    resident: ApproxBytes,
    peak: ApproxBytes,
    loads: u64,
    reloads: u64,
    deduplicated: u64,
    evictions: u64,
    released_pins: u64,
    dropped_pins: u64,
}

impl PoolStats {
    pub(super) fn new(
        budget: MemoryBudget,
        resident: ApproxBytes,
        peak: ApproxBytes,
        [loads, reloads, deduplicated, evictions]: [u64; 4],
    ) -> Self {
        Self {
            budget,
            resident,
            peak,
            loads,
            reloads,
            deduplicated,
            evictions,
            released_pins: 0,
            dropped_pins: 0,
        }
    }

    pub(super) fn with_pin_releases(mut self, released: u64, dropped: u64) -> Self {
        self.released_pins = released;
        self.dropped_pins = dropped;
        self
    }

    /// The budget given at construction.
    #[must_use]
    pub fn budget(&self) -> MemoryBudget {
        self.budget
    }

    /// Memory of ontology annotations and axioms resident now.
    #[must_use]
    pub fn resident(&self) -> ApproxBytes {
        self.resident
    }

    /// The most such memory ever resident at once.
    #[must_use]
    pub fn peak(&self) -> ApproxBytes {
        self.peak
    }

    /// Contents stored for the first time, or again after an admission
    /// found them evicted.
    #[must_use]
    pub fn loads(&self) -> u64 {
        self.loads
    }

    /// Reads that found their content evicted and reloaded it.
    #[must_use]
    pub fn reloads(&self) -> u64 {
        self.reloads
    }

    /// Admissions whose content was already resident and stored nothing.
    #[must_use]
    pub fn deduplicated(&self) -> u64 {
        self.deduplicated
    }

    /// Ontologies evicted to stubs.
    #[must_use]
    pub fn evictions(&self) -> u64 {
        self.evictions
    }

    /// Pins released with `release`.
    #[must_use]
    pub fn released_pins(&self) -> u64 {
        self.released_pins
    }

    /// Pins released only by `Drop`: forgotten pins.
    #[must_use]
    pub fn dropped_pins(&self) -> u64 {
        self.dropped_pins
    }
}

impl fmt::Display for PoolStats {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "budget {}, resident {}, peak {}, loads {}, reloads {}, deduplicated {}, \
             evictions {}, pins released {} / dropped {}",
            self.budget.limit(),
            self.resident,
            self.peak,
            self.loads,
            self.reloads,
            self.deduplicated,
            self.evictions,
            self.released_pins,
            self.dropped_pins,
        )
    }
}

/// What a pool knows about one content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentReport {
    id: OntologyId,
    content: DocumentDigest,
    size: ApproxBytes,
    loads: u32,
    reloads: u32,
    resident: bool,
}

impl ContentReport {
    pub(super) fn new(
        id: OntologyId,
        content: DocumentDigest,
        size: ApproxBytes,
        loads: u32,
        reloads: u32,
        resident: bool,
    ) -> Self {
        Self {
            id,
            content,
            size,
            loads,
            reloads,
            resident,
        }
    }

    /// The declared ontology identity.
    #[must_use]
    pub fn id(&self) -> &OntologyId {
        &self.id
    }

    /// The content identity.
    #[must_use]
    pub fn content(&self) -> DocumentDigest {
        self.content
    }

    /// The approximate size of the ontology annotations and axioms when
    /// resident.
    #[must_use]
    pub fn size(&self) -> ApproxBytes {
        self.size
    }

    /// Times the axioms were stored by an admission.
    #[must_use]
    pub fn loads(&self) -> u32 {
        self.loads
    }

    /// Times a read reloaded the axioms after eviction.
    #[must_use]
    pub fn reloads(&self) -> u32 {
        self.reloads
    }

    /// Whether the axioms are resident now.
    #[must_use]
    pub fn is_resident(&self) -> bool {
        self.resident
    }
}
