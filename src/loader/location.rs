//! Local files as `file:` document locations.

use std::path::{Path, PathBuf};

use iri_rfc3987::Iri;
use owl_structural_model::DocumentLocation;

use super::LoaderError;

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
        let encoded = location
            .iri()
            .as_str()
            .strip_prefix("file://")
            .ok_or_else(not_a_file)?;
        let path = PathBuf::from(Self::decode(encoded).ok_or_else(not_a_file)?);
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
    /// Returns [`LoaderError::NotAFile`] when the encoded path is not an IRI.
    pub fn location(&self) -> Result<DocumentLocation, LoaderError> {
        let encoded = Self::encode(&self.path.to_string_lossy());
        let iri = Iri::parse_owned(format!("file://{encoded}")).map_err(|_| {
            LoaderError::io(
                &self.path,
                std::io::Error::other("the path does not form a file IRI"),
            )
        })?;
        Ok(DocumentLocation::new(iri))
    }

    fn encode(path: &str) -> String {
        path.bytes()
            .map(|byte| match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                    char::from(byte).to_string()
                }
                other => format!("%{other:02X}"),
            })
            .collect()
    }

    fn decode(encoded: &str) -> Option<String> {
        let bytes = encoded.as_bytes();
        // bounded: one path.
        let mut decoded = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while let Some(&byte) = bytes.get(index) {
            if byte == b'%' {
                let hex = encoded.get(index + 1..index + 3)?;
                decoded.push(u8::from_str_radix(hex, 16).ok()?);
                index += 3;
            } else {
                decoded.push(byte);
                index += 1;
            }
        }
        String::from_utf8(decoded).ok()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::FileLocation;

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
}
