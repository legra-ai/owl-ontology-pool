//! Fingerprinting a local file by its bytes.

use std::path::Path;

use owl_structural_model::{ByteDigest, DigestAlgorithm};
use tokio::{fs::File, io::AsyncReadExt};

use super::LoaderError;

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
