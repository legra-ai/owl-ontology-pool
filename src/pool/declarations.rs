//! The declaration context of a scope of stubs.

use std::{
    fmt,
    hash::{Hash, Hasher},
    sync::Arc,
};

use iri_rfc3987::Iri;
use owl_structural_model::{
    DeclarationContext, DeclarationFacts, DeclarationLookupError, EntityKinds,
};

/// The identity of a declaration context: a BLAKE3 digest over the sorted,
/// deduplicated content identities of its scope's stubs.
///
/// A stub's declarations are fixed by its content, so equal identities
/// answer every lookup alike, and a context-sensitive document decoded
/// under equal identities yields identical axioms. The pool keys decoded
/// copies by it.
///
/// It is valid within one process: the content identities are fed to the
/// digest through their [`Hash`] implementation, which is not a stable
/// encoding across machines or versions. Never store it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContextIdentity([u8; 32]);

impl ContextIdentity {
    const DOMAIN: &'static [u8] = b"owl-ontology-pool/declaration-scope/v2\0";

    pub(super) fn of<'c, C: Hash + Ord + 'c>(contents: impl IntoIterator<Item = &'c C>) -> Self {
        // bounded: one reference per ontology of one imports closure.
        let mut contents: Vec<&C> = contents.into_iter().collect();
        contents.sort_unstable();
        contents.dedup();
        let mut hasher = DigestHasher(blake3::Hasher::new());
        hasher.0.update(Self::DOMAIN);
        for content in contents {
            content.hash(&mut hasher);
        }
        Self(*hasher.0.finalize().as_bytes())
    }

    /// The 32 digest bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// Feeds what a [`Hash`] implementation writes into a BLAKE3 digest.
struct DigestHasher(blake3::Hasher);

impl Hasher for DigestHasher {
    fn write(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    /// Unused: the full digest is read from the inner hasher.
    fn finish(&self) -> u64 {
        let digest = self.0.finalize();
        let mut head = [0; 8];
        head.copy_from_slice(&digest.as_bytes()[..8]);
        u64::from_le_bytes(head)
    }
}

/// The declarations of a set of stubs of a
/// [`ContentPool`](crate::ContentPool): the
/// [`OntologyPool::Declarations`](owl_structural_model::OntologyPool::Declarations)
/// of the pool.
///
/// A lookup asks the declarations `D` of each stub in turn and answers with
/// the union. For in-memory [`DeclarationFacts`] every answer is ready at
/// once; for declarations kept in storage each stub costs one lookup there.
/// Stub declarations outlive eviction, so a lookup never loads an ontology.
/// Cheap to clone.
pub struct ScopeDeclarations<D> {
    // bounded: one shared reference per ontology of one imports closure.
    members: Arc<[Arc<D>]>,
    identity: ContextIdentity,
}

impl<D> ScopeDeclarations<D> {
    pub(super) fn new(members: Vec<Arc<D>>, identity: ContextIdentity) -> Self {
        Self {
            members: members.into(),
            identity,
        }
    }

    /// The identity of this context.
    #[must_use]
    pub fn identity(&self) -> ContextIdentity {
        self.identity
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

impl<D> Clone for ScopeDeclarations<D> {
    fn clone(&self) -> Self {
        Self {
            members: Arc::clone(&self.members),
            identity: self.identity,
        }
    }
}

impl<D> fmt::Debug for ScopeDeclarations<D> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ScopeDeclarations")
            .field("members", &self.members.len())
            .field("identity", &self.identity)
            .finish()
    }
}

impl<D: DeclarationContext> DeclarationContext for ScopeDeclarations<D> {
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
}
