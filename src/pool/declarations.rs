//! The declaration context of a scope of stubs.

use std::sync::Arc;

use iri_rfc3987::Iri;
use owl_structural_model::{
    DeclarationContext, DeclarationFacts, DeclarationLookupError, EntityKinds,
};

use crate::DocumentDigest;

/// The identity of a declaration context: a BLAKE3 digest over the sorted,
/// deduplicated content identities (themselves derived from the source
/// fingerprints) of its scope's stubs.
///
/// Stubs' facts are fixed by their content, so equal identities answer
/// every lookup alike, and a context-sensitive document decoded under equal
/// identities yields identical axioms. The order is the byte order of the
/// digest: total and the same on every machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContextIdentity([u8; 32]);

impl ContextIdentity {
    const DOMAIN: &'static [u8] = b"owl-ontology-pool/declaration-scope/v1\0";

    pub(super) fn of(mut contents: Vec<DocumentDigest>) -> Self {
        contents.sort_unstable();
        contents.dedup();
        let mut hasher = blake3::Hasher::new();
        hasher.update(Self::DOMAIN);
        for content in &contents {
            hasher.update(content.as_bytes());
        }
        Self(*hasher.finalize().as_bytes())
    }

    /// The 32 digest bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// The declarations of a set of stubs of an
/// [`InProcessPool`](crate::InProcessPool), answered from their summary
/// facts: the [`OntologyPool::Declarations`](owl_structural_model::OntologyPool::Declarations)
/// of the pool.
///
/// Cheap to clone. Facts outlive eviction, so a lookup never loads an
/// ontology, and every lookup is answered at once.
#[derive(Debug, Clone)]
pub struct ScopeDeclarations {
    // bounded: one shared facts table per ontology of one imports closure.
    facts: Arc<[Arc<DeclarationFacts>]>,
    identity: ContextIdentity,
}

impl ScopeDeclarations {
    pub(super) fn new(scope: Vec<(DocumentDigest, Arc<DeclarationFacts>)>) -> Self {
        let identity = ContextIdentity::of(scope.iter().map(|(content, _)| *content).collect());
        Self {
            facts: scope.into_iter().map(|(_, facts)| facts).collect(),
            identity,
        }
    }

    /// The identity of this context.
    #[must_use]
    pub fn identity(&self) -> ContextIdentity {
        self.identity
    }

    /// The union of the kinds every stub of the scope declares.
    #[must_use]
    pub fn kinds_of(&self, entity: &Iri<String>) -> EntityKinds {
        self.facts
            .iter()
            .fold(EntityKinds::empty(), |kinds, facts| {
                kinds.union(facts.kinds_of(entity))
            })
    }
}

impl DeclarationContext for ScopeDeclarations {
    fn declared_kinds(
        &self,
        entity: &Iri<String>,
    ) -> impl Future<Output = Result<EntityKinds, DeclarationLookupError>> + Send {
        std::future::ready(Ok(self.kinds_of(entity)))
    }
}
