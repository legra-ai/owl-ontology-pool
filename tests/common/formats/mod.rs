//! Formats for the codecs, to copy: one file for each kind.
//!
//! `functional`, `owl_xml`, `owl_json` and `manchester` have a codec that gives
//! axioms; `manchester` reads the document twice. `rdf` has the
//! codecs that give triples; `owl-rdf-mapping` makes axioms of those.

mod functional;
mod manchester;
mod owl_json;
mod owl_xml;
mod rdf;

pub use functional::FunctionalFormat;
pub use manchester::ManchesterFormat;
pub use owl_json::OwlJsonFormat;
pub use owl_xml::OwlXmlFormat;
pub use rdf::{JsonLdSource, RdfFormat, RdfXmlSource, TurtleSource};

/// Every format of these tests as one.
pub type Formats = (
    FunctionalFormat,
    OwlXmlFormat,
    OwlJsonFormat,
    ManchesterFormat,
    RdfFormat<RdfXmlSource>,
    RdfFormat<TurtleSource>,
    RdfFormat<JsonLdSource>,
);

pub fn formats() -> Formats {
    Formats::default()
}
