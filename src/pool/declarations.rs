//! The declaration context of a scope of stubs.

use std::{fmt, sync::Arc};

use iri_rfc3987::Iri;
use owl_structural_model::{
    DeclarationContext, DeclarationFacts, DeclarationLookupError, EntityKinds, PropertyUse,
};

use super::StubDeclarations;

/// The identity of a declaration context: which set of stubs its scope
/// holds, as the pool that built it numbers them.
///
/// A stub's declarations are fixed by its content, so equal identities
/// answer every lookup alike, and a context-sensitive document decoded
/// under equal identities yields identical axioms. The pool keys decoded
/// copies by it.
///
/// It is exact (two different sets of contents never share an identity)
/// and it means something only to the pool that issued it, for as long as
/// that pool lives. Never store it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContextIdentity(u64);

impl ContextIdentity {
    pub(super) const fn new(number: u64) -> Self {
        Self(number)
    }
}

/// Marks the pool a context was built by. Compared by address, and kept
/// alive by every context, so an address is never reused while one exists.
#[derive(Debug, Default)]
pub(super) struct PoolMark;

/// A context was handed to a pool that did not build it.
///
/// A [`ContextIdentity`] is a number the issuing pool chose; another pool
/// would read it as one of its own scopes. The pool refuses instead, with
/// this error inside
/// [`RegistryError::Pool`](owl_structural_model::RegistryError::Pool).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForeignDeclarations;

impl fmt::Display for ForeignDeclarations {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(
            "the declaration context was built by another pool; build it with \
             `declarations` of the pool that reads the ontology",
        )
    }
}

impl std::error::Error for ForeignDeclarations {}

/// The declarations of a set of stubs of a
/// [`ContentPool`](crate::ContentPool): the
/// [`OntologyPool::Declarations`](owl_structural_model::OntologyPool::Declarations)
/// of the pool.
///
/// A lookup asks each document of the scope in turn and answers with the
/// union. For in-memory [`DeclarationFacts`] every answer is ready at once;
/// for declarations kept in storage each document costs one lookup there.
/// A lookup never loads an ontology. Cheap to clone.
pub struct ScopeDeclarations<D: StubDeclarations> {
    // bounded: one lookup per ontology of one imports closure.
    members: Arc<[D::Lookup]>,
    identity: ContextIdentity,
    pool: Arc<PoolMark>,
}

impl<D: StubDeclarations> ScopeDeclarations<D> {
    pub(super) fn new(
        members: Vec<D::Lookup>,
        identity: ContextIdentity,
        pool: &Arc<PoolMark>,
    ) -> Self {
        Self {
            members: members.into(),
            identity,
            pool: Arc::clone(pool),
        }
    }

    /// The identity of this context.
    #[must_use]
    pub fn identity(&self) -> ContextIdentity {
        self.identity
    }

    /// Whether the pool marked `pool` built this context.
    pub(super) fn is_of(&self, pool: &Arc<PoolMark>) -> bool {
        Arc::ptr_eq(&self.pool, pool)
    }

    /// How many stubs the scope holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.members.len()
    }

    /// Whether the scope holds no stub: the context of an ontology without
    /// imports.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }
}

impl ScopeDeclarations<DeclarationFacts> {
    /// The union of the kinds every stub of the scope declares, answered
    /// from memory.
    #[must_use]
    pub fn kinds_of(&self, entity: &Iri<String>) -> EntityKinds {
        self.members
            .iter()
            .fold(EntityKinds::empty(), |kinds, facts| {
                kinds.union(facts.kinds_of(entity))
            })
    }
}

impl<D: StubDeclarations> Clone for ScopeDeclarations<D> {
    fn clone(&self) -> Self {
        Self {
            members: Arc::clone(&self.members),
            identity: self.identity,
            pool: Arc::clone(&self.pool),
        }
    }
}

impl<D: StubDeclarations> fmt::Debug for ScopeDeclarations<D> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ScopeDeclarations")
            .field("members", &self.members.len())
            .field("identity", &self.identity)
            .finish()
    }
}

impl<D: StubDeclarations> DeclarationContext for ScopeDeclarations<D> {
    async fn declared_kinds(
        &self,
        entity: &Iri<String>,
    ) -> Result<EntityKinds, DeclarationLookupError> {
        let mut kinds = EntityKinds::empty();
        for member in self.members.iter() {
            kinds = kinds.union(member.declared_kinds(entity).await?);
        }
        Ok(kinds)
    }

    async fn property_use(
        &self,
        property: &Iri<String>,
    ) -> Result<PropertyUse, DeclarationLookupError> {
        let mut usage = PropertyUse::NONE;
        for member in self.members.iter() {
            usage = usage.union(member.property_use(property).await?);
        }
        Ok(usage)
    }
}
