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
mod filling;
mod flight;
mod following;
mod key;
mod pin;
mod reload;
mod sizer;
mod state;
mod stats;
mod stream;
mod thrash;

pub use content_key::ContentKey;
pub use content_pool::{ContentPool, InProcessPool};
pub use declarations::{ContextIdentity, ScopeDeclarations};
pub use pin::PoolPin;
pub use stats::{ContentReport, PoolStats};
pub use stream::PoolItems;
pub use thrash::ThrashPolicy;
