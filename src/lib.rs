#![doc = include_str!("../README.md")]

#[cfg(feature = "local-files")]
mod catalog;
mod digest;
#[cfg(feature = "local-files")]
mod loader;
mod locator;
mod pool;
#[cfg(feature = "local-files")]
mod project;
mod registry;

#[cfg(feature = "local-files")]
pub use catalog::XmlCatalog;
pub use digest::DocumentDigest;
#[cfg(feature = "local-files")]
pub use loader::{
    DocumentItems, FileLocation, HeaderLimit, LoaderError, LocalLoader, LocalLoaderBuilder,
    MappingRefusals, RefusalTally, Substitution, Substitutions,
};
#[cfg(feature = "rdf-mapping")]
pub use loader::{RefusalKind, RefusalObserver, RefusedStatement};
pub use locator::{NoLocator, OntologyCandidate, OntologyLocator};
pub use owl_structural_model::{ApproxBytes, MemoryBudget};
pub use pool::{
    ContentKey, ContentPool, ContentReport, ContextIdentity, FaultResponse, ForeignDeclarations,
    InProcessPool, LoaderDeclarations, LoaderLookup, PoolConfig, PoolItems, PoolPin, PoolSettings,
    PoolStats, ScopeDeclarations, StubDeclarations, ThrashPolicy,
};
#[cfg(feature = "local-files")]
pub use project::{ProjectDiagnostic, ProjectOntologies, ProjectScan, RegisteredOntology};
pub use registry::{SessionRegistry, SessionRegistryBuilder, VersionPin};
