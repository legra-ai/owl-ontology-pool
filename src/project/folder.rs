//! The folder a scan starts from.

use std::path::{Component, Path, PathBuf};

use crate::{FileLocation, LoaderError};

/// What is scanned: a folder, and which rules from outside it count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ScanFolder {
    /// The project a file is in: `root` under all of Git's rules. `own` is
    /// the folder of the file; it is scanned even if a rule excludes it.
    Project { root: PathBuf, own: PathBuf },
    /// A folder the caller named: only the rules inside it count.
    Named(PathBuf),
}

impl ScanFolder {
    /// The project of `file`: the nearest folder above it that holds
    /// `.git`, a folder or (in a worktree) a file; without one, the file's
    /// own folder.
    pub(super) async fn of_file(file: &Path) -> Result<Self, LoaderError> {
        let file = FileLocation::try_from_path(file)?;
        let own = Self::without_parent_steps(file.path().parent().unwrap_or(file.path())).await?;
        for folder in own.ancestors() {
            if Self::holds_git(folder).await? {
                return Ok(Self::Project {
                    root: folder.to_path_buf(),
                    own: own.clone(),
                });
            }
        }
        Ok(Self::Named(own))
    }

    /// `folder` with its `..` steps taken. After a symbolic link only the
    /// file system can tell where such a step leads.
    async fn without_parent_steps(folder: &Path) -> Result<PathBuf, LoaderError> {
        if !folder.components().any(|step| step == Component::ParentDir) {
            return Ok(folder.to_path_buf());
        }
        tokio::fs::canonicalize(folder)
            .await
            .map_err(|error| LoaderError::io(folder, error))
    }

    /// The scanned folder.
    pub(super) fn path(&self) -> &Path {
        match self {
            Self::Project { root, .. } => root,
            Self::Named(folder) => folder,
        }
    }

    async fn holds_git(folder: &Path) -> Result<bool, LoaderError> {
        async_fs_io::try_exists(folder.join(".git"))
            .await
            .map_err(|error| LoaderError::file_system(folder, error))
    }
}
