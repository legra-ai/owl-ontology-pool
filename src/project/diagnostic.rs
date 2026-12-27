//! What a project scan could not read.

use std::path::Path;

use owl_structural_model::ImportIri;

use crate::{HeaderLimit, LoaderError};

/// A part of a project the scan could not read. The scan goes on without
/// it, so an ontology that is not found may be in there.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ProjectDiagnostic {
    /// A folder's entries could not be read, or not all of them.
    #[error("the folder was not read completely: {0}")]
    Folder(#[source] LoaderError),
    /// A `.gitignore` file could not be read, so its patterns do not count.
    #[error("the ignore file was not read: {0}")]
    IgnoreFile(#[source] LoaderError),
    /// A file was read as far as the [`HeaderLimit`] allows without coming to
    /// the end of an ontology header. Most likely it is a large data file.
    #[error("{}: no complete ontology header in the first {limit}", path.display())]
    HeaderBeyondLimit {
        /// The file.
        path: Box<Path>,
        /// How much of it was read.
        limit: HeaderLimit,
    },
    /// A Protégé catalog could not be read, or not all catalogs it chains to.
    #[error("the catalog was not read: {0}")]
    Catalog(#[source] LoaderError),
    /// A catalog is larger than a scan reads, so none of it counts.
    #[error("the catalog {} was not read: it is larger than {limit} bytes", path.display())]
    CatalogTooLarge {
        /// The catalog.
        path: Box<Path>,
        /// The size in bytes up to which a catalog is read.
        limit: u64,
    },
    /// A catalog names something that is no regular file: a folder, a named
    /// pipe or a device. It is not opened, since it might never end.
    #[error("{} is not a regular file and was not opened", .0.display())]
    NotARegularFile(Box<Path>),
    /// An entry of a catalog names a file that does not exist. The entry
    /// does not count.
    #[error("{} maps {ontology} to {}, which does not exist", catalog.display(), path.display())]
    CatalogEntry {
        /// The catalog.
        catalog: Box<Path>,
        /// The IRI the entry maps.
        ontology: ImportIri,
        /// The file that does not exist.
        path: Box<Path>,
    },
    /// An ontology document could not be read as far as its ontology IRI.
    #[error("the document was not read: {error}")]
    Document {
        /// The document.
        path: Box<Path>,
        /// Why it could not be read.
        #[source]
        error: LoaderError,
    },
}

impl ProjectDiagnostic {
    pub(super) fn document(path: &Path, error: LoaderError) -> Self {
        let path = path.into();
        match error {
            LoaderError::HeaderBeyondLimit { limit, .. } => Self::HeaderBeyondLimit { path, limit },
            LoaderError::NotARegularFile(_) => Self::NotARegularFile(path),
            error => Self::Document { path, error },
        }
    }

    pub(super) fn catalog(error: LoaderError) -> Self {
        match error {
            LoaderError::CatalogTooLarge { path, limit } => Self::CatalogTooLarge {
                path: path.into(),
                limit,
            },
            LoaderError::NotARegularFile(path) => Self::NotARegularFile(path.into()),
            error => Self::Catalog(error),
        }
    }

    /// The file or folder that was not read, or does not exist.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Document { path, .. }
            | Self::HeaderBeyondLimit { path, .. }
            | Self::CatalogTooLarge { path, .. }
            | Self::NotARegularFile(path)
            | Self::CatalogEntry { path, .. } => Some(path),
            Self::Folder(error) | Self::IgnoreFile(error) | Self::Catalog(error) => error.path(),
        }
    }

    /// Whether `wanted` may be missing because of this.
    pub(crate) fn may_hide(&self, wanted: &ImportIri) -> bool {
        match self {
            Self::Document { .. }
            | Self::HeaderBeyondLimit { .. }
            | Self::Folder(_)
            | Self::Catalog(_)
            | Self::CatalogTooLarge { .. }
            | Self::NotARegularFile(_) => true,
            Self::CatalogEntry { ontology, .. } => ontology == wanted,
            Self::IgnoreFile(_) => false,
        }
    }
}
