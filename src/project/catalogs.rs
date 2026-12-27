//! What the Protégé catalogs of a project say.

use std::{
    cmp::Reverse,
    collections::HashMap,
    path::{Path, PathBuf},
};

use iri_rfc3987::Iri;
use owl_structural_model::ImportIri;

/// One catalog of the project: the folder it is in and the files it names.
#[derive(Debug)]
pub(super) struct ProjectCatalog {
    folder: PathBuf,
    // bounded: one entry per existing file the catalog maps an IRI to.
    files: HashMap<Iri<String>, PathBuf>,
}

impl ProjectCatalog {
    /// The name Protégé gives its catalogs.
    const NAME: &str = "catalog-v001.xml";

    pub(super) fn new(catalog: &Path) -> Self {
        Self {
            folder: catalog.parent().unwrap_or(catalog).to_path_buf(),
            files: HashMap::new(),
        }
    }

    /// Whether `path` is a Protégé catalog.
    pub(super) fn is_catalog(path: &Path) -> bool {
        path.file_name().is_some_and(|name| name == Self::NAME)
    }

    pub(super) fn map(&mut self, ontology: ImportIri, file: PathBuf) {
        self.files.insert(ontology.iri().clone(), file);
    }

    fn file(&self, ontology: &ImportIri) -> Option<&Path> {
        self.files.get(ontology.iri()).map(PathBuf::as_path)
    }
}

/// The catalogs of a project, the deepest folder first.
#[derive(Debug, Default)]
pub(super) struct ProjectCatalogs(
    // bounded: one per catalog file of the project.
    Vec<ProjectCatalog>,
);

impl ProjectCatalogs {
    pub(super) fn new(mut catalogs: Vec<ProjectCatalog>) -> Self {
        catalogs
            .sort_by_cached_key(|it| (Reverse(it.folder.components().count()), it.folder.clone()));
        Self(catalogs)
    }

    /// The files the catalogs map `ontology` to, in the order of the paths.
    pub(super) fn files(&self, ontology: &ImportIri) -> Vec<&Path> {
        // bounded: at most one per catalog of the project.
        let mut files: Vec<_> = self.0.iter().filter_map(|it| it.file(ontology)).collect();
        files.sort_unstable();
        files.dedup();
        files
    }

    /// Which of `candidates`, several files of one ontology, a catalog names.
    ///
    /// Only a catalog whose folder holds all of them may decide, the deepest
    /// first. Protégé writes a catalog into every folder it opens a file
    /// from, and that catalog names the copy next to it: the one in an
    /// archive folder must not choose the archived copy for the project.
    pub(super) fn decide<'a>(
        &self,
        ontology: &ImportIri,
        candidates: &[&'a Path],
    ) -> Option<&'a Path> {
        self.0
            .iter()
            .filter(|catalog| candidates.iter().all(|it| it.starts_with(&catalog.folder)))
            .filter_map(|catalog| catalog.file(ontology))
            .find_map(|named| candidates.iter().find(|it| **it == named).copied())
    }
}
