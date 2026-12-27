//! Finding every ontology in a project by reading its files.

mod catalogs;
mod diagnostic;
mod folder;
mod ignored;
mod locator;
mod ontologies;
mod read_catalogs;
mod registered;
mod scan;
mod scanner;
mod term;
mod term_namespace;
mod walk;

pub use diagnostic::ProjectDiagnostic;
pub use ontologies::ProjectOntologies;
pub use registered::RegisteredOntology;
pub use scan::ProjectScan;
