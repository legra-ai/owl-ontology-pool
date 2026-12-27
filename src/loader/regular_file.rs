//! Opening only files that have an end.

use std::path::Path;

use tokio::fs::File;

use super::LoaderError;

/// The check before every opening of a file. A catalog may name anything:
/// opening a named pipe waits for a writer, perhaps for ever, and a device
/// may never end.
pub(crate) struct RegularFile;

impl RegularFile {
    /// Refuse what is at `path` unless it is a regular file or a symbolic
    /// link to one.
    pub(crate) async fn check(path: &Path) -> Result<(), LoaderError> {
        let metadata = tokio::fs::metadata(path)
            .await
            .map_err(|error| LoaderError::io(path, error))?;
        if metadata.is_file() {
            Ok(())
        } else {
            Err(LoaderError::NotARegularFile(path.to_path_buf()))
        }
    }

    /// Open the regular file at `path`.
    pub(super) async fn open(path: &Path) -> Result<File, LoaderError> {
        Self::check(path).await?;
        File::open(path)
            .await
            .map_err(|error| LoaderError::io(path, error))
    }
}
