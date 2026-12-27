//! The files Git ignores.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use ignore::{
    Match,
    gitignore::{Gitignore, GitignoreBuilder},
};

use crate::{LoaderError, loader::RegularFile};

/// The `.gitignore` file of a folder, with those of the folders above it.
#[derive(Debug)]
pub(super) struct Ignored {
    folder: PathBuf,
    rules: Gitignore,
    above: Option<Arc<Self>>,
}

impl Ignored {
    /// The largest ignore file that is read.
    const MAX_BYTES: usize = 1024 * 1024;
    const NAME: &str = ".gitignore";

    /// The rules inside `folder`, given those outside it.
    pub(super) async fn within(
        folder: &Path,
        above: Option<&Arc<Self>>,
    ) -> Result<Option<Arc<Self>>, LoaderError> {
        let path = folder.join(Self::NAME);
        let exists = async_fs_io::try_exists(&path)
            .await
            .map_err(|error| LoaderError::file_system(&path, error))?;
        if !exists {
            return Ok(above.cloned());
        }
        RegularFile::check(&path).await?;
        // bounded: one ignore file of at most `MAX_BYTES`.
        let text = async_fs_io::read_string_bounded_if_exists(&path, Self::MAX_BYTES)
            .await
            .map_err(|error| LoaderError::file_system(&path, error))?;
        Ok(match text {
            Some(text) => Some(Arc::new(Self {
                folder: folder.to_path_buf(),
                rules: Self::rules(&path, &text)?,
                above: above.cloned(),
            })),
            None => above.cloned(),
        })
    }

    fn rules(path: &Path, text: &str) -> Result<Gitignore, LoaderError> {
        let mut rules = GitignoreBuilder::new("");
        for line in text.lines() {
            // Git, too, passes over a line that is not a pattern.
            let _ = rules.add_line(None, line);
        }
        rules
            .build()
            .map_err(|error| LoaderError::io(path, std::io::Error::other(error)))
    }

    /// Whether Git ignores `path`, an entry of a folder it does not ignore.
    pub(super) fn has(&self, path: &Path, is_folder: bool) -> bool {
        let mut next = Some(self);
        while let Some(level) = next {
            let relative = path.strip_prefix(&level.folder).unwrap_or(path);
            // The nearest file with a pattern for it decides.
            match level.rules.matched(relative, is_folder) {
                Match::Ignore(_) => return true,
                Match::Whitelist(_) => return false,
                Match::None => next = level.above.as_deref(),
            }
        }
        false
    }
}
