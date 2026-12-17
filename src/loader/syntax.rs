//! Telling a file's ontology syntax from its name and first bytes.

use std::path::Path;

use owl_structural_model::DocumentSyntax;
use tokio::io::AsyncReadExt;

use super::LoaderError;

/// How many leading bytes are inspected for XML and Functional documents.
const SNIFF_BYTES: u64 = 8192;

/// A file's syntax, as far as its name and first bytes tell.
pub(super) struct SyntaxSniffer;

impl SyntaxSniffer {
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
            Some("rdf" | "rdfs" | "owl" | "xml") => Self::sniff(path).await?,
            _ => None,
        })
    }

    async fn sniff(path: &Path) -> Result<Option<DocumentSyntax>, LoaderError> {
        let file = tokio::fs::File::open(path)
            .await
            .map_err(|error| LoaderError::io(path, error))?;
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
        if head.contains("rdf:RDF") || head.contains("22-rdf-syntax-ns#\"") && head.contains(":RDF")
        {
            return Some(DocumentSyntax::RdfXml);
        }
        if head.contains("<Ontology") || head.contains(":Ontology ") {
            return Some(DocumentSyntax::OwlXml);
        }
        None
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
}
