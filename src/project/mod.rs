//! Finding every ontology in a project by reading its files.

mod diagnostic;
mod folder;
mod ignored;
mod ontologies;
mod registered;
mod scan;
mod scanner;
mod walk;

pub use diagnostic::ProjectDiagnostic;
pub use ontologies::ProjectOntologies;
pub use registered::RegisteredOntology;
pub use scan::ProjectScan;
