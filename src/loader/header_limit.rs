//! How far a file is read while its ontology header is looked for.

use std::fmt;

/// The most bytes a scan reads of one file to find its ontology header.
///
/// A file without a header, such as RDF data, would otherwise be read to its
/// end, however large it is. The default is 16 MiB. That is far more than a
/// header takes (the largest one in FIBO ends after 33 KB), so it leaves
/// room for documents that state other things first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeaderLimit(u64);

impl HeaderLimit {
    /// So many bytes.
    #[must_use]
    pub const fn bytes(bytes: u64) -> Self {
        Self(bytes)
    }

    /// So many mebibytes.
    #[must_use]
    pub const fn mebibytes(mebibytes: u64) -> Self {
        Self(mebibytes.saturating_mul(1024 * 1024))
    }

    /// The number of bytes.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl Default for HeaderLimit {
    fn default() -> Self {
        Self::mebibytes(16)
    }
}

impl fmt::Display for HeaderLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} bytes", self.0)
    }
}
