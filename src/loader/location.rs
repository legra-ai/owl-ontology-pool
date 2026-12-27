//! Local files as `file:` document locations.

use std::path::{Path, PathBuf};

use iri_rfc3987::Iri;
use owl_structural_model::DocumentLocation;

use super::{LoaderError, file_uri::FileUri};

/// A local file, convertible to and from a `file:` [`DocumentLocation`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileLocation {
    path: PathBuf,
}

impl FileLocation {
    /// A file by absolute path.
    ///
    /// # Errors
    ///
    /// Returns [`LoaderError::Io`] when the path cannot be made absolute.
    pub fn try_from_path(path: &Path) -> Result<Self, LoaderError> {
        let path = std::path::absolute(path).map_err(|error| LoaderError::io(path, error))?;
        Ok(Self { path })
    }

    /// The file a `file:` location names.
    ///
    /// # Errors
    ///
    /// Returns [`LoaderError::NotAFile`] for any other location.
    pub fn try_from_location(location: &DocumentLocation) -> Result<Self, LoaderError> {
        let not_a_file = || LoaderError::NotAFile(Box::new(location.clone()));
        let path = FileUri::HERE
            .path_of(location.iri().as_str())
            .map(PathBuf::from)
            .ok_or_else(not_a_file)?;
        if !path.is_absolute() {
            return Err(not_a_file());
        }
        Ok(Self { path })
    }

    /// The absolute path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The `file:` location of this file, percent-encoded.
    ///
    /// # Errors
    ///
    /// Returns [`LoaderError::Io`] when the path is not Unicode or does not
    /// form an IRI.
    pub fn location(&self) -> Result<DocumentLocation, LoaderError> {
        let refused = |reason| LoaderError::io(&self.path, std::io::Error::other(reason));
        let path = self
            .path
            .to_str()
            .ok_or_else(|| refused("the path is not Unicode"))?;
        let iri = Iri::parse_owned(FileUri::HERE.uri_of(path))
            .map_err(|_| refused("the path does not form a file IRI"))?;
        Ok(DocumentLocation::new(iri))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::FileLocation;

    #[cfg(unix)]
    #[test]
    fn round_trips_paths_with_reserved_characters() {
        let file = FileLocation::try_from_path(Path::new("/tmp/a dir/ontology #1.owl")).unwrap();
        let location = file.location().unwrap();
        assert_eq!(
            location.iri().as_str(),
            "file:///tmp/a%20dir/ontology%20%231.owl"
        );
        assert_eq!(FileLocation::try_from_location(&location).unwrap(), file);
    }

    #[test]
    fn round_trips_a_path_of_this_system() {
        let file = FileLocation::try_from_path(Path::new("a dir/o.ttl")).unwrap();
        let location = file.location().unwrap();
        assert!(location.iri().as_str().starts_with("file:///"));
        assert_eq!(FileLocation::try_from_location(&location).unwrap(), file);
    }
}
