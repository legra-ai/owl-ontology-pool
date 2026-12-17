//! The pool's bookkeeping, always mutated under one short-held lock.

use std::{collections::HashMap, sync::Arc};

use owl_structural_model::{Axiom, OntologyId};

use super::{
    ApproxBytes, MemoryBudget,
    decoding::Decoding,
    entry::Entry,
    eviction::{Candidate, EvictionPlan},
    key::DecodingKey,
    stats::{ContentReport, PoolStats},
};
use crate::DocumentDigest;

/// Whether a read decodes a content for the first time or again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LoadKind {
    Load,
    Reload,
}

/// Every stub and resident decoding of one pool.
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
    /// seen it.
    pub(super) fn entry(&mut self, content: DocumentDigest, id: &OntologyId) -> &mut Entry {
        self.entries
            .entry(content)
            .or_insert_with(|| Entry::stub(id.clone()))
    }

    pub(super) fn get(&self, content: &DocumentDigest) -> Option<&Entry> {
        self.entries.get(content)
    }

    /// The decoding under `key`, marked as used now.
    pub(super) fn decoding(&mut self, key: DecodingKey, id: &OntologyId) -> &mut Decoding {
        self.clock += 1;
        let tick = self.clock;
        let decoding = self.entry(key.content, id).decoding(key.context);
        decoding.touch(tick);
        decoding
    }

    /// Record an admission whose content was already known.
    pub(super) fn count_deduplicated(&mut self) {
        self.deduplicated += 1;
    }

    /// Count a read that decodes `key` from its source.
    pub(super) fn count(&mut self, key: DecodingKey, id: &OntologyId, kind: LoadKind) {
        let decoding = self.decoding(key, id);
        match kind {
            LoadKind::Load => decoding.count_load(),
            LoadKind::Reload => decoding.count_reload(),
        }
        match kind {
            LoadKind::Load => self.loads += 1,
            LoadKind::Reload => self.reloads += 1,
        }
    }

    /// Make room for `size` bytes, then hold the axioms under `key`. Fails
    /// (returns `false`) when they do not fit even with every evictable
    /// decoding evicted; the caller then streams them through instead.
    pub(super) fn install(
        &mut self,
        key: DecodingKey,
        id: &OntologyId,
        axioms: Arc<[Axiom]>,
        size: ApproxBytes,
        budget: MemoryBudget,
    ) -> bool {
        if size > budget.limit() {
            self.decoding(key, id).mark_oversized(size);
            return false;
        }
        self.enforce(budget, size);
        if self.resident + size > budget.limit() {
            return false;
        }
        let freed = self.decoding(key, id).install(axioms, size);
        self.resident = self.resident - freed + size;
        self.peak = self.peak.max(self.resident);
        true
    }

    /// Evict least recently used, unpinned, unread decodings until
    /// `incoming` more bytes fit the budget.
    pub(super) fn enforce(&mut self, budget: MemoryBudget, incoming: ApproxBytes) {
        if self.resident + incoming <= budget.limit() {
            return;
        }
        // bounded: at most every resident decoding.
        let candidates = self
            .entries
            .iter()
            .flat_map(|(content, entry)| {
                let pinned = entry.is_pinned();
                entry
                    .decodings()
                    .filter(move |(_, decoding)| decoding.is_evictable(pinned))
                    .map(|(context, decoding)| Candidate {
                        key: DecodingKey {
                            content: *content,
                            context,
                        },
                        last_used: decoding.last_used(),
                        size: decoding.size(),
                    })
            })
            .collect();
        let plan = EvictionPlan::select(candidates, self.resident, incoming, budget);
        for key in plan.victims() {
            let freed = self
                .entries
                .get_mut(&key.content)
                .and_then(|entry| entry.decoding_mut(key.context))
                .map_or(ApproxBytes::ZERO, Decoding::evict);
            self.resident = self.resident - freed;
            self.evictions += 1;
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

    /// One report per content, in content order, summed over its decodings.
    pub(super) fn contents(&self) -> Vec<ContentReport> {
        // bounded: one row per distinct content of this pool.
        let mut reports: Vec<_> = self
            .entries
            .iter()
            .map(|(content, entry)| {
                let (size, loads, reloads) = entry.decodings().fold(
                    (ApproxBytes::ZERO, 0_u32, 0_u32),
                    |(size, loads, reloads), (_, decoding)| {
                        (
                            size.max(decoding.size()),
                            loads.saturating_add(decoding.loads()),
                            reloads.saturating_add(decoding.reloads()),
                        )
                    },
                );
                ContentReport::new(
                    entry.id().clone(),
                    *content,
                    size,
                    loads,
                    reloads,
                    entry.is_resident(),
                )
            })
            .collect();
        reports.sort_by_key(ContentReport::content);
        reports
    }
}
