//! The pool's content identity and memory measure.

mod document_digest;
mod item_size;
mod source_identity;

pub use document_digest::DocumentDigest;
pub(crate) use item_size::ItemSizer;
