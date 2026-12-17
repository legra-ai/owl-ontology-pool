//! Import resolution by the IRIs that documents in directories declare.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use owl_structural_model::{DocumentSource, ImportIri, NoDeclarations, OntologyLoader};

use super::{FileLocation, LoaderError, LocalLoader};

/// Every ontology and version IRI declared by a document under the
/// loader's directories, read once on first use.
#[derive(Debug, Default)]
pub(super) struct DirectoryIndex {
    // bounded: two keys per ontology document under the directories.
    declared: HashMap<String, Vec<DocumentSource>>,
}

impl DirectoryIndex {
    /// Read the header of every recognised document under `directories`.
    pub(super) async fn scan(
        loader: &LocalLoader,
        directories: &[PathBuf],
    ) -> Result<Self, LoaderError> {
        let mut index = Self::default();
        // bounded: the directories still to visit.
        let mut pending: Vec<PathBuf> = directories.iter().rev().cloned().collect();
        while let Some(directory) = pending.pop() {
            for path in Self::children(&directory).await? {
                if path.is_dir() {
                    pending.push(path);
                } else {
                    index.add(loader, &path).await?;
                }
            }
        }
        Ok(index)
    }

    /// The single document declaring `import`.
    pub(super) fn lookup(&self, import: &ImportIri) -> Result<Option<DocumentSource>, LoaderError> {
        match self.declared.get(import.iri().as_str()).map(Vec::as_slice) {
            None | Some([]) => Ok(None),
            Some([source]) => Ok(Some(source.clone())),
            Some(sources) => {
                let mut candidates = sources
                    .iter()
                    .map(|source| {
                        FileLocation::try_from_location(source.location())
                            .map(|file| file.path().to_path_buf())
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                candidates.sort();
                Err(LoaderError::AmbiguousImport {
                    import: Box::new(import.clone()),
                    candidates,
                })
            }
        }
    }

    /// The entries of one directory, in name order.
    async fn children(directory: &Path) -> Result<Vec<PathBuf>, LoaderError> {
        let io = |error| LoaderError::io(directory, error);
        let mut entries = tokio::fs::read_dir(directory).await.map_err(io)?;
        // bounded: the entries of one directory.
        let mut children = Vec::new();
        while let Some(entry) = entries.next_entry().await.map_err(io)? {
            children.push(entry.path());
        }
        children.sort();
        Ok(children)
    }

    async fn add(&mut self, loader: &LocalLoader, path: &Path) -> Result<(), LoaderError> {
        let Some(source) = LocalLoader::source_of(path).await? else {
            return Ok(());
        };
        let opened = match loader.open(&source, NoDeclarations).await {
            Ok(opened) => opened,
            Err(LoaderError::UnsupportedSyntax(_)) => return Ok(()),
            Err(error) => return Err(error),
        };
        let id = opened.header().id();
        for iri in [id.ontology_iri(), id.version_iri()].into_iter().flatten() {
            let sources = self.declared.entry(iri.as_str().to_owned()).or_default();
            if !sources.contains(&source) {
                sources.push(source.clone());
            }
        }
        Ok(())
    }
}
