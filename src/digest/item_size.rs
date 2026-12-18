//! The approximate memory of a decoded body.
//!
//! The pool budgets memory by the size of a canonical CBOR encoding of each
//! item (an ontology annotation or an axiom) plus its shallow size: a deterministic, allocator-independent
//! measure that grows with the content.

use std::io;

use owl_structural_model::{Annotation, DocumentItem};

use crate::pool::ApproxBytes;

/// Measures the items of one document as they are decoded.
#[derive(Debug, Default)]
pub(crate) struct ItemSizer {
    sink: CountingSink,
    items: u64,
    annotations: u64,
}

impl ItemSizer {
    /// Add the next item.
    pub(crate) fn absorb(&mut self, item: &DocumentItem) {
        self.items += 1;
        // The sink never fails and the model's derived `Serialize` reports
        // no custom errors, so encoding an in-memory value cannot fail.
        let encoded = match item {
            DocumentItem::OntologyAnnotation(annotation) => {
                self.annotations += 1;
                ciborium::into_writer(annotation, &mut self.sink)
            }
            DocumentItem::Axiom(axiom) => ciborium::into_writer(axiom, &mut self.sink),
        };
        encoded.expect("CBOR encoding of an in-memory OWL value into a counter cannot fail");
    }

    /// The approximate in-memory size of the items absorbed so far: every
    /// item's shallow size, the boxed value of each ontology annotation,
    /// and the encoded size of their content.
    pub(crate) fn bytes(&self) -> ApproxBytes {
        let shallow = self
            .items
            .saturating_mul(std::mem::size_of::<DocumentItem>() as u64);
        let boxed = self
            .annotations
            .saturating_mul(std::mem::size_of::<Annotation>() as u64);
        ApproxBytes::new(shallow.saturating_add(boxed).saturating_add(self.sink.0))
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
    use owl_structural_model::{
        Annotation, AnnotationValue, Axiom, AxiomAnnotations, DocumentItem, Entity,
    };

    use super::ItemSizer;

    fn iri(suffix: &str) -> Iri<String> {
        Iri::parse_owned(format!("http://example.org/{suffix}")).unwrap()
    }

    fn annotation(suffix: &str) -> Annotation {
        Annotation::new(iri("note"), AnnotationValue::Iri(iri(suffix)))
    }

    #[test]
    fn size_grows_with_axioms() {
        let empty = ItemSizer::default().bytes();
        let mut sizer = ItemSizer::default();
        sizer.absorb(&Axiom::declaration(Entity::class(iri("A"))).into());
        assert!(sizer.bytes() > empty);
    }

    #[test]
    fn ontology_annotations_and_their_nested_annotations_are_counted() {
        let mut plain = ItemSizer::default();
        plain.absorb(&DocumentItem::from(annotation("a")));
        assert!(plain.bytes() > ItemSizer::default().bytes());
        let mut nested = ItemSizer::default();
        nested.absorb(&DocumentItem::from(
            annotation("a").with_annotations(AxiomAnnotations::new(vec![annotation("b")])),
        ));
        assert!(nested.bytes() > plain.bytes());
    }
}
