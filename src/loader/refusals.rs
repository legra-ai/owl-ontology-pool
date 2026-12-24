//! What to do when the RDF mapping refuses a candidate axiom.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, PoisonError},
};

#[cfg(feature = "rdf-mapping")]
use super::RefusalObserver;

/// The RDF syntaxes find axioms by offering candidate main triples to
/// `owl-rdf-mapping`, which refuses structures it does not support or that
/// lack the typing it needs. This decides what a refusal does.
#[derive(Debug, Clone, Default)]
pub enum MappingRefusals {
    /// A refusal ends the document's stream with
    /// [`LoaderError::Refused`](crate::LoaderError::Refused).
    #[default]
    Fail,
    /// Refused candidates are counted by kind in the tally and skipped.
    Skip(RefusalTally),
    /// Every refused statement is handed to the observer, with its document,
    /// the statement itself and the reason, and is then skipped.
    #[cfg(feature = "rdf-mapping")]
    Observe(Arc<dyn RefusalObserver>),
}

/// Counts of skipped refusals by kind, shared by every clone.
#[derive(Debug, Clone, Default)]
pub struct RefusalTally {
    // bounded: one row per refusal kind, a fixed set of mapper messages.
    counts: Arc<Mutex<BTreeMap<String, u64>>>,
}

impl RefusalTally {
    /// Count one refusal of `kind`.
    pub fn count(&self, kind: &str) {
        let mut counts = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
        *counts.entry(kind.to_owned()).or_default() += 1;
    }

    /// Refusals by kind.
    #[must_use]
    pub fn by_kind(&self) -> BTreeMap<String, u64> {
        self.counts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// All refusals.
    #[must_use]
    pub fn total(&self) -> u64 {
        self.by_kind().values().sum()
    }
}
