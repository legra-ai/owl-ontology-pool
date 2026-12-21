//! Deriving the pool's content identity from a source fingerprint.

use owl_structural_model::{DocumentSource, DocumentSyntax, FromFingerprint, SourceFingerprint};

use super::DocumentDigest;

const DOMAIN: &[u8] = b"owl-ontology-pool/content-identity/v2\0";

impl DocumentDigest {
    /// The identity of the document `fingerprint` describes, read as
    /// `source`'s syntax.
    ///
    /// Every local codec decodes deterministically: anonymous individuals
    /// are scoped by the document's location, never labelled per load. So
    /// a byte digest and the syntax determine the axioms (under one
    /// declaration context), and equal identities from different locations
    /// share memory. A validator determines the bytes only at its location,
    /// so the location is part of the identity and nothing is shared across
    /// locations.
    #[must_use]
    pub fn of_source(fingerprint: &SourceFingerprint, source: &DocumentSource) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(DOMAIN);
        hasher.update(&[Self::syntax_tag(source.syntax())]);
        match fingerprint {
            SourceFingerprint::Digest(digest) => {
                hasher.update(b"digest\0");
                Self::framed(&mut hasher, format!("{:?}", digest.algorithm()).as_bytes());
                hasher.update(digest.bytes());
            }
            SourceFingerprint::Validator(validator) => {
                hasher.update(b"validator\0");
                Self::framed(&mut hasher, source.location().iri().as_str().as_bytes());
                Self::framed(&mut hasher, validator.as_bytes());
            }
            // A future kind is treated like a validator: valid only at its
            // location.
            other => {
                hasher.update(b"other\0");
                Self::framed(&mut hasher, source.location().iri().as_str().as_bytes());
                Self::framed(&mut hasher, format!("{other:?}").as_bytes());
            }
        }
        Self::from(hasher.finalize())
    }

    fn framed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }

    fn syntax_tag(syntax: DocumentSyntax) -> u8 {
        match syntax {
            DocumentSyntax::Functional => 1,
            DocumentSyntax::OwlXml => 2,
            DocumentSyntax::Manchester => 3,
            DocumentSyntax::RdfXml => 4,
            DocumentSyntax::Turtle => 5,
            DocumentSyntax::NTriples => 6,
            DocumentSyntax::JsonLd => 7,
            DocumentSyntax::StoredGraph => 8,
            _ => u8::MAX,
        }
    }
}

/// A [`ContentPool`](crate::ContentPool) keyed by [`DocumentDigest`] serves
/// every loader of byte documents: its identity is derived from their
/// stock fingerprint.
impl FromFingerprint<SourceFingerprint> for DocumentDigest {
    fn from_fingerprint(fingerprint: &SourceFingerprint, source: &DocumentSource) -> Self {
        Self::of_source(fingerprint, source)
    }
}

#[cfg(test)]
mod tests {
    use iri_rfc3987::Iri;
    use owl_structural_model::{
        ByteDigest, DigestAlgorithm, DocumentLocation, DocumentSource, DocumentSyntax,
        SourceFingerprint, SourceValidator,
    };

    use crate::DocumentDigest;

    fn source(path: &str, syntax: DocumentSyntax) -> DocumentSource {
        let iri = Iri::parse_owned(format!("file:///{path}")).unwrap();
        DocumentSource::new(DocumentLocation::new(iri), syntax)
    }

    #[test]
    fn digests_share_across_locations_and_validators_do_not() {
        let digest = SourceFingerprint::from(ByteDigest::new(DigestAlgorithm::Blake3, [1; 32]));
        let a = source("a.ofn", DocumentSyntax::Functional);
        let b = source("b.ofn", DocumentSyntax::Functional);
        assert_eq!(
            DocumentDigest::of_source(&digest, &a),
            DocumentDigest::of_source(&digest, &b)
        );
        assert_ne!(
            DocumentDigest::of_source(&digest, &a),
            DocumentDigest::of_source(&digest, &source("a.ofn", DocumentSyntax::Turtle))
        );
        let validator = SourceFingerprint::from(SourceValidator::new(b"etag".to_vec()));
        assert_ne!(
            DocumentDigest::of_source(&validator, &a),
            DocumentDigest::of_source(&validator, &b)
        );
    }
}
