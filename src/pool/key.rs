//! What one decoding of a document is stored under.

use owl_structural_model::DocumentSyntax;

use super::ContextIdentity;
use crate::DocumentDigest;

/// The key of one decoded copy: the content, plus the declaration context
/// for syntaxes whose decoding depends on it (the RDF family). Equal keys
/// hold identical axioms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct DecodingKey {
    pub(super) content: DocumentDigest,
    pub(super) context: Option<ContextIdentity>,
}

impl DecodingKey {
    /// The key of `content` in `syntax`, read under `context`.
    pub(super) fn new(
        content: DocumentDigest,
        syntax: DocumentSyntax,
        context: ContextIdentity,
    ) -> Self {
        let sensitive = !matches!(
            syntax,
            DocumentSyntax::Functional | DocumentSyntax::OwlXml | DocumentSyntax::Manchester
        );
        Self {
            content,
            context: sensitive.then_some(context),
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
            ContextIdentity::of(vec![]),
            ContextIdentity::of(vec![content]),
        );
        let key = |syntax, context| DecodingKey::new(content, syntax, context);
        assert_eq!(
            key(DocumentSyntax::Functional, one),
            key(DocumentSyntax::Functional, two)
        );
        assert_eq!(
            key(DocumentSyntax::OwlXml, one),
            key(DocumentSyntax::OwlXml, two)
        );
        assert_ne!(
            key(DocumentSyntax::RdfXml, one),
            key(DocumentSyntax::RdfXml, two)
        );
        assert_ne!(
            key(DocumentSyntax::JsonLd, one),
            key(DocumentSyntax::JsonLd, two)
        );
    }
}
