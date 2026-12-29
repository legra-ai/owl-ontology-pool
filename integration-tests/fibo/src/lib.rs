//! Load the pinned FIBO imports closure through [`owl_ontology_pool`] with a
//! memory budget smaller than FIBO, then read it in dependency order.

/// The formats of the pool's own tests.
#[path = "../../../tests/common/formats/mod.rs"]
#[allow(missing_docs, reason = "an example that does not need them")]
pub mod formats;
mod rss;
mod run;
mod source;
mod stub_loader;

pub use rss::PeakRss;
pub use run::{FiboRun, RunConfig};
pub use source::{FetchError, FiboRelease};
pub use stub_loader::StubbingLoader;
