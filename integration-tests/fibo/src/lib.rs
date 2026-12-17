//! Load the pinned FIBO imports closure through [`owl_ontology_pool`] with a
//! memory budget smaller than FIBO, then read it in dependency order.

mod rss;
mod run;
mod source;
mod stub_loader;

pub use rss::PeakRss;
pub use run::{FiboRun, RunConfig};
pub use source::{FetchError, FiboRelease};
pub use stub_loader::StubbingLoader;
