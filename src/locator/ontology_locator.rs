//! [`OntologyLocator`]: which documents hold an ontology.

use std::{error::Error, future::Future};

use owl_structural_model::ImportIri;

use super::OntologyCandidate;

/// A place that knows where ontologies are.
///
/// With the feature `local-files`, `ProjectOntologies` and `XmlCatalog` are
/// such places, and `LocalLoaderBuilder::locator` adds one of your own.
///
/// ```
/// use std::{collections::HashMap, convert::Infallible};
///
/// use owl_ontology_pool::{OntologyCandidate, OntologyLocator};
/// use owl_structural_model::{DocumentSource, ImportIri};
///
/// struct Table(HashMap<ImportIri, DocumentSource>);
///
/// impl OntologyLocator for Table {
///     type Error = Infallible;
///
///     async fn candidates(
///         &self,
///         ontology: &ImportIri,
///     ) -> Result<Vec<OntologyCandidate>, Infallible> {
///         let source = self.0.get(ontology).cloned();
///         Ok(source.map(OntologyCandidate::new).into_iter().collect())
///     }
/// }
/// ```
///
/// A locator says where a document is; it does not read it. The loader that
/// asks must be able to read what it is given: a locator for documents kept
/// elsewhere either names the file of a copy it holds, or comes with an
/// [`OntologyLoader`](owl_structural_model::OntologyLoader) of its own.
pub trait OntologyLocator: Send + Sync {
    /// Why the place could not be searched.
    type Error: Error + Send + Sync + 'static;

    /// The documents of `ontology`, which is an ontology IRI or a version
    /// IRI, in an order that does not change between calls. Empty if this
    /// place does not know it.
    ///
    /// The list holds the documents of one IRI, not the result of a search,
    /// so it is small enough to be handed over whole. A place that keeps many
    /// versions of an ontology decides itself which of them it offers for
    /// the ontology IRI.
    ///
    /// # Errors
    ///
    /// When the place could not be searched, completely or at all. That is
    /// never reported as an empty list: the caller would take a missing
    /// answer for the answer that there is no such ontology.
    fn candidates(
        &self,
        ontology: &ImportIri,
    ) -> impl Future<Output = Result<Vec<OntologyCandidate>, Self::Error>> + Send;
}
