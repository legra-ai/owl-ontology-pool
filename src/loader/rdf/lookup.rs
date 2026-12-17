//! The registry's declaration context as the mapper's declaration lookup.

use std::sync::{Mutex, PoisonError};

use iri_rfc3987::Iri;
use owl_rdf_mapping::{DeclarationLookup, DeclaredKinds};
use owl_structural_model::{DeclarationContext, DeclarationLookupError};

/// Answers the mapper's lookups from a [`DeclarationContext`].
///
/// The mapper's lookup error is its graph's access error, which cannot
/// carry a context failure. A failed lookup is therefore answered as "not
/// declared" and recorded here; the reader checks [`Self::take_failure`]
/// after every entry and fails the document, discarding that entry, so a
/// failed lookup never yields an axiom.
pub(super) struct ContextLookup<D> {
    context: D,
    failure: Mutex<Option<DeclarationLookupError>>,
}

impl<D> ContextLookup<D> {
    pub(super) fn new(context: D) -> Self {
        Self {
            context,
            failure: Mutex::new(None),
        }
    }

    /// The first failed lookup since the last call.
    pub(super) fn take_failure(&self) -> Option<DeclarationLookupError> {
        self.failure
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

impl<E, D: DeclarationContext> DeclarationLookup<E> for ContextLookup<D> {
    async fn declared_kinds(&self, entity: &Iri<String>) -> Result<DeclaredKinds, E> {
        match self.context.declared_kinds(entity).await {
            Ok(kinds) => Ok(kinds.iter().collect()),
            Err(error) => {
                self.failure
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get_or_insert(error);
                Ok(DeclaredKinds::empty())
            }
        }
    }
}
