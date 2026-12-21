//! Configuring a [`SessionRegistry`].

use owl_structural_model::OntologyPool;

use super::{SessionRegistry, VersionPin, session::Session};
use crate::InProcessPool;

/// Configures a [`SessionRegistry`].
#[derive(Debug)]
pub struct SessionRegistryBuilder<L, P = InProcessPool> {
    pool: P,
    loader: L,
    // bounded: the pins the caller requests.
    pins: Vec<VersionPin>,
}

impl<L, P: OntologyPool> SessionRegistryBuilder<L, P> {
    pub(super) fn new(pool: P, loader: L) -> Self {
        Self {
            pool,
            loader,
            pins: Vec::new(),
        }
    }

    /// Resolve imports of an ontology IRI to a specific version.
    #[must_use]
    pub fn pin_version(mut self, pin: VersionPin) -> Self {
        self.pins.push(pin);
        self
    }

    /// Add several pins: those of an application's own configuration, for
    /// instance.
    #[must_use]
    pub fn pin_versions(mut self, pins: impl IntoIterator<Item = VersionPin>) -> Self {
        self.pins.extend(pins);
        self
    }

    /// The configured registry.
    #[must_use]
    pub fn build(self) -> SessionRegistry<L, P> {
        SessionRegistry::with_session(self.pool, self.loader, Session::with_pins(self.pins))
    }
}
