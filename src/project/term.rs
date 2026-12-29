//! Finding the ontology of a term when no import names it.

use futures_core::Stream;
use futures_util::{StreamExt, stream};
use iri_rfc3987::Iri;
use owl_structural_model::EntityKinds;

use owl_structural_model::OntologyFormat;

use super::{ProjectScan, RegisteredOntology, term_namespace::TermNamespace};
use crate::{LoaderError, loader::LocalDocument};

impl RegisteredOntology {
    /// What this document declares `term` as: a class, an object property
    /// and so on, or several of them; empty if it does not declare it.
    ///
    /// Reads the document to its end and keeps nothing of it. To ask about
    /// many terms of one document, read all its declarations once with
    /// [`OntologyLoader::summarize`](owl_structural_model::OntologyLoader::summarize).
    ///
    /// # Errors
    ///
    /// Returns [`LoaderError`] when the document cannot be read.
    pub async fn declared_kinds(
        &self,
        formats: &impl OntologyFormat,
        term: &Iri<String>,
    ) -> Result<EntityKinds, LoaderError> {
        LocalDocument::new(formats, self.source())
            .declared_kinds(term)
            .await
    }
}

impl ProjectScan {
    /// The ontologies that `term` belongs to by its name: those whose IRI is
    /// the term's namespace, with its last character first
    /// (`https://example.org/shop#` before `https://example.org/shop` for
    /// `https://example.org/shop#Order`).
    ///
    /// Reads no file, so it does not know whether the ontology declares the
    /// term. It finds nothing where ontologies and their terms are named
    /// differently, as in the OBO ontologies: `…/obo/BFO_0000001` is defined
    /// by `…/obo/bfo.owl`. [`declaring_term`](Self::declaring_term) finds
    /// those.
    pub fn candidates_for_term(
        &self,
        term: &Iri<String>,
    ) -> impl Iterator<Item = &RegisteredOntology> {
        // bounded: the documents of two IRIs.
        let mut found: Vec<&RegisteredOntology> = Vec::new();
        for namespace in TermNamespace::of(term) {
            for ontology in self.candidates(&namespace) {
                if !found.contains(&ontology) {
                    found.push(ontology);
                }
            }
        }
        found.into_iter()
    }

    /// The ontologies that declare `term`, each with the kinds it declares.
    /// Those of [`candidates_for_term`](Self::candidates_for_term) come
    /// first, then the others in the order of their paths.
    ///
    /// This reads documents to their end, one each time the caller asks for
    /// the next result, and passes over those that do not declare the term.
    /// Reading the whole stream reads every ontology of the project once.
    /// A document that cannot be read is an error in the stream, which goes
    /// on after it. Documents the scan could not read are not part of it:
    /// see [`diagnostics`](Self::diagnostics).
    pub fn declaring_term<'a>(
        &'a self,
        formats: &'a impl OntologyFormat,
        term: &'a Iri<String>,
    ) -> impl Stream<Item = Result<(&'a RegisteredOntology, EntityKinds), LoaderError>> + Send + 'a
    {
        // bounded: the documents of two IRIs.
        let likely: Vec<_> = self.candidates_for_term(term).collect();
        let others: Vec<_> = self
            .ontologies()
            .chain(self.elsewhere())
            .filter(|it| !likely.contains(it))
            .collect();
        stream::iter(likely.into_iter().chain(others)).filter_map(move |ontology| async move {
            match ontology.declared_kinds(formats, term).await {
                Ok(kinds) if kinds.is_empty() => None,
                Ok(kinds) => Some(Ok((ontology, kinds))),
                Err(error) => Some(Err(error)),
            }
        })
    }
}
