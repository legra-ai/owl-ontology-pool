//! Which resident decodings to evict: a pure decision.

use owl_structural_model::{ApproxBytes, MemoryBudget};

use super::key::DecodingKey;

/// One evictable resident decoding.
#[derive(Debug, Clone)]
pub(super) struct Candidate<C> {
    pub(super) key: DecodingKey<C>,
    pub(super) last_used: u64,
    pub(super) size: ApproxBytes,
}

/// Least recently used first, until `incoming` more bytes fit the budget.
#[derive(Debug)]
pub(super) struct EvictionPlan<C> {
    // bounded: at most every resident decoding.
    victims: Vec<DecodingKey<C>>,
}

impl<C: Ord> EvictionPlan<C> {
    pub(super) fn select(
        mut candidates: Vec<Candidate<C>>,
        resident: ApproxBytes,
        incoming: ApproxBytes,
        budget: MemoryBudget,
    ) -> Self {
        candidates
            .sort_by(|one, other| (one.last_used, &one.key).cmp(&(other.last_used, &other.key)));
        let mut remaining = resident + incoming;
        let victims = candidates
            .into_iter()
            .take_while(|candidate| {
                let over = remaining > budget.limit();
                if over {
                    remaining = remaining - candidate.size;
                }
                over
            })
            .map(|candidate| candidate.key)
            .collect();
        Self { victims }
    }

    pub(super) fn victims(&self) -> impl Iterator<Item = &DecodingKey<C>> {
        self.victims.iter()
    }
}

#[cfg(test)]
mod tests {
    use owl_structural_model::{ApproxBytes, MemoryBudget};

    use super::{Candidate, DecodingKey, EvictionPlan};
    use crate::DocumentDigest;

    fn key(byte: u8) -> DecodingKey<DocumentDigest> {
        DecodingKey {
            content: DocumentDigest::from_bytes([byte; 32]),
            context: None,
        }
    }

    fn candidate(byte: u8, last_used: u64, size: u64) -> Candidate<DocumentDigest> {
        Candidate {
            key: key(byte),
            last_used,
            size: ApproxBytes::new(size),
        }
    }

    #[test]
    fn evicts_least_recently_used_until_the_incoming_fits() {
        let plan = EvictionPlan::select(
            vec![
                candidate(1, 30, 40),
                candidate(2, 10, 40),
                candidate(3, 20, 40),
            ],
            ApproxBytes::new(120),
            ApproxBytes::new(30),
            MemoryBudget::bytes(100),
        );
        let victims: Vec<_> = plan.victims().cloned().collect();
        assert_eq!(victims, [key(2), key(3)]);
    }

    #[test]
    fn evicts_nothing_within_budget() {
        let plan = EvictionPlan::select(
            vec![candidate(1, 1, 10)],
            ApproxBytes::new(10),
            ApproxBytes::new(10),
            MemoryBudget::bytes(100),
        );
        assert_eq!(plan.victims().count(), 0);
    }
}
