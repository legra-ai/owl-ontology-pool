//! The approximate memory of decoded axioms.
//!
//! The pool budgets memory by the size of a canonical CBOR encoding of each
//! axiom plus its shallow size: a deterministic, allocator-independent
//! measure that grows with the content.

use std::io;

use owl_structural_model::Axiom;

use crate::pool::ApproxBytes;

/// Measures the axioms of one document as they are decoded.
#[derive(Debug, Default)]
pub(crate) struct AxiomSizer {
    sink: CountingSink,
    axioms: u64,
}

impl AxiomSizer {
    /// Add the next axiom.
    pub(crate) fn absorb(&mut self, axiom: &Axiom) {
        self.axioms += 1;
        // The sink never fails and the model's derived `Serialize` reports
        // no custom errors, so encoding an in-memory value cannot fail.
        ciborium::into_writer(axiom, &mut self.sink)
            .expect("CBOR encoding of an in-memory OWL value into a counter cannot fail");
    }

    /// The approximate in-memory size of the axioms absorbed so far.
    pub(crate) fn bytes(&self) -> ApproxBytes {
        let shallow = self
            .axioms
            .saturating_mul(std::mem::size_of::<Axiom>() as u64);
        ApproxBytes::new(shallow.saturating_add(self.sink.0))
    }
}

/// Counts encoded bytes and discards them.
#[derive(Debug, Default)]
struct CountingSink(u64);

impl io::Write for CountingSink {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0 = self.0.saturating_add(buffer.len() as u64);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use iri_rfc3987::Iri;
    use owl_structural_model::{Axiom, Entity};

    use super::AxiomSizer;

    #[test]
    fn size_grows_with_axioms() {
        let empty = AxiomSizer::default().bytes();
        let mut sizer = AxiomSizer::default();
        sizer.absorb(&Axiom::declaration(Entity::class(
            Iri::parse_owned("http://example.org/A".to_owned()).unwrap(),
        )));
        assert!(sizer.bytes() > empty);
    }
}
