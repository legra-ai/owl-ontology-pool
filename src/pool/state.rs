//! The pool's bookkeeping, always mutated under one short-held lock.

use std::{
    collections::HashMap,
    sync::{Arc, atomic::AtomicUsize},
};

use owl_structural_model::{
    ApproxBytes, DocumentItem, MemoryBudget, OntologyHeader, OntologyId, PassedOver,
};

use super::{
    ContentKey, ContextIdentity, StubDeclarations,
    decoding::Decoding,
    entry::Entry,
    eviction::{Candidate, EvictionPlan},
    key::DecodingKey,
    stats::{ContentReport, Counters, PoolStats},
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
    // bounded: one entry per distinct set of contents a declaration scope
    // was built over; each holds one number per content of the set.
    scopes: HashMap<Box<[u64]>, ContextIdentity>,
    resident: ApproxBytes,
    peak: ApproxBytes,
    /// What the stubs keep of their documents' declarations. Never evicted.
    declarations: ApproxBytes,
    clock: u64,
    counters: Counters,
}

impl<C: ContentKey, D> PoolState<C, D> {
    pub(super) fn new() -> Self {
        Self {
            entries: HashMap::new(),
            scopes: HashMap::new(),
            resident: ApproxBytes::ZERO,
            peak: ApproxBytes::ZERO,
            declarations: ApproxBytes::ZERO,
            clock: 0,
            counters: Counters::default(),
        }
    }

    /// The entry for `content`, created as a stub when the pool has never
    /// seen it.
    pub(super) fn entry(&mut self, content: &C, id: &OntologyId) -> &mut Entry<D> {
        let serial = self.entries.len() as u64;
        self.entries
            .entry(content.clone())
            .or_insert_with(|| Entry::stub(id.clone(), serial))
    }

    /// The identity of the scope over the stubs numbered `serials`: the
    /// same for the same set, whatever its order and repetitions, and
    /// never shared by two different sets.
    pub(super) fn scope_identity(&mut self, mut serials: Vec<u64>) -> ContextIdentity {
        serials.sort_unstable();
        serials.dedup();
        let next = ContextIdentity::new(self.scopes.len() as u64);
        *self.scopes.entry(serials.into()).or_insert(next)
    }

    pub(super) fn get(&self, content: &C) -> Option<&Entry<D>> {
        self.entries.get(content)
    }

    /// The memory of every resident body now.
    pub(super) fn resident(&self) -> ApproxBytes {
        self.resident
    }

    /// The memory of every stub's declarations.
    pub(super) fn declarations(&self) -> ApproxBytes {
        self.declarations
    }

    /// What the declarations leave of `budget` for the bodies: nothing when
    /// they alone are above it.
    pub(super) fn room(&self, budget: MemoryBudget) -> MemoryBudget {
        MemoryBudget::bytes((budget.limit() - self.declarations).get())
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
        self.counters.deduplicated += 1;
    }

    /// A read starts decoding `key` from its source. It is a load when no
    /// decoding of the key has completed and none is under way, else a
    /// reload. Counted when it ends: [`complete`](Self::complete),
    /// [`abandon`](Self::abandon) or [`refuse_begun`](Self::refuse_begun).
    pub(super) fn begin(&mut self, key: &DecodingKey<C>, id: &OntologyId) -> LoadKind {
        let decoding = self.decoding(key, id);
        let kind = decoding.next_kind();
        decoding.begin();
        kind
    }

    /// A decoding reached the end of its source.
    pub(super) fn complete(&mut self, key: &DecodingKey<C>, id: &OntologyId, kind: LoadKind) {
        self.decoding(key, id).complete(kind);
        match kind {
            LoadKind::Load => self.counters.loads += 1,
            LoadKind::Reload => self.counters.reloads += 1,
        }
    }

    /// A decoding that had produced items stopped before the end of its
    /// source: its reader dropped it, or the source failed.
    pub(super) fn abandon(&mut self, key: &DecodingKey<C>, id: &OntologyId) {
        self.decoding(key, id).end();
        self.counters.abandoned += 1;
    }

    /// A read was refused before it began: the pool is thrashing on it.
    pub(super) fn refuse(&mut self) {
        self.counters.refused += 1;
    }

    /// A read that had begun was refused before decoding: its content
    /// changed, or the loader failed to open it.
    pub(super) fn refuse_begun(&mut self, key: &DecodingKey<C>, id: &OntologyId) {
        self.decoding(key, id).end();
        self.counters.refused += 1;
    }

    /// Count `bytes` more of an in-flight copy as resident, evicting to
    /// make room. Fails, reserving nothing, when they do not fit.
    pub(super) fn reserve(&mut self, bytes: ApproxBytes, budget: MemoryBudget) -> bool {
        self.enforce(budget, bytes);
        if self.resident + bytes > self.room(budget).limit() {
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
    /// `incoming` more bytes fit what the declarations leave of the budget.
    pub(super) fn enforce(&mut self, budget: MemoryBudget, incoming: ApproxBytes) {
        let room = self.room(budget);
        if self.resident + incoming <= room.limit() {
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
        let plan = EvictionPlan::select(candidates, self.resident, incoming, room);
        for key in plan.victims() {
            let freed = self
                .entries
                .get_mut(&key.content)
                .and_then(|entry| entry.decoding_mut(key.context))
                .map_or(ApproxBytes::ZERO, Decoding::evict);
            self.resident = self.resident - freed;
            self.counters.evictions += 1;
        }
    }

    pub(super) fn stats(&self, budget: MemoryBudget) -> PoolStats {
        PoolStats::new(budget, self.resident, self.peak, self.counters)
            .with_declarations(self.declarations)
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

impl<C: ContentKey, D: StubDeclarations> PoolState<C, D> {
    /// Record what the loader's summary read of `content`. Its declarations
    /// count from now on, so bodies are evicted to make room for them.
    pub(super) fn summarize(
        &mut self,
        content: &C,
        header: OntologyHeader,
        declarations: D,
        passed_over: PassedOver,
        budget: MemoryBudget,
    ) -> Arc<AtomicUsize> {
        let added = declarations.kept_bytes();
        let id = header.id().clone();
        let entry = self.entry(content, &id);
        // Two admissions of one content at once both summarize it.
        let earlier = entry.summarize(header, declarations, passed_over);
        let pins = Arc::clone(entry.pins());
        let freed = earlier.map_or(ApproxBytes::ZERO, |earlier| earlier.kept_bytes());
        self.declarations = self.declarations + added - freed;
        self.enforce(budget, ApproxBytes::ZERO);
        pins
    }
}

#[cfg(test)]
mod tests {
    use super::PoolState;
    use crate::DocumentDigest;

    #[test]
    fn a_scope_identity_names_one_set_of_stubs_exactly() {
        let mut state = PoolState::<DocumentDigest, ()>::new();
        let one = state.scope_identity(vec![2, 0, 1]);
        assert_eq!(
            state.scope_identity(vec![0, 1, 2, 2]),
            one,
            "order and repeats"
        );
        let other = state.scope_identity(vec![0, 1]);
        assert_ne!(other, one);
        let empty = state.scope_identity(Vec::new());
        assert!(empty != one && empty != other);
        assert_eq!(state.scope_identity(Vec::new()), empty);
    }
}
