//! The in-process, content-deduplicated, evictable ontology pool, generic
//! over the content identity and over what a stub keeps of a document's
//! declarations.

mod admit;
mod content_key;
mod content_pool;
mod contract;
mod declarations;
mod decoding;
mod entry;
mod eviction;
mod fault;
mod filling;
mod flight;
mod following;
mod key;
mod pin;
mod reload;
mod settings;
mod sizer;
mod state;
mod stats;
mod stream;
mod stub;
mod thrash;

pub use content_key::ContentKey;
pub use content_pool::{ContentPool, InProcessPool};
pub use declarations::{ContextIdentity, ForeignDeclarations, ScopeDeclarations};
pub use fault::FaultResponse;
pub use pin::PoolPin;
pub use settings::{PoolConfig, PoolSettings};
pub use stats::{ContentReport, PoolStats};
pub use stream::PoolItems;
pub use stub::{LoaderDeclarations, LoaderLookup, StubDeclarations};
pub use thrash::ThrashPolicy;
