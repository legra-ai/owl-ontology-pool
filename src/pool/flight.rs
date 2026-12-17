//! One load shared by every concurrent reader of a decoding.

use std::{
    pin::pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use owl_structural_model::Axiom;
use tokio::sync::Notify;

/// The copy a load is filling. Its bytes are reserved in the pool's budget
/// as they arrive, so it is the one copy of the ontology in memory: the
/// loading reader fills it, later readers read it, and on completion it
/// becomes the resident copy without being copied.
#[derive(Debug, Default)]
pub(super) struct Flight {
    progress: Mutex<Progress>,
    arrived: Notify,
}

#[derive(Debug)]
enum Progress {
    // bounded: reserved in the pool's budget axiom by axiom.
    Filling(Vec<Axiom>),
    Done(Arc<Vec<Axiom>>),
    Abandoned,
}

impl Default for Progress {
    fn default() -> Self {
        Self::Filling(Vec::new())
    }
}

/// What a follower finds at its position.
pub(super) enum Arrival {
    Axiom(Box<Axiom>),
    End,
    /// The copy was given up (over budget, failed or dropped); continue by
    /// streaming from the source.
    Abandoned,
}

impl Flight {
    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Append the next axiom and wake followers.
    pub(super) fn push(&self, axiom: Axiom) {
        if let Progress::Filling(axioms) = &mut *self.progress() {
            axioms.push(axiom);
        }
        self.arrived.notify_waiters();
    }

    /// Seal the copy; followers keep reading it.
    pub(super) fn complete(&self) -> Option<Arc<Vec<Axiom>>> {
        let mut progress = self.progress();
        let Progress::Filling(axioms) = std::mem::replace(&mut *progress, Progress::Abandoned)
        else {
            return None;
        };
        let axioms = Arc::new(axioms);
        *progress = Progress::Done(Arc::clone(&axioms));
        drop(progress);
        self.arrived.notify_waiters();
        Some(axioms)
    }

    /// Drop the copy; followers fall back to the source.
    pub(super) fn abandon(&self) {
        *self.progress() = Progress::Abandoned;
        self.arrived.notify_waiters();
    }

    /// The axiom at `index`, waiting for the loading reader to produce it.
    pub(super) async fn at(&self, index: usize) -> Arrival {
        loop {
            let mut arrived = pin!(self.arrived.notified());
            arrived.as_mut().enable();
            if let Some(arrival) = self.look(index) {
                return arrival;
            }
            arrived.await;
        }
    }

    fn look(&self, index: usize) -> Option<Arrival> {
        match &*self.progress() {
            Progress::Filling(axioms) => {
                axioms.get(index).cloned().map(Box::new).map(Arrival::Axiom)
            }
            Progress::Done(axioms) => Some(
                axioms
                    .get(index)
                    .cloned()
                    .map(Box::new)
                    .map_or(Arrival::End, Arrival::Axiom),
            ),
            Progress::Abandoned => Some(Arrival::Abandoned),
        }
    }
}
