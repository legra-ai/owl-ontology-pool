//! The pool's content identity: a BLAKE3-256 digest.

use std::fmt;

/// The BLAKE3-256 digest that identifies one byte document's content: the
/// content identity of [`InProcessPool`](crate::InProcessPool).
///
/// It is derived from the loader's source fingerprint and the document
/// syntax (`DocumentDigest::of_source`, with the `byte-digest` feature),
/// before anything is decoded. Without that feature it is a plain 32-byte
/// value: a loader that computes its own digest names it as its
/// fingerprint. Equal
/// digests mean identical bytes in the same syntax, so identical axioms
/// under the same declaration context. The order of digests is the byte order of the hash: total, and the same on
/// every machine.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DocumentDigest([u8; 32]);

impl DocumentDigest {
    /// Wrap the 32 bytes of a BLAKE3-256 hash.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The 32 hash bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The first eight hex digits, for compact reports.
    #[must_use]
    pub fn short(&self) -> String {
        self.to_string()[..8].to_owned()
    }
}

#[cfg(feature = "byte-digest")]
impl From<blake3::Hash> for DocumentDigest {
    fn from(hash: blake3::Hash) -> Self {
        Self(*hash.as_bytes())
    }
}

impl fmt::Display for DocumentDigest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}

impl fmt::Debug for DocumentDigest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "DocumentDigest({self})")
    }
}

#[cfg(test)]
mod tests {
    use super::DocumentDigest;

    #[test]
    fn displays_lowercase_hex_and_orders_by_bytes() {
        let low = DocumentDigest::from_bytes([0; 32]);
        let mut bytes = [0; 32];
        bytes[0] = 0xab;
        let high = DocumentDigest::from_bytes(bytes);
        assert!(low < high);
        assert_eq!(high.short(), "ab000000");
        assert_eq!(low.to_string().len(), 64);
    }
}
