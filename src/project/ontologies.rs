//! [`ProjectOntologies`]: a project, scanned on first need.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use super::{ProjectScan, folder::ScanFolder, scanner::Scanner};
use crate::{HeaderLimit, LoaderError};

/// The ontologies in the files of one project.
///
/// ```no_run
/// use owl_ontology_pool::ProjectOntologies;
/// # use owl_structural_model::ImportIri;
///
/// # async fn run(import: ImportIri) -> Result<(), owl_ontology_pool::LoaderError> {
/// let project = ProjectOntologies::of("shop/orders.ttl".as_ref()).await?;
/// for ontology in project.scan().await?.candidates(&import) {
///     println!("{}", ontology.path().display());
/// }
/// # Ok(())
/// # }
/// ```
///
/// The files are read at the first [`scan`](Self::scan), once; every clone
/// shares the result. Changes to files are seen after
/// [`refresh`](Self::refresh). The result is kept in memory; nothing is
/// written.
#[derive(Debug, Clone)]
pub struct ProjectOntologies(Arc<Shared>);

#[derive(Debug)]
struct Shared {
    folder: ScanFolder,
    limit: HeaderLimit,
    /// The latest scan; never locked across an await.
    latest: Mutex<Option<Arc<ProjectScan>>>,
    /// Held while scanning, so that callers wait for one scan.
    scanning: tokio::sync::Mutex<()>,
}

impl ProjectOntologies {
    /// The project that `file` is in: the nearest folder above it that holds
    /// `.git`. Without one, the file's own folder and the folders below it.
    /// Only looks for `.git`; reads no ontology.
    ///
    /// `.gitignore` files count, hidden entries are passed over and symbolic
    /// links are not followed. If that leaves out the folder of `file`
    /// itself, that folder is scanned as well, as [`within`](Self::within)
    /// would.
    ///
    /// # Errors
    ///
    /// Returns [`LoaderError::Io`] when a folder above cannot be read.
    pub async fn of(file: &Path) -> Result<Self, LoaderError> {
        Ok(Self::new(
            ScanFolder::of_file(file).await?,
            HeaderLimit::default(),
        ))
    }

    /// The ontologies in `folder` and the folders below it. Only
    /// `.gitignore` files inside `folder` count, so a folder that is ignored
    /// or hidden itself can be named here.
    #[must_use]
    pub fn within(folder: impl Into<PathBuf>) -> Self {
        Self::new(ScanFolder::Named(folder.into()), HeaderLimit::default())
    }

    /// The same folder, reading at most `limit` of each file to find its
    /// ontology header; [`HeaderLimit::default`] otherwise. The result shares
    /// no scan with `self`.
    #[must_use]
    pub fn with_header_limit(&self, limit: HeaderLimit) -> Self {
        Self::new(self.0.folder.clone(), limit)
    }

    fn new(folder: ScanFolder, limit: HeaderLimit) -> Self {
        Self(Arc::new(Shared {
            folder,
            limit,
            latest: Mutex::new(None),
            scanning: tokio::sync::Mutex::new(()),
        }))
    }

    /// The folder that is scanned.
    #[must_use]
    pub fn folder(&self) -> &Path {
        self.0.folder.path()
    }

    /// What the latest scan found; scans if none was made yet. Concurrent
    /// callers wait for the same scan.
    ///
    /// # Errors
    ///
    /// Returns [`LoaderError::Io`] when the folder cannot be opened. Anything
    /// else that cannot be read is in [`ProjectScan::diagnostics`].
    pub async fn scan(&self) -> Result<Arc<ProjectScan>, LoaderError> {
        if let Some(scan) = self.latest() {
            return Ok(scan);
        }
        let _scanning = self.0.scanning.lock().await;
        match self.latest() {
            Some(scan) => Ok(scan),
            None => self.scan_now().await,
        }
    }

    /// Read the files again. Call it when files were added, removed or
    /// changed, for instance from an editor's file watcher. Until it is done,
    /// [`scan`](Self::scan) gives the earlier result, and a result that a
    /// caller holds never changes. A refresh that fails or is dropped keeps
    /// the earlier result.
    ///
    /// # Errors
    ///
    /// The errors of [`scan`](Self::scan).
    pub async fn refresh(&self) -> Result<Arc<ProjectScan>, LoaderError> {
        let _scanning = self.0.scanning.lock().await;
        self.scan_now().await
    }

    async fn scan_now(&self) -> Result<Arc<ProjectScan>, LoaderError> {
        let scan = Arc::new(Scanner::scan(&self.0.folder, self.0.limit).await?);
        let mut latest = self.0.latest.lock().unwrap_or_else(PoisonError::into_inner);
        *latest = Some(Arc::clone(&scan));
        Ok(scan)
    }

    fn latest(&self) -> Option<Arc<ProjectScan>> {
        self.0
            .latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
