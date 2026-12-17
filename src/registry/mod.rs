//! One session's view of the ontologies in play.

mod builder;
mod contract;
mod resolve;
mod scope;
mod session;
mod session_registry;
mod version_pin;

pub use builder::SessionRegistryBuilder;
pub use session_registry::SessionRegistry;
pub use version_pin::VersionPin;
