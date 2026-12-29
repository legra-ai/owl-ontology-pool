//! Ontology documents in a temporary directory, read by the local loader.

use std::path::{Path, PathBuf};

use owl_ontology_pool::{
    ContentReport, InProcessPool, LocalLoader, MemoryBudget, PoolSettings, SessionRegistry,
};
use tempfile::TempDir;

use super::{EX, Formats, formats};

/// A pool for tests: it panics on thrashing and on a pin released only by
/// `Drop`, so no test passes with either.
pub fn pool(budget: MemoryBudget) -> InProcessPool {
    InProcessPool::from_config(&PoolSettings::for_tests(budget))
}

/// A budget for the largest body that `pool` has read, beside the declarations
/// of every ontology it has admitted.
pub fn one_body_budget(pool: &InProcessPool) -> MemoryBudget {
    let largest = pool.contents().iter().map(ContentReport::size).max();
    let bodies = largest.expect("a body was read");
    MemoryBudget::bytes((bodies + pool.stats().declarations()).get())
}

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
        self.write_bytes(relative, text.as_bytes())
    }

    /// Write `bytes` to `relative`, creating directories.
    pub fn write_bytes(&self, relative: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.path().join(relative);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("directories");
        std::fs::write(&path, bytes).expect("fixture file");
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
    pub fn loader(&self) -> LocalLoader<Formats> {
        LocalLoader::reading(formats())
            .directory(self.path())
            .build()
    }

    /// A registry over this directory and `pool`.
    pub fn registry(&self, pool: &InProcessPool) -> SessionRegistry<LocalLoader<Formats>> {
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
