//! The registry type.

use std::sync::{Mutex, MutexGuard, PoisonError};

use owl_structural_model::OntologyPool;

use super::{SessionRegistryBuilder, session::Session};
use crate::InProcessPool;

/// The reference [`OntologyRegistry`](owl_structural_model::OntologyRegistry):
/// one per session, editor tab or validation run, over a shared pool `P`,
/// [`InProcessPool`] unless another is named.
///
/// It resolves imports through its loader (for a
/// `LocalLoader` (feature `local-files`): `file:` IRIs, XML catalogs, then
/// directories), always pins a version for each import, admits each
/// document to the pool, and condenses the closure with
/// [`ImportGraphBuilder`](owl_structural_model::ImportGraphBuilder), which
/// also reports
/// [`DivergentOntology`](owl_structural_model::RegistryDiagnostic::DivergentOntology)
/// and documents that were
/// [not read completely](owl_structural_model::RegistryDiagnostic::PassedOver).
///
/// Pins are session-wide: once an import IRI has resolved to a document,
/// it resolves to that document for every later `resolve` of this registry.
/// Requested versions come from [`VersionPin`](crate::VersionPin)s. The
/// registry releases its admission pins as soon as it has read a header, so
/// the pool may evict anything the registry resolved.
///
/// The registry uses its pool through the
/// [`OntologyPool`] contract only, so it works over any pool and any loader
/// that pool accepts: a [`ContentPool`](crate::ContentPool) of another
/// content identity, or a pool of another crate.
#[derive(Debug)]
pub struct SessionRegistry<L, P: OntologyPool = InProcessPool> {
    pool: P,
    loader: L,
    session: Mutex<Session<P::ContentId>>,
}

impl<L, P: OntologyPool> SessionRegistry<L, P> {
    /// A registry over `pool` and `loader` that pins no version up front.
    /// An inherent function of the generic type, so it is callable through
    /// a type alias (`MyRegistry::new(pool, loader)`).
    #[must_use]
    pub fn new(pool: P, loader: L) -> Self {
        Self::builder(pool, loader).build()
    }

    /// Start configuring a registry over `pool` and `loader`.
    #[must_use]
    pub fn builder(pool: P, loader: L) -> SessionRegistryBuilder<L, P> {
        SessionRegistryBuilder::new(pool, loader)
    }

    pub(super) fn with_session(pool: P, loader: L, session: Session<P::ContentId>) -> Self {
        Self {
            pool,
            loader,
            session: Mutex::new(session),
        }
    }

    pub(super) fn shared_pool(&self) -> &P {
        &self.pool
    }

    pub(super) fn own_loader(&self) -> &L {
        &self.loader
    }

    /// The session state; never held across an await.
    pub(super) fn session(&self) -> MutexGuard<'_, Session<P::ContentId>> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
