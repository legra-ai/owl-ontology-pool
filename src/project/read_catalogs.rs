//! Reading the catalogs of a project and the files they add to it.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use iri_rfc3987::Iri;
use owl_structural_model::ImportIri;

use owl_structural_model::OntologyFormat;

use super::{
    ProjectDiagnostic, RegisteredOntology,
    catalogs::{ProjectCatalog, ProjectCatalogs},
    scanner::Scanner,
};
use crate::{
    FileLocation, HeaderLimit, LoaderError, XmlCatalog,
    catalog::{CatalogEntry, CatalogFiles},
};

/// Reads the catalogs a scan has found.
pub(super) struct CatalogReader<'a, F> {
    formats: &'a F,
    // bounded: one path per ontology document of the project.
    known: HashSet<&'a Path>,
    /// The files looked at so far, and whether each holds an ontology.
    // bounded: one entry per file elsewhere that a catalog names.
    looked_at: HashMap<PathBuf, Found>,
    // bounded: one entry per file elsewhere that a catalog names.
    elsewhere: Vec<RegisteredOntology>,
    diagnostics: &'a mut Vec<ProjectDiagnostic>,
    limit: HeaderLimit,
}

/// What is at a path a catalog names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    Ontology,
    Unreadable,
    Nothing,
}

impl<'a, F: OntologyFormat> CatalogReader<'a, F> {
    pub(super) fn new(
        formats: &'a F,
        ontologies: &'a [RegisteredOntology],
        diagnostics: &'a mut Vec<ProjectDiagnostic>,
        limit: HeaderLimit,
    ) -> Self {
        // A file of the project that could not be read is not read again.
        let looked_at = diagnostics
            .iter()
            .filter_map(|it| match it {
                ProjectDiagnostic::Document { path, .. }
                | ProjectDiagnostic::HeaderBeyondLimit { path, .. } => {
                    Some((path.to_path_buf(), Found::Unreadable))
                }
                _ => None,
            })
            .collect();
        Self {
            formats,
            known: ontologies.iter().map(RegisteredOntology::path).collect(),
            looked_at,
            elsewhere: Vec::new(),
            diagnostics,
            limit,
        }
    }

    /// What `catalogs` say, and the ontologies elsewhere that they name.
    pub(super) async fn read(
        mut self,
        catalogs: &[PathBuf],
    ) -> (ProjectCatalogs, Vec<RegisteredOntology>) {
        // bounded: one per catalog file of the project.
        let mut read = Vec::new();
        let mut files = CatalogFiles::default();
        for path in catalogs {
            let mut catalog = ProjectCatalog::new(path);
            let entries = XmlCatalog::load_readable(path, &mut files, |error| {
                self.diagnostics.push(ProjectDiagnostic::catalog(error));
            })
            .await;
            for (name, entry) in entries.into_entries() {
                self.add(&mut catalog, name, &entry).await;
            }
            read.push(catalog);
        }
        (ProjectCatalogs::new(read), self.elsewhere)
    }

    async fn add(&mut self, catalog: &mut ProjectCatalog, name: String, entry: &CatalogEntry) {
        // A name that is no IRI cannot be imported.
        let Ok(name) = Iri::parse_owned(name) else {
            return;
        };
        let ontology = ImportIri::new(name);
        let file = entry.file();
        match self.look_at(file).await {
            Found::Ontology => catalog.map(ontology, file.to_path_buf()),
            Found::Unreadable => {}
            Found::Nothing => self.diagnostics.push(ProjectDiagnostic::CatalogEntry {
                catalog: entry.catalog().into(),
                ontology,
                path: file.into(),
            }),
        }
    }

    async fn look_at(&mut self, file: &Path) -> Found {
        if self.known.contains(file) {
            return Found::Ontology;
        }
        if let Some(found) = self.looked_at.get(file) {
            return *found;
        }
        let found = match self.read_file(file).await {
            Ok(Some(ontology)) => {
                self.elsewhere.push(ontology);
                Found::Ontology
            }
            Ok(None) => Found::Nothing,
            Err(error) => {
                let diagnostic = ProjectDiagnostic::document(file, error);
                self.diagnostics.push(diagnostic);
                Found::Unreadable
            }
        };
        self.looked_at.insert(file.to_path_buf(), found);
        found
    }

    /// The ontology in `file`; none if the file does not exist.
    async fn read_file(&self, file: &Path) -> Result<Option<RegisteredOntology>, LoaderError> {
        let exists = async_fs_io::try_exists(file)
            .await
            .map_err(|error| LoaderError::file_system(file, error))?;
        if !exists {
            return Ok(None);
        }
        match Scanner::read(self.formats, file, self.limit).await? {
            Some(ontology) => Ok(Some(ontology)),
            None => {
                let location = FileLocation::try_from_path(file)?.location()?;
                Err(LoaderError::header(
                    &location,
                    "a catalog names this file, and it holds no ontology",
                ))
            }
        }
    }
}
