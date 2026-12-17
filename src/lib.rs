#![doc = include_str!("../README.md")]

mod catalog;
mod digest;
mod loader;
mod pool;
mod registry;

pub use catalog::XmlCatalog;
pub use digest::DocumentDigest;
pub use loader::{
    DocumentAxioms, FileLocation, LoaderError, LocalLoader, LocalLoaderBuilder, MappingRefusals,
    RefusalTally,
};
pub use pool::{
    ApproxBytes, ContentReport, ContextIdentity, InProcessPool, MemoryBudget, PoolAxioms, PoolPin,
    PoolStats, ScopeDeclarations, ThrashPolicy,
};
pub use registry::{SessionRegistry, SessionRegistryBuilder, VersionPin};

/// True when this build panics on thrashing and asserts on pins released by
/// `Drop`: unit tests of this crate and builds with the `test-assertions`
/// feature. Production builds count and return errors instead.
pub const TEST_ASSERTIONS: bool = cfg!(any(test, feature = "test-assertions"));
