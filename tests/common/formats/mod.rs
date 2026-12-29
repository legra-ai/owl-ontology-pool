//! The formats of these tests: those of the codecs, and one to copy for a
//! codec that has none.

mod owl_xml;

pub use owl_functional_codec::FunctionalFormat;
use owl_json_codec::OwlJsonFormat;
use owl_manchester_codec::ManchesterFormat;
pub use owl_rdf_mapping::RdfFormat;
pub use owl_xml::OwlXmlFormat;
use rdf_jsonld_codec::JsonLdFormat;
use rdf_line_codec::NTriplesFormat;
pub use rdf_turtle_codec::TurtleFormat;
use rdf_xml_codec::RdfXmlFormat;

/// Every format of these tests as one.
pub type Formats = (
    FunctionalFormat,
    OwlXmlFormat,
    OwlJsonFormat,
    ManchesterFormat,
    RdfFormat<RdfXmlFormat>,
    RdfFormat<TurtleFormat>,
    RdfFormat<NTriplesFormat>,
    RdfFormat<JsonLdFormat>,
);

pub fn formats() -> Formats {
    Formats::default()
}
