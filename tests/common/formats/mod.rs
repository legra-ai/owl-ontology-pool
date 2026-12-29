//! Formats for the codecs, to copy: one file for each kind.
//!
//! `functional` and `owl_xml` have a codec that gives axioms. `rdf` has the
//! codecs that give triples; `owl-rdf-mapping` makes axioms of those.

mod functional;
mod owl_xml;
mod rdf;

pub use functional::FunctionalFormat;
pub use owl_xml::OwlXmlFormat;
pub use rdf::{JsonLdSource, RdfFormat, RdfXmlSource, TurtleSource};

/// Every format of these tests as one.
pub type Formats = (
    FunctionalFormat,
    OwlXmlFormat,
    RdfFormat<RdfXmlSource>,
    RdfFormat<TurtleSource>,
    RdfFormat<JsonLdSource>,
);

pub fn formats() -> Formats {
    Formats::default()
}
