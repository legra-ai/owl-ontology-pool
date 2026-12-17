//! The declaration context of a scope of stubs.

use std::sync::Arc;

use iri_rfc3987::Iri;
use owl_structural_model::{
    DeclarationContext, DeclarationFacts, DeclarationLookupError, EntityKinds,
};

use crate::DocumentDigest;

/// Identifies the scope a document was decoded under: the sorted content
/// identities of its stubs. Equal signatures give equal declarations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ScopeSignature([u8; 32]);

impl ScopeSignature {
    const DOMAIN: &'static [u8] = b"owl-ontology-pool/declaration-scope/v1\0";

    fn of(mut contents: Vec<DocumentDigest>) -> Self {
        contents.sort_unstable();
        contents.dedup();
        let mut hasher = blake3::Hasher::new();
        hasher.update(Self::DOMAIN);
        for content in &contents {
            hasher.update(content.as_bytes());
        }
        Self(*hasher.finalize().as_bytes())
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
    signature: ScopeSignature,
}

impl ScopeDeclarations {
    pub(super) fn new(scope: Vec<(DocumentDigest, Arc<DeclarationFacts>)>) -> Self {
        let signature = ScopeSignature::of(scope.iter().map(|(content, _)| *content).collect());
        Self {
            facts: scope.into_iter().map(|(_, facts)| facts).collect(),
            signature,
        }
    }

    pub(super) fn signature(&self) -> ScopeSignature {
        self.signature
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
