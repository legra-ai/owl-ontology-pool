//! What a project scan could not read.

use std::path::Path;

use crate::LoaderError;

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
        Self::Document {
            path: path.into(),
            error,
        }
    }

    /// The file or folder that was not read.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Document { path, .. } => Some(path),
            Self::Folder(error) | Self::IgnoreFile(error) => error.path(),
        }
    }

    /// Whether an ontology may be hidden behind this: a document or a
    /// folder that was not read, not an ignore file.
    #[must_use]
    pub fn may_hide_ontology(&self) -> bool {
        matches!(self, Self::Document { .. } | Self::Folder(_))
    }
}
