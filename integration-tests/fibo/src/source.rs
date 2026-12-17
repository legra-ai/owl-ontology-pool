//! The pinned FIBO release and its local cache.

use std::{
    fmt,
    path::{Path, PathBuf},
    process::Command,
};

/// A pinned FIBO source tree: release tag and the commit it names.
#[derive(Debug, Clone, Copy)]
pub struct FiboRelease {
    /// The release tag.
    pub tag: &'static str,
    /// The commit the tag names.
    pub commit: &'static str,
}

impl FiboRelease {
    /// FIBO `master_2026Q3`, published 2026-10-20.
    pub const PINNED: Self = Self {
        tag: "master_2026Q3",
        commit: "2d73435a4419b66b7c9f44cb9763e35fe8ac7890",
    };

    fn archive_url(self) -> String {
        format!(
            "https://codeload.github.com/edmcouncil/fibo/tar.gz/{}",
            self.commit
        )
    }

    /// The source tree under `cache`, downloaded and unpacked on first use.
    ///
    /// # Errors
    ///
    /// Returns a description of the failed download or unpack step.
    pub fn checkout(self, cache: &Path) -> Result<PathBuf, FetchError> {
        let tree = cache.join(format!("fibo-{}", self.commit));
        if tree.join("catalog-v001.xml").is_file() {
            return Ok(tree);
        }
        let staging = cache.join(format!("fibo-{}.partial", self.commit));
        if staging.exists() {
            std::fs::remove_dir_all(&staging).map_err(|e| FetchError::io(&staging, &e))?;
        }
        std::fs::create_dir_all(&staging).map_err(|e| FetchError::io(&staging, &e))?;
        let archive = staging.join("fibo.tar.gz");
        Self::run(
            Command::new("curl")
                .args([
                    "--fail",
                    "--silent",
                    "--show-error",
                    "--location",
                    "--output",
                ])
                .arg(&archive)
                .arg(self.archive_url()),
        )?;
        Self::run(
            Command::new("tar")
                .arg("-xzf")
                .arg(&archive)
                .arg("-C")
                .arg(&staging)
                .arg("--strip-components=1"),
        )?;
        std::fs::remove_file(&archive).map_err(|e| FetchError::io(&archive, &e))?;
        std::fs::rename(&staging, &tree).map_err(|e| FetchError::io(&tree, &e))?;
        Ok(tree)
    }

    fn run(command: &mut Command) -> Result<(), FetchError> {
        let status = command
            .status()
            .map_err(|e| FetchError(format!("{command:?}: {e}")))?;
        if !status.success() {
            return Err(FetchError(format!("{command:?}: {status}")));
        }
        Ok(())
    }
}

/// Why the pinned source tree is unavailable.
#[derive(Debug)]
pub struct FetchError(String);

impl FetchError {
    fn io(path: &Path, error: &std::io::Error) -> Self {
        Self(format!("{}: {error}", path.display()))
    }
}

impl fmt::Display for FetchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for FetchError {}
