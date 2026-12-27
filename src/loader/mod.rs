//! Loaders over local files: catalogs, directories and syntax codecs.

mod document_file;
mod error;
mod file_uri;
mod fingerprint;
#[cfg(feature = "owl-functional")]
mod functional;
mod header_limit;
mod items;
mod local;
mod locate;
mod location;
mod name;
#[cfg(feature = "owl-xml")]
mod owl_xml;
#[cfg(feature = "rdf-mapping")]
mod rdf;
mod refusals;
#[cfg(feature = "rdf-mapping")]
mod refused_statement;
mod regular_file;
mod stamp;
mod substitutions;
mod summary;
mod syntax;
mod term_declarations;

pub(crate) use document_file::DocumentFile;
pub use error::LoaderError;
pub use header_limit::HeaderLimit;
pub use items::DocumentItems;
pub use local::{LocalLoader, LocalLoaderBuilder};
pub use location::FileLocation;
pub(crate) use name::DocumentName;
pub use refusals::{MappingRefusals, RefusalTally};
#[cfg(feature = "rdf-mapping")]
pub use refused_statement::{RefusalKind, RefusalObserver, RefusedStatement};
pub(crate) use regular_file::RegularFile;
pub use substitutions::{Substitution, Substitutions};
pub(crate) use term_declarations::TermDeclarations;
