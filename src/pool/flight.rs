//! One load shared by every concurrent reader of a decoding.

use std::{
    pin::pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use owl_structural_model::DocumentItem;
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
    // bounded: reserved in the pool's budget item by item.
    Filling(Vec<DocumentItem>),
    Done(Arc<Vec<DocumentItem>>),
    Abandoned,
}

impl Default for Progress {
    fn default() -> Self {
        Self::Filling(Vec::new())
    }
}

/// What a follower finds at its position.
pub(super) enum Arrival {
    Item(Box<DocumentItem>),
    End,
    /// The copy was given up (over budget, failed or dropped); continue by
    /// streaming from the source.
    Abandoned,
}

impl Flight {
    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Append the next item and wake followers.
    pub(super) fn push(&self, item: DocumentItem) {
        if let Progress::Filling(items) = &mut *self.progress() {
            items.push(item);
        }
        self.arrived.notify_waiters();
    }

    /// Seal the copy; followers keep reading it.
    pub(super) fn complete(&self) -> Option<Arc<Vec<DocumentItem>>> {
        let mut progress = self.progress();
        let Progress::Filling(items) = std::mem::replace(&mut *progress, Progress::Abandoned)
        else {
            return None;
        };
        let items = Arc::new(items);
        *progress = Progress::Done(Arc::clone(&items));
        drop(progress);
        self.arrived.notify_waiters();
        Some(items)
    }

    /// Drop the copy; followers fall back to the source.
    pub(super) fn abandon(&self) {
        *self.progress() = Progress::Abandoned;
        self.arrived.notify_waiters();
    }

    /// The item at `index`, waiting for the loading reader to produce it.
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
            Progress::Filling(items) => items.get(index).cloned().map(Box::new).map(Arrival::Item),
            Progress::Done(items) => Some(
                items
                    .get(index)
                    .cloned()
                    .map(Box::new)
                    .map_or(Arrival::End, Arrival::Item),
            ),
            Progress::Abandoned => Some(Arrival::Abandoned),
        }
    }
}
