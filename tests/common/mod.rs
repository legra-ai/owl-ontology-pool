//! Fixtures shared by the integration tests.
#![allow(dead_code, reason = "each test file uses a subset")]

use std::path::{Path, PathBuf};

use futures_util::{Stream, StreamExt};
use iri_rfc3987::Iri;
use owl_ontology_pool::{InProcessPool, LocalLoader, MemoryBudget, SessionRegistry};
use owl_structural_model::{Annotation, Axiom, DocumentItem, ImportIri};
use tempfile::TempDir;

pub const EX: &str = "http://example.org/";

/// A temporary directory of ontology documents.
pub struct Fixture {
    dir: TempDir,
}

impl Fixture {
    pub fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("temporary directory"),
        }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Write `text` to `relative`, creating directories.
    pub fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.dir.path().join(relative);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("directories");
        std::fs::write(&path, text).expect("fixture file");
        path
    }

    /// A Functional-Style ontology `name` (under `EX`), optionally
    /// versioned, importing `imports` and declaring `classes`.
    pub fn functional(
        &self,
        file: &str,
        name: &str,
        version: Option<&str>,
        imports: &[&str],
        classes: &[&str],
    ) -> PathBuf {
        self.write(
            file,
            &OntologyText::functional(name, version, imports, classes),
        )
    }

    /// A loader over this directory only.
    pub fn loader(&self) -> LocalLoader {
        LocalLoader::builder().directory(self.path()).build()
    }

    /// A registry over this directory and `pool`.
    pub fn registry(&self, pool: &InProcessPool) -> SessionRegistry<LocalLoader> {
        SessionRegistry::builder(pool.clone(), self.loader()).build()
    }
}

/// Text of small ontology documents.
pub struct OntologyText;

impl OntologyText {
    pub fn functional(
        name: &str,
        version: Option<&str>,
        imports: &[&str],
        classes: &[&str],
    ) -> String {
        let version = version.map_or_else(String::new, |v| format!(" <{EX}{v}>"));
        let mut text = format!("Ontology(<{EX}{name}>{version}\n");
        for import in imports {
            text.push_str(&format!("Import(<{EX}{import}>)\n"));
        }
        for class in classes {
            text.push_str(&format!("Declaration(Class(<{EX}{name}#{class}>))\n"));
        }
        text.push_str(")\n");
        text
    }
}

pub fn iri(suffix: &str) -> Iri<String> {
    Iri::parse_owned(format!("{EX}{suffix}")).expect("IRI")
}

pub fn import(suffix: &str) -> ImportIri {
    ImportIri::new(iri(suffix))
}

/// A budget so small that every unpinned, unread ontology is evicted.
pub fn tiny_budget() -> MemoryBudget {
    MemoryBudget::bytes(1)
}

/// Pull a test stream to its end, keeping every item of the body.
pub async fn drain_items<E: std::fmt::Debug>(
    mut stream: impl Stream<Item = Result<DocumentItem, E>> + Unpin,
) -> Vec<DocumentItem> {
    // bounded: a test fixture's handful of items.
    let mut items = Vec::new();
    while let Some(item) = stream.next().await {
        items.push(item.expect("item"));
    }
    items
}

/// Pull a test stream to its end, keeping its axioms.
pub async fn drain<E: std::fmt::Debug>(
    stream: impl Stream<Item = Result<DocumentItem, E>> + Unpin,
) -> Vec<Axiom> {
    drain_items(stream)
        .await
        .into_iter()
        .filter_map(DocumentItem::into_axiom)
        .collect()
}

/// Pull a test stream to its end, keeping its ontology annotations.
pub async fn drain_annotations<E: std::fmt::Debug>(
    stream: impl Stream<Item = Result<DocumentItem, E>> + Unpin,
) -> Vec<Annotation> {
    drain_items(stream)
        .await
        .iter()
        .filter_map(DocumentItem::as_ontology_annotation)
        .cloned()
        .collect()
}
