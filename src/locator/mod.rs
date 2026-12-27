//! Places to look for the documents of an ontology.

mod candidate;
mod no_locator;
mod ontology_locator;

pub use candidate::OntologyCandidate;
pub use no_locator::NoLocator;
pub use ontology_locator::OntologyLocator;
