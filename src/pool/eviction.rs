//! Which resident ontologies to evict: a pure decision.

use super::{ApproxBytes, MemoryBudget};
use crate::DocumentDigest;

/// One evictable resident ontology.
#[derive(Debug, Clone, Copy)]
pub(super) struct Candidate {
    pub(super) content: DocumentDigest,
    pub(super) last_used: u64,
    pub(super) size: ApproxBytes,
}

/// Least recently used first, until `incoming` more bytes fit the budget.
#[derive(Debug)]
pub(super) struct EvictionPlan {
    // bounded: at most every resident ontology.
    victims: Vec<DocumentDigest>,
}

impl EvictionPlan {
    pub(super) fn select(
        mut candidates: Vec<Candidate>,
        resident: ApproxBytes,
        incoming: ApproxBytes,
        budget: MemoryBudget,
    ) -> Self {
        candidates.sort_by_key(|candidate| (candidate.last_used, candidate.content));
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
            .map(|candidate| candidate.content)
            .collect();
        Self { victims }
    }

    pub(super) fn victims(&self) -> impl Iterator<Item = &DocumentDigest> {
        self.victims.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::{ApproxBytes, Candidate, EvictionPlan, MemoryBudget};
    use crate::DocumentDigest;

    fn candidate(byte: u8, last_used: u64, size: u64) -> Candidate {
        Candidate {
            content: DocumentDigest::from_bytes([byte; 32]),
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
        let victims: Vec<_> = plan.victims().copied().collect();
        assert_eq!(
            victims,
            [
                DocumentDigest::from_bytes([2; 32]),
                DocumentDigest::from_bytes([3; 32])
            ]
        );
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
