//! The registry type.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::{SessionRegistryBuilder, session::Session};
use crate::InProcessPool;

/// The reference [`OntologyRegistry`](owl_structural_model::OntologyRegistry):
/// one per session, editor tab or validation run, over a shared
/// [`InProcessPool`].
///
/// It resolves imports through its loader (for a
/// [`LocalLoader`](crate::LocalLoader): `file:` IRIs, XML catalogs, then
/// directories), always pins a version for each import, admits each
/// document to the pool, and condenses the closure with
/// [`ImportGraphBuilder`](owl_structural_model::ImportGraphBuilder), which
/// also reports
/// [`DivergentOntology`](owl_structural_model::RegistryDiagnostic::DivergentOntology).
///
/// Pins are session-wide: once an import IRI has resolved to a document,
/// it resolves to that document for every later `resolve` of this registry.
/// Requested versions come from [`VersionPin`](crate::VersionPin)s. The
/// registry releases its admission pins as soon as it has read a header, so
/// the pool may evict anything the registry resolved.
#[derive(Debug)]
pub struct SessionRegistry<L> {
    pool: InProcessPool,
    loader: L,
    session: Mutex<Session>,
}

impl<L> SessionRegistry<L> {
    /// Start configuring a registry over `pool` and `loader`.
    #[must_use]
    pub fn builder(pool: InProcessPool, loader: L) -> SessionRegistryBuilder<L> {
        SessionRegistryBuilder::new(pool, loader)
    }

    pub(super) fn new(pool: InProcessPool, loader: L, session: Session) -> Self {
        Self {
            pool,
            loader,
            session: Mutex::new(session),
        }
    }

    pub(super) fn in_process_pool(&self) -> &InProcessPool {
        &self.pool
    }

    pub(super) fn local_loader(&self) -> &L {
        &self.loader
    }

    /// The session state; never held across an await.
    pub(super) fn session(&self) -> MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
