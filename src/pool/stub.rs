//! What a stub keeps of one document's declarations.

use std::{pin::Pin, sync::Arc};

use iri_rfc3987::Iri;
use owl_structural_model::{
    ApproxBytes, DeclarationContext, DeclarationLookupError, DocumentSource, EntityKinds,
    OntologyLoader, PropertyUse,
};

mod sealed {
    pub trait Sealed {}
}

/// What a stub of a [`ContentPool`](super::ContentPool) keeps of one
/// document's declarations, and how a scope's context gets that document's
/// lookup from it.
///
/// There are two kinds, and the pool's second type parameter picks one:
///
/// - **Any [`DeclarationContext`] `D`**: the stub keeps the lookup the
///   loader's `summarize` returned (in-memory
///   [`DeclarationFacts`](owl_structural_model::DeclarationFacts), for
///   instance). A scope's context shares it; the loader is not asked again.
/// - **[`LoaderDeclarations`]**: the stub keeps nothing. Each time a
///   scope's context is built, the pool asks the loader for the document's
///   lookup ([`OntologyLoader::declarations`]). This suits a loader over a
///   store: no reference into the store outlives the context, and the
///   pool's type does not name the store.
///
/// The trait is sealed: these are the only implementations.
pub trait StubDeclarations: sealed::Sealed + Send + Sync + Sized + 'static {
    /// One document's lookup inside a scope's context.
    type Lookup: DeclarationContext + 'static;

    /// Whether the lookup is read through the loader when a scope's
    /// context is built. The pool then verifies the source's content
    /// against the stub first, as it does before a reload.
    const THROUGH_LOADER: bool;

    /// The memory of what a stub keeps, which counts towards the budget.
    #[doc(hidden)]
    fn kept_bytes(&self) -> ApproxBytes;

    /// The lookup of the document at `source`, whose stub keeps `stub`.
    #[doc(hidden)]
    fn lookup<L: OntologyLoader>(
        stub: &Arc<Self>,
        loader: &L,
        source: &DocumentSource,
    ) -> impl Future<Output = Result<Self::Lookup, L::Error>> + Send;
}

impl<D: DeclarationContext + 'static> sealed::Sealed for D {}

impl<D: DeclarationContext + 'static> StubDeclarations for D {
    type Lookup = Arc<D>;

    const THROUGH_LOADER: bool = false;

    fn kept_bytes(&self) -> ApproxBytes {
        self.approx_bytes()
    }

    fn lookup<L: OntologyLoader>(
        stub: &Arc<Self>,
        _: &L,
        _: &DocumentSource,
    ) -> impl Future<Output = Result<Arc<D>, L::Error>> + Send {
        std::future::ready(Ok(Arc::clone(stub)))
    }
}

/// The stub declarations of a pool whose stubs keep none: the loader gives
/// each document's lookup again whenever a scope's context is built.
///
/// Name it as the pool's second type parameter,
/// `ContentPool<MyContentId, LoaderDeclarations>`. It is built from any
/// loader's declarations (and drops them), so every loader whose
/// fingerprint fits the pool can be used with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoaderDeclarations;

impl<T: DeclarationContext> From<T> for LoaderDeclarations {
    fn from(_: T) -> Self {
        Self
    }
}

impl sealed::Sealed for LoaderDeclarations {}

impl StubDeclarations for LoaderDeclarations {
    type Lookup = LoaderLookup;

    const THROUGH_LOADER: bool = true;

    fn kept_bytes(&self) -> ApproxBytes {
        ApproxBytes::ZERO
    }

    async fn lookup<L: OntologyLoader>(
        _: &Arc<Self>,
        loader: &L,
        source: &DocumentSource,
    ) -> Result<LoaderLookup, L::Error> {
        let declarations = loader.declarations(source).await?;
        Ok(LoaderLookup(Box::new(declarations)))
    }
}

/// One document's lookup as its loader gave it, with the loader's type
/// erased so that the pool's type does not depend on it.
///
/// Each lookup allocates one boxed future. That is small beside the
/// storage query such a lookup awaits; in-memory declarations kept on the
/// stub do not take this path.
pub struct LoaderLookup(Box<dyn ErasedContext>);

impl std::fmt::Debug for LoaderLookup {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("LoaderLookup")
    }
}

type Lookup<'a, T> = Pin<Box<dyn Future<Output = Result<T, DeclarationLookupError>> + Send + 'a>>;

/// [`DeclarationContext`] behind a pointer.
trait ErasedContext: Send + Sync {
    fn kinds<'a>(&'a self, entity: &'a Iri<String>) -> Lookup<'a, EntityKinds>;

    fn usage<'a>(&'a self, property: &'a Iri<String>) -> Lookup<'a, PropertyUse>;
}

impl<T: DeclarationContext> ErasedContext for T {
    fn kinds<'a>(&'a self, entity: &'a Iri<String>) -> Lookup<'a, EntityKinds> {
        Box::pin(self.declared_kinds(entity))
    }

    fn usage<'a>(&'a self, property: &'a Iri<String>) -> Lookup<'a, PropertyUse> {
        Box::pin(self.property_use(property))
    }
}

impl DeclarationContext for LoaderLookup {
    async fn declared_kinds(
        &self,
        entity: &Iri<String>,
    ) -> Result<EntityKinds, DeclarationLookupError> {
        self.0.kinds(entity).await
    }

    async fn property_use(
        &self,
        property: &Iri<String>,
    ) -> Result<PropertyUse, DeclarationLookupError> {
        self.0.usage(property).await
    }
}
