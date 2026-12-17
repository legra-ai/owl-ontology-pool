//! Canonical hashing of a decoded document.
//!
//! [`OntologyLoader`](owl_structural_model::OntologyLoader) hands the pool a
//! header and a stream of decoded axioms, never the document's bytes, so the
//! pool can only hash what it receives. The digest covers a canonical CBOR
//! encoding (serde field order, no maps with unordered keys) of the declared
//! ontology identity, each import in document order and each axiom in stream
//! order, under a versioned domain separator. Re-decoding unchanged bytes
//! with the same loader therefore reproduces the digest, and any change to
//! the decoded content changes it.

use std::io;

use owl_structural_model::{Axiom, OntologyHeader};

use super::DocumentDigest;
use crate::pool::ApproxBytes;

const DOMAIN: &[u8] = b"owl-ontology-pool/document-digest/v1\0";

/// Feeds a document's decoded content into BLAKE3 and measures its size.
pub(crate) struct ContentHasher {
    sink: CountingHasher,
    axioms: u64,
}

impl ContentHasher {
    /// Start hashing a document with its header.
    pub(crate) fn new(header: &OntologyHeader) -> Self {
        let mut hasher = Self {
            sink: CountingHasher::default(),
            axioms: 0,
        };
        hasher.sink.hasher.update(DOMAIN);
        hasher.encode(header.id());
        for import in header.imports() {
            hasher.encode(import.iri().as_str());
        }
        hasher.encode(&"axioms");
        hasher
    }

    /// Add the next axiom in stream order.
    pub(crate) fn absorb(&mut self, axiom: &Axiom) {
        self.axioms += 1;
        self.encode(axiom);
    }

    /// The digest and the approximate in-memory size of the decoded axioms.
    pub(crate) fn finish(self) -> (DocumentDigest, ApproxBytes) {
        let digest = DocumentDigest::from(self.sink.hasher.finalize());
        let shallow = self
            .axioms
            .saturating_mul(std::mem::size_of::<Axiom>() as u64);
        (
            digest,
            ApproxBytes::new(shallow.saturating_add(self.sink.bytes)),
        )
    }

    fn encode<T: serde::Serialize + ?Sized>(&mut self, value: &T) {
        // The sink never fails and the model's derived `Serialize` reports no
        // custom errors, so encoding an in-memory value cannot fail.
        ciborium::into_writer(value, &mut self.sink)
            .expect("CBOR encoding of an in-memory OWL value into a hasher cannot fail");
    }
}

/// A BLAKE3 hasher that also counts the encoded bytes.
#[derive(Default)]
struct CountingHasher {
    hasher: blake3::Hasher,
    bytes: u64,
}

impl io::Write for CountingHasher {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.hasher.update(buffer);
        self.bytes = self.bytes.saturating_add(buffer.len() as u64);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use iri_rfc3987::Iri;
    use owl_structural_model::{Axiom, Entity, OntologyHeader, OntologyId};

    use super::ContentHasher;

    fn header(iri: &str) -> OntologyHeader {
        OntologyHeader::new(
            OntologyId::named(Iri::parse_owned(iri.to_owned()).unwrap()),
            Vec::new(),
        )
    }

    fn declaration(iri: &str) -> Axiom {
        Axiom::declaration(Entity::class(Iri::parse_owned(iri.to_owned()).unwrap()))
    }

    fn digest(header_iri: &str, axioms: &[Axiom]) -> super::DocumentDigest {
        let mut hasher = ContentHasher::new(&header(header_iri));
        axioms.iter().for_each(|axiom| hasher.absorb(axiom));
        hasher.finish().0
    }

    #[test]
    fn equal_content_hashes_equal_and_any_change_differs() {
        let a = declaration("http://example.org/A");
        let b = declaration("http://example.org/B");
        let base = digest("http://example.org/o", &[a.clone(), b.clone()]);
        assert_eq!(
            base,
            digest("http://example.org/o", &[a.clone(), b.clone()])
        );
        assert_ne!(
            base,
            digest("http://example.org/o", &[b.clone(), a.clone()])
        );
        assert_ne!(base, digest("http://example.org/p", &[a.clone(), b]));
        assert_ne!(base, digest("http://example.org/o", &[a]));
    }

    #[test]
    fn size_grows_with_axioms() {
        let mut hasher = ContentHasher::new(&header("http://example.org/o"));
        let empty = ContentHasher::new(&header("http://example.org/o"))
            .finish()
            .1;
        hasher.absorb(&declaration("http://example.org/A"));
        assert!(hasher.finish().1 > empty);
    }
}
