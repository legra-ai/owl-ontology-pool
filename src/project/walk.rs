//! Walking the files of a folder that Git would show.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_fs_io::{DirectoryEntryKind, DirectoryReader};

use super::{ProjectDiagnostic, ignored::Ignored};
use crate::LoaderError;

/// The files under a folder. Hidden entries, symbolic links and what
/// `.gitignore` files exclude are passed over.
#[derive(Debug, Default)]
pub(super) struct ProjectWalk {
    // bounded: the entries of the folders above the current one.
    pending: Vec<Pending>,
    // bounded: one path per folder entered.
    entered: HashSet<PathBuf>,
}

#[derive(Debug)]
enum Pending {
    File(PathBuf),
    Folder(PathBuf, Option<Arc<Ignored>>),
}

impl ProjectWalk {
    /// Walk `folder` next, under the rules inside it only. The folder itself
    /// is entered whatever its name is.
    pub(super) fn start(&mut self, folder: PathBuf) {
        self.pending.push(Pending::Folder(folder, None));
    }

    /// Whether the walk has read the entries of `folder`.
    pub(super) fn has_entered(&self, folder: &Path) -> bool {
        self.entered.contains(folder)
    }

    /// The next file; what cannot be read goes to `diagnostics`.
    pub(super) async fn next(
        &mut self,
        diagnostics: &mut Vec<ProjectDiagnostic>,
    ) -> Option<PathBuf> {
        while let Some(next) = self.pending.pop() {
            match next {
                Pending::File(path) => return Some(path),
                Pending::Folder(path, above) => {
                    if self.entered.insert(path.clone()) {
                        self.enter(&path, above, diagnostics).await;
                    }
                }
            }
        }
        None
    }

    async fn enter(
        &mut self,
        folder: &Path,
        above: Option<Arc<Ignored>>,
        diagnostics: &mut Vec<ProjectDiagnostic>,
    ) {
        let ignored = match Ignored::within(folder, above.as_ref()).await {
            Ok(ignored) => ignored,
            Err(error) => {
                diagnostics.push(ProjectDiagnostic::IgnoreFile(error));
                above
            }
        };
        // bounded: the entries of one folder.
        let mut found = Vec::new();
        if let Err(error) = Self::entries(folder, ignored.as_ref(), &mut found).await {
            diagnostics.push(ProjectDiagnostic::Folder(error));
        }
        self.pending.extend(found);
    }

    async fn entries(
        folder: &Path,
        ignored: Option<&Arc<Ignored>>,
        found: &mut Vec<Pending>,
    ) -> Result<(), LoaderError> {
        let failed = |error| LoaderError::file_system(folder, error);
        let mut entries = DirectoryReader::open(folder).await.map_err(failed)?;
        while let Some(entry) = entries.next().await.map_err(failed)? {
            if entry.name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let is_folder = entry.kind() == DirectoryEntryKind::Directory;
            if ignored.is_some_and(|rules| rules.has(entry.path(), is_folder)) {
                continue;
            }
            let path = entry.path().to_path_buf();
            match entry.kind() {
                DirectoryEntryKind::Directory => {
                    found.push(Pending::Folder(path, ignored.cloned()));
                }
                DirectoryEntryKind::File => found.push(Pending::File(path)),
                DirectoryEntryKind::Symlink | DirectoryEntryKind::Other => {}
            }
        }
        Ok(())
    }
}
