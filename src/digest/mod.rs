//! The pool's content identity and memory measure.

mod axiom_size;
mod document_digest;
mod source_identity;

pub(crate) use axiom_size::AxiomSizer;
pub use document_digest::DocumentDigest;
