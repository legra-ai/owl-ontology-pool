//! The pool's bookkeeping, always mutated under one short-held lock.

use std::collections::HashMap;

use owl_structural_model::OntologyId;

use super::{
    ApproxBytes, MemoryBudget,
    decode::Decoded,
    entry::Entry,
    eviction::{Candidate, EvictionPlan},
    stats::{ContentReport, PoolStats},
};
use crate::DocumentDigest;

/// Whether decoded axioms came from a first load or a reload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LoadKind {
    Load,
    Reload,
}

/// Every stub and resident ontology of one pool.
#[derive(Debug, Default)]
pub(super) struct PoolState {
    // bounded: one stub per distinct content admitted to this pool; the
    // axioms themselves are bounded by the memory budget.
    entries: HashMap<DocumentDigest, Entry>,
    resident: ApproxBytes,
    peak: ApproxBytes,
    clock: u64,
    loads: u64,
    reloads: u64,
    deduplicated: u64,
    evictions: u64,
}

impl PoolState {
    /// The entry for `content`, created as a stub when the pool has never
    /// seen it, and marked as used now.
    pub(super) fn entry(&mut self, content: DocumentDigest, id: &OntologyId) -> &mut Entry {
        self.clock += 1;
        let tick = self.clock;
        let entry = self
            .entries
            .entry(content)
            .or_insert_with(|| Entry::stub(id.clone()));
        entry.touch(tick);
        entry
    }

    pub(super) fn get(&self, content: &DocumentDigest) -> Option<&Entry> {
        self.entries.get(content)
    }

    /// Record an admission whose content was already resident.
    pub(super) fn count_deduplicated(&mut self) {
        self.deduplicated += 1;
    }

    /// Make room for `incoming` bytes, then hold the axioms decoded under
    /// `scope`.
    pub(super) fn install(
        &mut self,
        content: DocumentDigest,
        id: &OntologyId,
        decoded: Decoded,
        kind: LoadKind,
        budget: MemoryBudget,
    ) {
        let (axioms, size, scope) = decoded.into_parts();
        self.enforce(budget, size);
        let entry = self.entry(content, id);
        match kind {
            LoadKind::Load => entry.count_load(),
            LoadKind::Reload => entry.count_reload(),
        }
        let added = entry.install(axioms, size, scope);
        match kind {
            LoadKind::Load => self.loads += 1,
            LoadKind::Reload => self.reloads += 1,
        }
        self.resident = self.resident + added;
        self.peak = self.peak.max(self.resident);
    }

    /// Evict least recently used, unpinned, unread ontologies until
    /// `incoming` more bytes fit the budget.
    pub(super) fn enforce(&mut self, budget: MemoryBudget, incoming: ApproxBytes) {
        if self.resident + incoming <= budget.limit() {
            return;
        }
        // bounded: at most every resident ontology.
        let candidates = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.is_evictable())
            .map(|(content, entry)| Candidate {
                content: *content,
                last_used: entry.last_used(),
                size: entry.size(),
            })
            .collect();
        let plan = EvictionPlan::select(candidates, self.resident, incoming, budget);
        for content in plan.victims() {
            if let Some(entry) = self.entries.get_mut(content) {
                self.resident = self.resident - entry.evict();
                self.evictions += 1;
            }
        }
    }

    pub(super) fn stats(&self, budget: MemoryBudget) -> PoolStats {
        PoolStats::new(
            budget,
            self.resident,
            self.peak,
            [self.loads, self.reloads, self.deduplicated, self.evictions],
        )
    }

    /// One report per content, in content order.
    pub(super) fn contents(&self) -> Vec<ContentReport> {
        // bounded: one row per distinct content of this pool.
        let mut reports: Vec<_> = self
            .entries
            .iter()
            .map(|(content, entry)| {
                ContentReport::new(
                    entry.id().clone(),
                    *content,
                    entry.size(),
                    entry.loads(),
                    entry.reloads(),
                    entry.axioms().is_some(),
                )
            })
            .collect();
        reports.sort_by_key(ContentReport::content);
        reports
    }
}
