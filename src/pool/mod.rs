//! The in-process, content-deduplicated, evictable ontology pool.

mod admit;
mod budget;
mod contract;
mod declarations;
mod decoding;
mod entry;
mod eviction;
mod filling;
mod flight;
mod following;
mod in_process;
mod key;
mod pin;
mod reload;
mod state;
mod stats;
mod stream;
mod thrash;

pub use budget::{ApproxBytes, MemoryBudget};
pub use declarations::{ContextIdentity, ScopeDeclarations};
pub use in_process::InProcessPool;
pub use pin::PoolPin;
pub use stats::{ContentReport, PoolStats};
pub use stream::PoolAxioms;
pub use thrash::ThrashPolicy;
