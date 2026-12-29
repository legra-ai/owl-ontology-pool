//! Telling a file's ontology syntax from its name and first bytes.

use std::path::Path;

use owl_structural_model::{DocumentSource, DocumentSyntax};
use quick_xml::{
    NsReader,
    events::{BytesStart, Event},
    name::{Namespace, ResolveResult},
};
use tokio::io::AsyncReadExt;

use super::{FileLocation, LoaderError, regular_file::RegularFile};

/// How many leading bytes are inspected for XML and Functional documents.
const SNIFF_BYTES: u64 = 8192;
const OWL: &str = "http://www.w3.org/2002/07/owl#";
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";

/// A file's syntax, as far as its name and first bytes tell.
pub(crate) struct SyntaxSniffer;

impl SyntaxSniffer {
    const HTML: &str = "html";
    const HTM: &str = "htm";
    const XHTML: &str = "xhtml";

    /// Whether `path` is an HTML page by its name. A page is read only when
    /// somebody names it: most pages in a folder are documentation, so finding
    /// one says nothing about an ontology in it.
    pub(crate) fn is_page(path: &Path) -> bool {
        path.extension().is_some_and(|extension| {
            [Self::HTML, Self::HTM, Self::XHTML]
                .iter()
                .any(|page| extension.eq_ignore_ascii_case(page))
        })
    }

    /// The syntax of `path`, or `None` when it is not an ontology document
    /// this loader recognises.
    pub(super) async fn detect(path: &Path) -> Result<Option<DocumentSyntax>, LoaderError> {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase);
        Ok(match extension.as_deref() {
            Some("ofn" | "fss") => Some(DocumentSyntax::Functional),
            Some("owx") => Some(DocumentSyntax::OwlXml),
            Some("omn") => Some(DocumentSyntax::Manchester),
            Some("ttl") => Some(DocumentSyntax::Turtle),
            Some("nt") => Some(DocumentSyntax::NTriples),
            Some("jsonld") => Some(DocumentSyntax::JsonLd),
            Some("owj" | "owjl") => Some(DocumentSyntax::OwlJson),
            Some("n3") => Some(DocumentSyntax::N3),
            Some("obo") => Some(DocumentSyntax::Obo),
            Some(Self::HTML | Self::HTM | Self::XHTML) => Some(DocumentSyntax::Rdfa),
            Some("rdf" | "rdfs" | "owl" | "xml") => Self::sniff(path).await?,
            _ => None,
        })
    }

    /// The source for a local file, with its syntax detected.
    pub(crate) async fn source_of(path: &Path) -> Result<Option<DocumentSource>, LoaderError> {
        let Some(syntax) = Self::detect(path).await? else {
            return Ok(None);
        };
        let location = FileLocation::try_from_path(path)?.location()?;
        Ok(Some(DocumentSource::new(location, syntax)))
    }

    async fn sniff(path: &Path) -> Result<Option<DocumentSyntax>, LoaderError> {
        let file = RegularFile::open(path).await?;
        // bounded: the first `SNIFF_BYTES` of the file.
        let mut head = Vec::new();
        file.take(SNIFF_BYTES)
            .read_to_end(&mut head)
            .await
            .map_err(|error| LoaderError::io(path, error))?;
        Ok(Self::classify(&String::from_utf8_lossy(&head)))
    }

    fn classify(head: &str) -> Option<DocumentSyntax> {
        let trimmed = head.trim_start_matches('\u{feff}').trim_start();
        if trimmed.starts_with("Prefix(") || trimmed.starts_with("Ontology(") {
            return Some(DocumentSyntax::Functional);
        }
        if let Some(syntax) = Self::ontology_element(trimmed) {
            return Some(syntax);
        }
        if head.contains("rdf:RDF") || head.contains("22-rdf-syntax-ns#\"") && head.contains(":RDF")
        {
            return Some(DocumentSyntax::RdfXml);
        }
        if head.contains("<Ontology") || head.contains(":Ontology ") {
            return Some(DocumentSyntax::OwlXml);
        }
        None
    }

    /// The syntax of XML whose first element is `Ontology` in the namespace
    /// of OWL. Both XML formats can start with it: RDF/XML needs no `rdf:RDF`
    /// around a single node. Only there the element has an attribute in the
    /// namespace of RDF, such as `rdf:about`.
    fn ontology_element(head: &str) -> Option<DocumentSyntax> {
        let mut reader = NsReader::from_str(head);
        loop {
            match reader.read_event().ok()? {
                Event::Start(element) | Event::Empty(element) => {
                    let (namespace, name) = reader.resolver().resolve_element(element.name());
                    let is_ontology = name.as_ref() == "Ontology" && Self::is_in(&namespace, OWL);
                    return is_ontology.then(|| {
                        if Self::has_rdf_attribute(&reader, &element) {
                            DocumentSyntax::RdfXml
                        } else {
                            DocumentSyntax::OwlXml
                        }
                    });
                }
                Event::Eof => return None,
                _ => {}
            }
        }
    }

    fn has_rdf_attribute(reader: &NsReader<&[u8]>, element: &BytesStart<'_>) -> bool {
        element.attributes().flatten().any(|attribute| {
            let (namespace, _) = reader.resolver().resolve_attribute(attribute.key);
            Self::is_in(&namespace, RDF)
        })
    }

    fn is_in(found: &ResolveResult<'_>, namespace: &str) -> bool {
        matches!(found, ResolveResult::Bound(Namespace(name)) if *name == namespace)
    }
}

#[cfg(test)]
mod tests {
    use owl_structural_model::DocumentSyntax;

    use super::SyntaxSniffer;

    #[test]
    fn classifies_leading_bytes() {
        assert_eq!(
            SyntaxSniffer::classify("<?xml version=\"1.0\"?>\n<rdf:RDF xmlns:rdf=\"..\">"),
            Some(DocumentSyntax::RdfXml)
        );
        assert_eq!(
            SyntaxSniffer::classify(
                "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\">"
            ),
            Some(DocumentSyntax::OwlXml)
        );
        assert_eq!(
            SyntaxSniffer::classify("Prefix(:=<http://example.org/>)"),
            Some(DocumentSyntax::Functional)
        );
        assert_eq!(SyntaxSniffer::classify("<catalog/>"), None);
    }

    /// Both XML formats can start with `Ontology` in the namespace of OWL.
    #[test]
    fn an_ontology_element_with_an_rdf_attribute_is_rdf_xml() {
        let owl = "http://www.w3.org/2002/07/owl#";
        let rdf = "xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"";
        for (start, syntax) in [
            (
                format!("<owl:Ontology {rdf} xmlns:owl=\"{owl}\" rdf:about=\"urn:o\"/>"),
                DocumentSyntax::RdfXml,
            ),
            (
                format!("<!-- <a> -->\n<Ontology\n rdf:about='urn:o' xmlns='{owl}' {rdf}>"),
                DocumentSyntax::RdfXml,
            ),
            // The OWL API declares the prefix of RDF in OWL/XML too.
            (
                format!("<Ontology xmlns=\"{owl}\" {rdf} ontologyIRI=\"urn:o\">"),
                DocumentSyntax::OwlXml,
            ),
            (
                format!("<o:Ontology xmlns:o=\"{owl}\" ontologyIRI=\"urn:o\">"),
                DocumentSyntax::OwlXml,
            ),
        ] {
            assert_eq!(SyntaxSniffer::classify(&start), Some(syntax), "{start}");
        }
    }
}
