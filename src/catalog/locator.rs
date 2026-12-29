//! A catalog as a place to look for ontologies.

use owl_structural_model::{DocumentSource, ImportIri};

use super::XmlCatalog;
use crate::{LoaderError, OntologyCandidate, OntologyLocator, loader::SyntaxSniffer};

impl XmlCatalog {
    /// The document `ontology` is mapped to.
    pub(crate) async fn source(
        &self,
        ontology: &ImportIri,
    ) -> Result<Option<DocumentSource>, LoaderError> {
        let Some(path) = self.resolve(ontology) else {
            return Ok(None);
        };
        match SyntaxSniffer::source_of(path).await? {
            Some(source) => Ok(Some(source)),
            None => Err(LoaderError::UnknownSyntax(path.to_path_buf())),
        }
    }
}

/// Finds the one file [`resolve`](XmlCatalog::resolve) gives. Its version is
/// not known, because the file is not read for it.
impl OntologyLocator for XmlCatalog {
    type Error = LoaderError;

    async fn candidates(
        &self,
        ontology: &ImportIri,
    ) -> Result<Vec<OntologyCandidate>, LoaderError> {
        let source = self.source(ontology).await?;
        Ok(source.map(OntologyCandidate::new).into_iter().collect())
    }
}
