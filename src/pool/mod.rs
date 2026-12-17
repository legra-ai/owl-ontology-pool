//! The in-process, content-deduplicated, evictable ontology pool.

mod admit;
mod budget;
mod contract;
mod declarations;
mod decode;
mod entry;
mod eviction;
mod in_process;
mod pin;
mod reload;
mod state;
mod stats;
mod stream;
mod thrash;

pub use budget::{ApproxBytes, MemoryBudget};
pub use declarations::ScopeDeclarations;
pub use in_process::InProcessPool;
pub use pin::PoolPin;
pub use stats::{ContentReport, PoolStats};
pub use stream::PoolAxioms;
pub use thrash::ThrashPolicy;
