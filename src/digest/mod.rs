//! Content identity of admitted documents.

mod content_hasher;
mod document_digest;

pub(crate) use content_hasher::ContentHasher;
pub use document_digest::DocumentDigest;
