//! The result of one scan.

use std::collections::HashMap;

use iri_rfc3987::Iri;
use owl_structural_model::ImportIri;

use super::{ProjectDiagnostic, RegisteredOntology};

/// Which ontology is in which file of a project, as one scan found it.
/// Looking something up reads no file.
#[derive(Debug, Default)]
pub struct ProjectScan {
    // bounded: one entry per ontology document of the project.
    ontologies: Vec<RegisteredOntology>,
    // bounded: at most two IRIs per ontology document of the project.
    declared: HashMap<Iri<String>, Vec<usize>>,
    // bounded: one entry per file or folder that could not be read.
    diagnostics: Vec<ProjectDiagnostic>,
}

impl ProjectScan {
    pub(super) fn new(
        mut ontologies: Vec<RegisteredOntology>,
        mut diagnostics: Vec<ProjectDiagnostic>,
    ) -> Self {
        diagnostics.sort_by(|a, b| a.path().cmp(&b.path()));
        ontologies.sort_unstable_by(|a, b| a.path().cmp(b.path()));
        let mut declared: HashMap<Iri<String>, Vec<usize>> = HashMap::new();
        for (position, ontology) in ontologies.iter().enumerate() {
            let (name, version) = (ontology.id().ontology_iri(), ontology.id().version_iri());
            for iri in name.into_iter().chain(version.filter(|_| version != name)) {
                declared.entry(iri.clone()).or_default().push(position);
            }
        }
        Self {
            ontologies,
            declared,
            diagnostics,
        }
    }

    /// Every ontology found, in the order of the paths.
    pub fn ontologies(&self) -> impl ExactSizeIterator<Item = &RegisteredOntology> {
        self.ontologies.iter()
    }

    /// Every document that declares `ontology` as its ontology IRI or its
    /// version IRI, in the order of the paths. None is chosen: several files
    /// may hold copies or versions of one ontology.
    pub fn candidates(
        &self,
        ontology: &ImportIri,
    ) -> impl ExactSizeIterator<Item = &RegisteredOntology> {
        self.declared
            .get(ontology.iri())
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|position| &self.ontologies[*position])
    }

    /// What could not be read, in the order of the paths.
    pub fn diagnostics(&self) -> impl ExactSizeIterator<Item = &ProjectDiagnostic> {
        self.diagnostics.iter()
    }
}
