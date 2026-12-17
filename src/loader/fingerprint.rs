//! Fingerprinting a local file by its bytes, re-hashing only when its
//! metadata changed.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::SystemTime,
};

use owl_structural_model::{ByteDigest, DigestAlgorithm};
use tokio::{fs::File, io::AsyncReadExt};

use super::{LoaderError, stamp::FileStamp};

/// The bytes read per step while hashing.
const CHUNK_BYTES: usize = 64 * 1024;

/// The BLAKE3 digest of a file's bytes, read in fixed-size chunks.
pub(super) struct FileDigest;

impl FileDigest {
    pub(super) async fn of(path: &Path) -> Result<ByteDigest, LoaderError> {
        let mut file = File::open(path)
            .await
            .map_err(|error| LoaderError::io(path, error))?;
        let mut hasher = blake3::Hasher::new();
        // bounded: one fixed-size chunk.
        let mut chunk = vec![0; CHUNK_BYTES];
        loop {
            let read = file
                .read(&mut chunk)
                .await
                .map_err(|error| LoaderError::io(path, error))?;
            if read == 0 {
                break;
            }
            hasher.update(&chunk[..read]);
        }
        Ok(ByteDigest::new(
            DigestAlgorithm::Blake3,
            *hasher.finalize().as_bytes(),
        ))
    }
}

/// The last digest of each file, with the stamp it was taken under.
///
/// A file whose stamp ([`FileStamp`]) is unchanged since a settled digest
/// is not read again; any other file is hashed in full. A digest taken
/// within the racy window of the file's last change is not reused.
#[derive(Debug, Default)]
pub(super) struct FileDigests {
    // bounded: one entry per document this loader fingerprinted.
    known: Mutex<HashMap<PathBuf, (FileStamp, ByteDigest)>>,
}

impl FileDigests {
    pub(super) async fn of(&self, path: &Path) -> Result<ByteDigest, LoaderError> {
        let stamp = FileStamp::of(path).await?;
        if let Some(digest) = self.reusable(path, stamp) {
            return Ok(digest);
        }
        let hashed_at = SystemTime::now();
        let digest = FileDigest::of(path).await?;
        let after = FileStamp::of(path).await?;
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if after == stamp && stamp.is_settled_at(hashed_at) {
            known.insert(path.to_path_buf(), (stamp, digest));
        } else {
            known.remove(path);
        }
        Ok(digest)
    }

    fn reusable(&self, path: &Path, stamp: FileStamp) -> Option<ByteDigest> {
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let (known_stamp, digest) = known.get(path)?;
        (*known_stamp == stamp).then_some(*digest)
    }
}
