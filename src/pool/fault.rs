//! What a pool does when it detects a fault of its caller.

/// How a [`ContentPool`](super::ContentPool) responds to the two faults it
/// detects: thrashing, and a pin released only by `Drop`.
///
/// Chosen when the pool is built ([`PoolSettings`](super::PoolSettings),
/// [`PoolConfig`](super::PoolConfig)) and fixed for its lifetime. It is a
/// value, not a Cargo feature, so one crate's test build can never switch
/// it on in another crate's production build.
///
/// Thrashing is a typed, fatal error under either response:
/// [`RegistryError::Thrashing`](owl_structural_model::RegistryError::Thrashing).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FaultResponse {
    /// Return the typed thrash error, and count a pin released only by
    /// `Drop` in [`PoolStats::dropped_pins`](super::PoolStats::dropped_pins).
    /// The response of every pool that does not ask for another.
    #[default]
    Report,
    /// Panic at the fault, with the same message the error would carry.
    /// For test harnesses: a test can then never mask a thrash by handling
    /// the error, and a forgotten pin fails the test that forgot it.
    Panic,
}

impl FaultResponse {
    /// Whether a fault panics.
    #[must_use]
    pub const fn panics(self) -> bool {
        matches!(self, Self::Panic)
    }
}
