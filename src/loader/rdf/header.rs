//! The ontology header of an RDF document graph.

use std::collections::HashSet;

use iri_rfc3987::Iri;
use owl_structural_model::{DocumentLocation, ImportIri, OntologyHeader, OntologyId};
use rdf_structural_model::{Subject, Term};

use super::graph::DocumentGraph;
use crate::LoaderError;

const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";
const OWL_IMPORTS: &str = "http://www.w3.org/2002/07/owl#imports";
const OWL_VERSION_IRI: &str = "http://www.w3.org/2002/07/owl#versionIRI";

/// The single `owl:Ontology` node of a document and what it declares.
pub(super) struct GraphHeader {
    subject: Subject,
    header: OntologyHeader,
}

impl GraphHeader {
    /// Find the ontology node, its version IRI and its imports.
    pub(super) fn read(
        graph: &DocumentGraph,
        location: &DocumentLocation,
    ) -> Result<Self, LoaderError> {
        // bounded: the ontology nodes of one document.
        let subjects: HashSet<&Subject> = graph
            .triples()
            .filter(|triple| {
                triple.predicate().as_str() == RDF_TYPE
                    && matches!(triple.object(), Term::Iri(kind) if kind.as_str() == OWL_ONTOLOGY)
            })
            .map(|triple| triple.subject())
            .collect();
        let mut subjects = subjects.into_iter();
        let (Some(subject), None) = (subjects.next(), subjects.next()) else {
            return Err(LoaderError::header(
                location,
                "the document must type exactly one node owl:Ontology",
            ));
        };
        let objects = |predicate: &'static str| {
            graph
                .triples()
                .filter(move |triple| {
                    triple.subject() == subject && triple.predicate().as_str() == predicate
                })
                .filter_map(|triple| match triple.object() {
                    Term::Iri(iri) => Some(iri.clone()),
                    _ => None,
                })
        };
        let version: Option<Iri<String>> = objects(OWL_VERSION_IRI).next();
        let id = match (subject, version) {
            (Subject::Iri(iri), Some(version)) => OntologyId::versioned(iri.clone(), version),
            (Subject::Iri(iri), None) => OntologyId::named(iri.clone()),
            _ => OntologyId::anonymous(),
        };
        // bounded: the document's import triples.
        let imports = objects(OWL_IMPORTS).map(ImportIri::new).collect();
        Ok(Self {
            subject: subject.clone(),
            header: OntologyHeader::new(id, imports),
        })
    }

    /// The ontology node, whose triples are header triples, not axioms.
    pub(super) fn subject(&self) -> &Subject {
        &self.subject
    }

    pub(super) fn header(&self) -> &OntologyHeader {
        &self.header
    }

    pub(super) fn into_header(self) -> OntologyHeader {
        self.header
    }
}
