//! A file's cheap change validator: what its metadata says about its bytes.

use std::{
    fs::Metadata,
    io,
    path::Path,
    time::{Duration, SystemTime},
};

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

use tokio::fs::File;

use super::LoaderError;

/// How long after a stamp's newest timestamp the stamp is trusted. A write
/// within the same timestamp tick as the hash, on a filesystem with coarse
/// timestamps, would leave the stamp unchanged; a digest taken that close
/// to the last change is not reused (the "racily clean" rule of Git).
const RACY_WINDOW: Duration = Duration::from_secs(2);

/// Size, modification time and, on Unix, inode, device and status-change
/// time. Any write to the bytes changes the status-change time, which no
/// user call can set back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FileStamp {
    size: u64,
    modified: SystemTime,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

impl FileStamp {
    pub(super) async fn of(path: &Path) -> Result<Self, LoaderError> {
        let metadata = tokio::fs::metadata(path)
            .await
            .map_err(|error| LoaderError::io(path, error))?;
        Self::from_metadata(&metadata).map_err(|error| LoaderError::io(path, error))
    }

    /// The stamp of a file that is open.
    pub(super) async fn of_open(file: &File) -> io::Result<Self> {
        Self::from_metadata(&file.metadata().await?)
    }

    /// The size in bytes.
    pub(super) fn size(&self) -> u64 {
        self.size
    }

    fn from_metadata(metadata: &Metadata) -> io::Result<Self> {
        Ok(Self {
            size: metadata.len(),
            modified: metadata.modified()?,
            #[cfg(unix)]
            identity: (
                metadata.dev(),
                metadata.ino(),
                metadata.ctime(),
                metadata.ctime_nsec(),
            ),
        })
    }

    /// The newest change the stamp records.
    fn changed(&self) -> SystemTime {
        #[cfg(unix)]
        {
            let (_, _, seconds, nanos) = self.identity;
            let changed = u64::try_from(seconds)
                .ok()
                .zip(u32::try_from(nanos).ok())
                .map_or(SystemTime::UNIX_EPOCH, |(seconds, nanos)| {
                    SystemTime::UNIX_EPOCH + Duration::new(seconds, nanos)
                });
            changed.max(self.modified)
        }
        #[cfg(not(unix))]
        self.modified
    }

    /// Whether a digest taken from `hashed_at` on may stand for the bytes
    /// as long as the stamp is unchanged.
    pub(super) fn is_settled_at(&self, hashed_at: SystemTime) -> bool {
        self.changed() + RACY_WINDOW < hashed_at
    }
}
