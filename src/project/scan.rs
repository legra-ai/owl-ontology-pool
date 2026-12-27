//! The result of one scan.

use std::{collections::HashMap, path::Path};

use iri_rfc3987::Iri;
use owl_structural_model::ImportIri;

use super::{ProjectDiagnostic, RegisteredOntology, catalogs::ProjectCatalogs};

/// Which ontology is in which file of a project, as one scan found it.
/// Looking something up reads no file.
#[derive(Debug, Default)]
pub struct ProjectScan {
    // bounded: one entry per ontology document of the project.
    ontologies: Vec<RegisteredOntology>,
    // bounded: at most two IRIs per ontology document of the project.
    declared: HashMap<Iri<String>, Vec<usize>>,
    // bounded: one entry per file the scan did not take that a catalog
    // names.
    elsewhere: Vec<RegisteredOntology>,
    catalogs: ProjectCatalogs,
    // bounded: one entry per file or folder that could not be read and per
    // catalog entry without a file.
    diagnostics: Vec<ProjectDiagnostic>,
}

impl ProjectScan {
    pub(super) fn new(
        mut ontologies: Vec<RegisteredOntology>,
        mut elsewhere: Vec<RegisteredOntology>,
        catalogs: ProjectCatalogs,
        mut diagnostics: Vec<ProjectDiagnostic>,
    ) -> Self {
        diagnostics.sort_by(|a, b| a.path().cmp(&b.path()));
        ontologies.sort_unstable_by(|a, b| a.path().cmp(b.path()));
        elsewhere.sort_unstable_by(|a, b| a.path().cmp(b.path()));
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
            elsewhere,
            catalogs,
            diagnostics,
        }
    }

    /// Every ontology found in the project, in the order of the paths.
    pub fn ontologies(&self) -> impl ExactSizeIterator<Item = &RegisteredOntology> {
        self.ontologies.iter()
    }

    /// The ontologies its catalogs name in files the scan did not take, such
    /// as files outside the project or in ignored folders, in the order of
    /// the paths.
    pub fn elsewhere(&self) -> impl ExactSizeIterator<Item = &RegisteredOntology> {
        self.elsewhere.iter()
    }

    /// Every document of the project that declares `ontology` as its
    /// ontology IRI or its version IRI, in the order of the paths. If there
    /// is none, the documents the project's catalogs name for it. None is
    /// chosen: several files may hold copies or versions of one ontology.
    pub fn candidates(
        &self,
        ontology: &ImportIri,
    ) -> impl ExactSizeIterator<Item = &RegisteredOntology> {
        let mut candidates = self.declaring(ontology);
        if candidates.is_empty() {
            candidates = self.catalogued(ontology);
        }
        candidates.into_iter()
    }

    /// The one document for `ontology`: the only candidate or, among
    /// several, the one a catalog names. Only a catalog whose folder holds
    /// all candidates counts, the deepest first. None if there is no
    /// candidate, or several and no such catalog.
    #[must_use]
    pub fn choice(&self, ontology: &ImportIri) -> Option<&RegisteredOntology> {
        // bounded: the documents of one ontology IRI.
        let candidates: Vec<_> = self.candidates(ontology).collect();
        if let [only] = candidates.as_slice() {
            return Some(only);
        }
        let paths: Vec<_> = candidates.iter().map(|it| it.path()).collect();
        let chosen = self.catalogs.decide(ontology, &paths)?;
        candidates.into_iter().find(|it| it.path() == chosen)
    }

    /// The documents of the project that declare `ontology`.
    pub(crate) fn declaring(&self, ontology: &ImportIri) -> Vec<&RegisteredOntology> {
        self.declared
            .get(ontology.iri())
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|position| &self.ontologies[*position])
            .collect()
    }

    /// The documents the catalogs name for `ontology`, whatever IRI these
    /// declare.
    pub(crate) fn catalogued(&self, ontology: &ImportIri) -> Vec<&RegisteredOntology> {
        self.catalogs
            .files(ontology)
            .into_iter()
            .filter_map(|file| self.at(file))
            .collect()
    }

    fn at(&self, path: &Path) -> Option<&RegisteredOntology> {
        [&self.ontologies, &self.elsewhere]
            .into_iter()
            .find_map(|known| {
                let found = known.binary_search_by(|it| it.path().cmp(path));
                found.ok().map(|position| &known[position])
            })
    }

    /// What could not be read, in the order of the paths.
    pub fn diagnostics(&self) -> impl ExactSizeIterator<Item = &ProjectDiagnostic> {
        self.diagnostics.iter()
    }
}
