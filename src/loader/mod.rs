//! Loaders over local files: catalogs, directories and syntax codecs.

mod document_file;
mod error;
mod file_uri;
mod fingerprint;
mod header_limit;
mod items;
mod local;
mod locate;
mod location;
mod read;
mod regular_file;
mod stamp;
mod substitutions;
mod syntax;

pub use document_file::{DocumentFile, DocumentReader};
pub use error::{DocumentFailure, LoaderError};
pub use header_limit::HeaderLimit;
pub use items::DocumentItems;
pub use local::{LocalLoader, LocalLoaderBuilder};
pub use location::FileLocation;
pub(crate) use read::LocalDocument;
pub(crate) use regular_file::RegularFile;
pub use substitutions::{Substitution, Substitutions};
pub(crate) use syntax::SyntaxSniffer;
