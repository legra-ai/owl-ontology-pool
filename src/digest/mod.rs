//! The content identity of byte documents.

mod document_digest;
#[cfg(feature = "byte-digest")]
mod source_identity;

pub use document_digest::DocumentDigest;
