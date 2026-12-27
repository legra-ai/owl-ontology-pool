//! Why locating or decoding a local document failed.

use std::{
    error::Error,
    fmt::Display,
    io,
    path::{Path, PathBuf},
};

use async_fs_io::FsError;
use owl_structural_model::{DocumentLocation, DocumentSyntax, ImportIri};

use super::HeaderLimit;
use crate::{ProjectDiagnostic, ProjectScan};

/// A boxed codec or mapping error, keeping its source chain.
type Cause = Box<dyn Error + Send + Sync>;

/// Why a [`LocalLoader`](crate::LocalLoader) could not locate or decode a
/// document.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LoaderError {
    /// A file could not be read.
    #[error("{}: {source}", path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// The I/O failure.
        #[source]
        source: io::Error,
    },
    /// A catalog file is malformed.
    #[error("catalog {}: {reason}", path.display())]
    Catalog {
        /// The catalog file.
        path: PathBuf,
        /// What is wrong with it.
        reason: String,
    },
    /// A catalog file is larger than the loader reads.
    #[error("catalog {}: larger than {limit} bytes", path.display())]
    CatalogTooLarge {
        /// The catalog file.
        path: PathBuf,
        /// The size in bytes up to which a catalog is read.
        limit: u64,
    },
    /// A path names a folder, a named pipe, a device or the like. It is not
    /// opened: it might never end.
    #[error("{}: not a regular file", .0.display())]
    NotARegularFile(PathBuf),
    /// A location is not a `file:` IRI of an absolute path.
    #[error("not a local file location: {0}")]
    NotAFile(Box<DocumentLocation>),
    /// A file's syntax could not be told from its name or first bytes.
    #[error("cannot tell the ontology syntax of {}", .0.display())]
    UnknownSyntax(PathBuf),
    /// This build has no codec for the syntax.
    #[error("no loader for {0:?} documents in this build; enable its Cargo feature")]
    UnsupportedSyntax(DocumentSyntax),
    /// Several documents declare the import IRI, or a locator offers several
    /// for it, and none was pinned. The loader never chooses silently.
    #[error("{import} names several documents: {candidates:?}")]
    AmbiguousImport {
        /// The import.
        import: Box<ImportIri>,
        /// The matching files, in path order.
        candidates: Vec<PathBuf>,
    },
    /// Nothing found declares the import, but some files of the searched
    /// folders could not be read, and one of them may.
    #[error("{import} was not found; {}", Self::unread(unreadable))]
    NotFoundAmongUnreadable {
        /// The import.
        import: Box<ImportIri>,
        /// The files and folders that could not be read.
        unreadable: Vec<PathBuf>,
    },
    /// No local place knows the import, and the further
    /// [`OntologyLocator`](crate::OntologyLocator) could not be searched.
    #[error("searching for {import} failed: {source}")]
    Locator {
        /// The import.
        import: Box<ImportIri>,
        /// The locator's error.
        #[source]
        source: Cause,
    },
    /// The document declares no ontology, or more than one.
    #[error("{location}: {reason}")]
    Header {
        /// The document.
        location: Box<DocumentLocation>,
        /// What the header lacks.
        reason: &'static str,
    },
    /// The part of a file that a scan reads ended before its ontology header
    /// did. The file may hold data and no ontology.
    #[error("{}: no complete ontology header in the first {limit}", path.display())]
    HeaderBeyondLimit {
        /// The file.
        path: PathBuf,
        /// How much of it was read.
        limit: HeaderLimit,
    },
    /// The codec rejected the document.
    #[error("{location}: {source}")]
    Decode {
        /// The document.
        location: Box<DocumentLocation>,
        /// The codec's error.
        #[source]
        source: Cause,
    },
    /// The RDF mapping refused a candidate axiom and refusals are fatal.
    #[error("{location}: RDF mapping refused an axiom: {source}")]
    Refused {
        /// The document.
        location: Box<DocumentLocation>,
        /// The mapper's error.
        #[source]
        source: Cause,
    },
}

impl LoaderError {
    /// The most paths one message names.
    const NAMED: usize = 5;

    /// The file or folder that could not be read, for a failure of one.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Io { path, .. }
            | Self::Catalog { path, .. }
            | Self::CatalogTooLarge { path, .. }
            | Self::HeaderBeyondLimit { path, .. }
            | Self::NotARegularFile(path)
            | Self::UnknownSyntax(path) => Some(path),
            _ => None,
        }
    }

    /// Why `import`, found in none of `scans`, may be there all the same; none
    /// if they were read completely.
    pub(crate) fn not_found<'a>(
        import: &ImportIri,
        scans: impl IntoIterator<Item = &'a ProjectScan>,
    ) -> Option<Self> {
        // bounded: one path per file or folder that could not be read.
        let mut unreadable: Vec<PathBuf> = scans
            .into_iter()
            .flat_map(ProjectScan::diagnostics)
            .filter(|diagnostic| diagnostic.may_hide(import))
            .filter_map(ProjectDiagnostic::path)
            .map(Path::to_path_buf)
            .collect();
        unreadable.sort_unstable();
        unreadable.dedup();
        (!unreadable.is_empty()).then(|| Self::NotFoundAmongUnreadable {
            import: Box::new(import.clone()),
            unreadable,
        })
    }

    pub(crate) fn ambiguous(import: &ImportIri, mut candidates: Vec<PathBuf>) -> Self {
        candidates.sort_unstable();
        Self::AmbiguousImport {
            import: Box::new(import.clone()),
            candidates,
        }
    }

    fn unread(paths: &[PathBuf]) -> String {
        let named: Vec<_> = paths
            .iter()
            .take(Self::NAMED)
            .map(|path| path.display().to_string())
            .collect();
        let more = match paths.len().saturating_sub(Self::NAMED) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        format!(
            "it may be in what could not be read: {}{more}",
            named.join(", ")
        )
    }

    /// A failure of the file system functions, with its kind.
    pub(crate) fn file_system(path: &Path, error: FsError) -> Self {
        let source = match error {
            FsError::Io { source, .. } => source,
            other => io::Error::new(other.kind().unwrap_or(io::ErrorKind::InvalidData), other),
        };
        Self::io(path, source)
    }

    pub(crate) fn io(path: &Path, source: io::Error) -> Self {
        Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }

    pub(crate) fn catalog(path: &Path, reason: impl Display) -> Self {
        Self::Catalog {
            path: path.to_path_buf(),
            reason: reason.to_string(),
        }
    }

    #[cfg_attr(
        not(any(
            feature = "owl-functional",
            feature = "owl-xml",
            feature = "rdf-mapping"
        )),
        allow(dead_code, reason = "used by the codecs, all disabled in this build")
    )]
    pub(crate) fn header(location: &DocumentLocation, reason: &'static str) -> Self {
        Self::Header {
            location: Box::new(location.clone()),
            reason,
        }
    }

    #[cfg_attr(
        not(any(
            feature = "owl-functional",
            feature = "owl-xml",
            feature = "rdf-mapping"
        )),
        allow(dead_code, reason = "used by the codecs, all disabled in this build")
    )]
    pub(crate) fn decode(location: &DocumentLocation, source: impl Into<Cause>) -> Self {
        Self::Decode {
            location: Box::new(location.clone()),
            source: source.into(),
        }
    }

    #[cfg(feature = "rdf-mapping")]
    pub(crate) fn refused(location: &DocumentLocation, source: impl Into<Cause>) -> Self {
        Self::Refused {
            location: Box::new(location.clone()),
            source: source.into(),
        }
    }
}
