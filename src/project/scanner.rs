//! Reading the ontology IRIs of a folder's files.

use std::path::{Path, PathBuf};

use futures_util::{StreamExt, stream::FuturesUnordered};

use super::{
    ProjectDiagnostic, ProjectScan, RegisteredOntology, catalogs::ProjectCatalog,
    folder::ScanFolder, read_catalogs::CatalogReader, walk::ProjectWalk,
};
use crate::{FileLocation, LoaderError, LocalLoader, loader::DocumentName};

/// One scan in progress.
#[derive(Debug, Default)]
pub(super) struct Scanner {
    walk: ProjectWalk,
    // bounded: one entry per ontology document of the project.
    ontologies: Vec<RegisteredOntology>,
    // bounded: one path per Protégé catalog of the project.
    catalogs: Vec<PathBuf>,
    // bounded: one entry per file or folder that could not be read.
    diagnostics: Vec<ProjectDiagnostic>,
}

impl Scanner {
    /// How many files are read at once.
    const FILES_AT_ONCE: usize = 8;

    /// Scan `folder`. Only a folder that cannot be opened at all is an
    /// error; everything below it that cannot be read is a diagnostic.
    pub(super) async fn scan(folder: &ScanFolder) -> Result<ProjectScan, LoaderError> {
        let root = FileLocation::try_from_path(folder.path())?;
        async_fs_io::DirectoryReader::open(root.path())
            .await
            .map_err(|error| LoaderError::file_system(root.path(), error))?;
        let mut scanner = Self::default();
        scanner.read_all(root.path().to_path_buf()).await;
        if let ScanFolder::Project { root, own } = folder {
            match scanner.not_entered(root, own).await {
                Ok(Some(own)) => scanner.read_all(own).await,
                Ok(None) => {}
                Err(error) => scanner.diagnostics.push(ProjectDiagnostic::Folder(error)),
            }
        }
        let catalogs = CatalogReader::new(&scanner.ontologies, &mut scanner.diagnostics)
            .read(&scanner.catalogs)
            .await;
        let (catalogs, elsewhere) = catalogs;
        Ok(ProjectScan::new(
            scanner.ontologies,
            elsewhere,
            catalogs,
            scanner.diagnostics,
        ))
    }

    /// The file's own folder, if the walk of the project left it out: it is
    /// ignored, hidden or reached through a symbolic link. A link to a folder
    /// of the project names that folder, so no file is found twice.
    async fn not_entered(&self, root: &Path, own: &Path) -> Result<Option<PathBuf>, LoaderError> {
        if self.walk.has_entered(own) {
            return Ok(None);
        }
        let real = Self::real(own).await?;
        let own = match real.strip_prefix(Self::real(root).await?) {
            Ok(relative) if relative.as_os_str().is_empty() => root.to_path_buf(),
            Ok(relative) => root.join(relative),
            Err(_) => own.to_path_buf(),
        };
        Ok((!self.walk.has_entered(&own)).then_some(own))
    }

    async fn real(folder: &Path) -> Result<PathBuf, LoaderError> {
        tokio::fs::canonicalize(folder)
            .await
            .map_err(|error| LoaderError::io(folder, error))
    }

    /// Read every file under `folder`, a few at once: most of the time of a
    /// scan is waiting for the file system.
    async fn read_all(&mut self, folder: PathBuf) {
        self.walk.start(folder);
        // bounded: at most `FILES_AT_ONCE` open files.
        let mut reading = FuturesUnordered::new();
        loop {
            while reading.len() < Self::FILES_AT_ONCE
                && let Some(path) = self.walk.next(&mut self.diagnostics).await
            {
                if ProjectCatalog::is_catalog(&path) {
                    self.catalogs.push(path);
                    continue;
                }
                reading.push(async move {
                    let read = Self::read(&path).await;
                    (path, read)
                });
            }
            match reading.next().await {
                Some((_, Ok(Some(ontology)))) => self.ontologies.push(ontology),
                Some((_, Ok(None))) => {}
                Some((path, Err(error))) => self
                    .diagnostics
                    .push(ProjectDiagnostic::document(&path, error)),
                None => return,
            }
        }
    }

    /// The ontology in `path`; none if it is no ontology document.
    pub(super) async fn read(path: &Path) -> Result<Option<RegisteredOntology>, LoaderError> {
        let Some(source) = LocalLoader::source_of(path).await? else {
            return Ok(None);
        };
        let name = DocumentName::read(&source).await?;
        Ok(name.map(|id| RegisteredOntology::new(path, id, source)))
    }
}
