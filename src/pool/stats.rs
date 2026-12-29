//! Snapshots of what a pool has done.

use std::fmt;

use owl_structural_model::{ApproxBytes, MemoryBudget, OntologyId};

/// What a pool has counted so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Counters {
    pub(super) loads: u64,
    pub(super) reloads: u64,
    pub(super) refused: u64,
    pub(super) abandoned: u64,
    pub(super) deduplicated: u64,
    pub(super) evictions: u64,
}

/// Counters and memory of one pool at one moment.
///
/// Every read that goes to the source ends in exactly one of four
/// counters: [`loads`](Self::loads) or [`reloads`](Self::reloads) when it
/// decoded the body to its end, [`refused_loads`](Self::refused_loads) when
/// the pool refused it before anything was decoded, and
/// [`abandoned_loads`](Self::abandoned_loads) when decoding began and
/// stopped early. A read still in progress is in none of them yet, and a
/// read served from the resident copy never is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolStats {
    budget: MemoryBudget,
    resident: ApproxBytes,
    peak: ApproxBytes,
    declarations: ApproxBytes,
    counters: Counters,
    released_pins: u64,
    dropped_pins: u64,
}

impl PoolStats {
    pub(super) fn new(
        budget: MemoryBudget,
        resident: ApproxBytes,
        peak: ApproxBytes,
        counters: Counters,
    ) -> Self {
        Self {
            budget,
            resident,
            peak,
            declarations: ApproxBytes::ZERO,
            counters,
            released_pins: 0,
            dropped_pins: 0,
        }
    }

    pub(super) fn with_declarations(mut self, declarations: ApproxBytes) -> Self {
        self.declarations = declarations;
        self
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

    /// Memory of ontology annotations and axioms resident now. The
    /// [`declarations`](Self::declarations) are not in it.
    #[must_use]
    pub fn resident(&self) -> ApproxBytes {
        self.resident
    }

    /// The most such memory ever resident at once.
    #[must_use]
    pub fn peak(&self) -> ApproxBytes {
        self.peak
    }

    /// Memory of the declarations that the stubs of all admitted ontologies
    /// keep now. It is part of the budget, so the annotations and axioms have
    /// only the rest. It is never evicted: to read the declarations of a
    /// document again, the whole document must be read again.
    #[must_use]
    pub fn declarations(&self) -> ApproxBytes {
        self.declarations
    }

    /// Whether the [`declarations`](Self::declarations) alone are above the
    /// budget. The pool goes on, but it uses more memory than the budget says
    /// and keeps no ontology: every read decodes its document again.
    #[must_use]
    pub fn declarations_exceed_budget(&self) -> bool {
        self.declarations > self.budget.limit()
    }

    /// Completed first loads: reads that decoded a body from its source
    /// to its end, the first time for that body. The source was verified
    /// against the stub before decoding began.
    #[must_use]
    pub fn loads(&self) -> u64 {
        self.counters.loads
    }

    /// Completed reloads: reads that decoded a body from its source to its
    /// end again, because it had been evicted or is too large to keep.
    #[must_use]
    pub fn reloads(&self) -> u64 {
        self.counters.reloads
    }

    /// Reads the pool refused before anything was decoded: the source's
    /// content was no longer the stub's
    /// ([`ContentChanged`](owl_structural_model::RegistryError::ContentChanged)),
    /// the loader failed to fingerprint or open it, or the pool was
    /// thrashing on it. None of these is a load.
    #[must_use]
    pub fn refused_loads(&self) -> u64 {
        self.counters.refused
    }

    /// Reads that began decoding and stopped before the end of the source:
    /// the reader dropped the stream, or the source failed part-way.
    #[must_use]
    pub fn abandoned_loads(&self) -> u64 {
        self.counters.abandoned
    }

    /// Admissions whose content the pool already knew: nothing was
    /// summarized or stored.
    #[must_use]
    pub fn deduplicated(&self) -> u64 {
        self.counters.deduplicated
    }

    /// Ontologies evicted to stubs.
    #[must_use]
    pub fn evictions(&self) -> u64 {
        self.counters.evictions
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
            "budget {}, declarations {}, resident {}, peak {}, loads {}, reloads {}, refused loads {}, \
             abandoned loads {}, deduplicated {}, evictions {}, pins released {} / dropped {}",
            self.budget.limit(),
            self.declarations,
            self.resident,
            self.peak,
            self.counters.loads,
            self.counters.reloads,
            self.counters.refused,
            self.counters.abandoned,
            self.counters.deduplicated,
            self.counters.evictions,
            self.released_pins,
            self.dropped_pins,
        )
    }
}

/// What a pool knows about one content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentReport<C> {
    id: OntologyId,
    content: C,
    size: ApproxBytes,
    loads: u32,
    reloads: u32,
    resident: bool,
}

impl<C> ContentReport<C> {
    pub(super) fn new(
        id: OntologyId,
        content: C,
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
    pub fn content(&self) -> &C {
        &self.content
    }

    /// The approximate size of the ontology annotations and axioms when
    /// resident.
    #[must_use]
    pub fn size(&self) -> ApproxBytes {
        self.size
    }

    /// Completed first loads of this content: one per declaration context
    /// it was decoded under.
    #[must_use]
    pub fn loads(&self) -> u32 {
        self.loads
    }

    /// Completed reloads of this content: bodies decoded to their end
    /// again.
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
