//! What a pool is built from.

use owl_structural_model::MemoryBudget;

use super::FaultResponse;

/// The settings of a [`ContentPool`](super::ContentPool), read from a
/// configuration value.
///
/// Implement it for an application's own configuration type and build the
/// pool with [`ContentPool::from_config`](super::ContentPool::from_config):
/// that also works through a type alias of the pool, so no wrapper type or
/// extension trait is needed to construct it. [`PoolSettings`] is the
/// ready-made implementation, and a bare [`MemoryBudget`] is one too.
pub trait PoolConfig {
    /// How much decoded ontology content the pool aims to keep resident.
    fn memory_budget(&self) -> MemoryBudget;

    /// What the pool does at a fault; [`FaultResponse::Report`] unless
    /// overridden.
    fn fault_response(&self) -> FaultResponse {
        FaultResponse::Report
    }
}

impl PoolConfig for MemoryBudget {
    fn memory_budget(&self) -> MemoryBudget {
        *self
    }
}

/// The settings of a [`ContentPool`](super::ContentPool) as a plain value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolSettings {
    budget: MemoryBudget,
    fault_response: FaultResponse,
}

impl PoolSettings {
    /// Settings with `budget` and [`FaultResponse::Report`].
    #[must_use]
    pub const fn new(budget: MemoryBudget) -> Self {
        Self {
            budget,
            fault_response: FaultResponse::Report,
        }
    }

    /// The settings of a test harness: `budget`, and
    /// [`FaultResponse::Panic`], so thrashing and forgotten pins fail the
    /// test at once.
    #[must_use]
    pub const fn for_tests(budget: MemoryBudget) -> Self {
        Self::new(budget).with_fault_response(FaultResponse::Panic)
    }

    /// The same settings with another fault response.
    #[must_use]
    pub const fn with_fault_response(mut self, fault_response: FaultResponse) -> Self {
        self.fault_response = fault_response;
        self
    }
}

impl PoolConfig for PoolSettings {
    fn memory_budget(&self) -> MemoryBudget {
        self.budget
    }

    fn fault_response(&self) -> FaultResponse {
        self.fault_response
    }
}

#[cfg(test)]
mod tests {
    use owl_structural_model::MemoryBudget;

    use super::{FaultResponse, PoolConfig, PoolSettings};

    #[test]
    fn a_budget_alone_reports_faults_and_test_settings_panic() {
        let budget = MemoryBudget::mebibytes(4);
        assert_eq!(budget.fault_response(), FaultResponse::Report);
        assert_eq!(
            PoolSettings::new(budget).fault_response(),
            FaultResponse::Report
        );
        let tests = PoolSettings::for_tests(budget);
        assert_eq!(tests.memory_budget(), budget);
        assert!(tests.fault_response().panics());
    }
}
