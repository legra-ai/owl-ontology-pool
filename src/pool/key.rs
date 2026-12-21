//! What one decoding of a document is stored under.

use owl_structural_model::DocumentSyntax;

use super::ContextIdentity;

/// The key of one decoded copy: the content, plus the declaration context
/// for documents whose decoding depends on it (the RDF family, in text or
/// stored). Equal keys hold identical axioms.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct DecodingKey<C> {
    pub(super) content: C,
    pub(super) context: Option<ContextIdentity>,
}

impl<C> DecodingKey<C> {
    /// The key of `content` in `syntax`, read under `context`.
    pub(super) fn new(content: C, syntax: DocumentSyntax, context: ContextIdentity) -> Self {
        Self {
            content,
            context: syntax.decodes_under_declarations().then_some(context),
        }
    }
}

#[cfg(test)]
mod tests {
    use owl_structural_model::DocumentSyntax;

    use super::{ContextIdentity, DecodingKey};
    use crate::DocumentDigest;

    #[test]
    fn only_context_sensitive_syntaxes_key_by_context() {
        let content = DocumentDigest::from_bytes([1; 32]);
        let (one, two) = (
            ContextIdentity::of(std::iter::empty::<&DocumentDigest>()),
            ContextIdentity::of([&content]),
        );
        let key = |syntax, context| DecodingKey::new(content, syntax, context);
        for insensitive in [
            DocumentSyntax::Functional,
            DocumentSyntax::OwlXml,
            DocumentSyntax::Manchester,
        ] {
            assert_eq!(key(insensitive, one), key(insensitive, two));
        }
        for sensitive in [
            DocumentSyntax::RdfXml,
            DocumentSyntax::JsonLd,
            DocumentSyntax::StoredGraph,
        ] {
            assert_ne!(key(sensitive, one), key(sensitive, two));
        }
    }
}
