//! What a content identity must be to key a [`ContentPool`](super::ContentPool).

use std::{fmt::Debug, hash::Hash};

/// A content identity a [`ContentPool`](super::ContentPool) can be keyed
/// by: exactly the bounds of
/// [`OntologyPool::ContentId`](owl_structural_model::OntologyPool::ContentId),
/// under one name.
///
/// Never implemented by hand: every type with those bounds is a
/// `ContentKey`. A digest of a document's bytes is one; so is a composite
/// reference into a store, such as a commit and a graph.
pub trait ContentKey: Clone + Eq + Ord + Hash + Debug + Send + Sync + 'static {}

impl<T: Clone + Eq + Ord + Hash + Debug + Send + Sync + 'static> ContentKey for T {}
