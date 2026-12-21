//! The pool's bookkeeping, always mutated under one short-held lock.

use std::{collections::HashMap, sync::Arc};

use owl_structural_model::{ApproxBytes, DocumentItem, MemoryBudget, OntologyId};

use super::{
    ContentKey,
    decoding::Decoding,
    entry::Entry,
    eviction::{Candidate, EvictionPlan},
    key::DecodingKey,
    stats::{ContentReport, PoolStats},
};

/// Whether a read decodes a content for the first time or again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LoadKind {
    Load,
    Reload,
}

/// Every stub and resident decoding of one pool.
pub(super) struct PoolState<C, D> {
    // bounded: one stub per distinct content admitted to this pool; the
    // bodies themselves are bounded by the memory budget.
    entries: HashMap<C, Entry<D>>,
    resident: ApproxBytes,
    peak: ApproxBytes,
    clock: u64,
    loads: u64,
    reloads: u64,
    deduplicated: u64,
    evictions: u64,
}

impl<C: ContentKey, D> PoolState<C, D> {
    pub(super) fn new() -> Self {
        Self {
            entries: HashMap::new(),
            resident: ApproxBytes::ZERO,
            peak: ApproxBytes::ZERO,
            clock: 0,
            loads: 0,
            reloads: 0,
            deduplicated: 0,
            evictions: 0,
        }
    }

    /// The entry for `content`, created as a stub when the pool has never
    /// seen it.
    pub(super) fn entry(&mut self, content: &C, id: &OntologyId) -> &mut Entry<D> {
        self.entries
            .entry(content.clone())
            .or_insert_with(|| Entry::stub(id.clone()))
    }

    pub(super) fn get(&self, content: &C) -> Option<&Entry<D>> {
        self.entries.get(content)
    }

    /// The memory of every resident body now.
    pub(super) fn resident(&self) -> ApproxBytes {
        self.resident
    }

    /// The decoding under `key`, marked as used now.
    pub(super) fn decoding(&mut self, key: &DecodingKey<C>, id: &OntologyId) -> &mut Decoding {
        self.clock += 1;
        let tick = self.clock;
        let decoding = self.entry(&key.content, id).decoding(key.context);
        decoding.touch(tick);
        decoding
    }

    /// Record an admission whose content was already known.
    pub(super) fn count_deduplicated(&mut self) {
        self.deduplicated += 1;
    }

    /// Count a read that decodes `key` from its source.
    pub(super) fn count(&mut self, key: &DecodingKey<C>, id: &OntologyId, kind: LoadKind) {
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

    /// Count `bytes` more of an in-flight copy as resident, evicting to
    /// make room. Fails, reserving nothing, when they do not fit.
    pub(super) fn reserve(&mut self, bytes: ApproxBytes, budget: MemoryBudget) -> bool {
        self.enforce(budget, bytes);
        if self.resident + bytes > budget.limit() {
            return false;
        }
        self.resident = self.resident + bytes;
        self.peak = self.peak.max(self.resident);
        true
    }

    /// Return reserved bytes of an abandoned in-flight copy.
    pub(super) fn release(&mut self, bytes: ApproxBytes) {
        self.resident = self.resident - bytes;
    }

    /// Hold the completed copy under `key`; its `size` bytes were already
    /// reserved while it was filled.
    pub(super) fn install_reserved(
        &mut self,
        key: &DecodingKey<C>,
        id: &OntologyId,
        items: Arc<Vec<DocumentItem>>,
        size: ApproxBytes,
    ) {
        let decoding = self.decoding(key, id);
        decoding.set_flight(None);
        let freed = decoding.install(items, size);
        self.resident = self.resident - freed;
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
                            content: content.clone(),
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
    pub(super) fn contents(&self) -> Vec<ContentReport<C>> {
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
                    content.clone(),
                    size,
                    loads,
                    reloads,
                    entry.is_resident(),
                )
            })
            .collect();
        reports.sort_by(|one, other| one.content().cmp(other.content()));
        reports
    }
}
