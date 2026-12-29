//! A format that reads a document twice, as one for the Manchester syntax or
//! OBO does: it first looks for what the document declares.

#![cfg(feature = "local-files")]

mod common;

use std::path::PathBuf;

use common::{Fixture, FunctionalFormat, drain, import};
use owl_ontology_pool::{LoaderError, LocalLoader, MemoryBudget, SessionRegistry};
use owl_structural_model::{
    DeclarationContext, DocumentBytes, DocumentSyntax, FormatError, FormatErrorKind, FormatInput,
    OntologyFormat, OntologyLoader, OntologyRegistry, OpenedDocument, Passes,
};
use tokio::io::AsyncReadExt;

/// Reads the bytes to their end and then the document. In between it appends
/// to `edited`, as an editor could.
#[derive(Debug, Clone, Default)]
struct TwiceFormat {
    edited: Option<PathBuf>,
}

impl OntologyFormat for TwiceFormat {
    type Items<S, D>
        = <FunctionalFormat as OntologyFormat>::Items<S, D>
    where
        S: DocumentBytes + 'static,
        D: DeclarationContext + 'static;

    fn reads(&self, syntax: DocumentSyntax) -> bool {
        FunctionalFormat.reads(syntax)
    }

    fn passes(&self, _: DocumentSyntax) -> Passes {
        Passes::Two
    }

    async fn open<S, D>(
        &self,
        mut input: FormatInput<'_, S>,
        declarations: D,
    ) -> Result<OpenedDocument<Self::Items<S, D>>, FormatError>
    where
        S: DocumentBytes + 'static,
        D: DeclarationContext + 'static,
    {
        let mut first = input.read().await?;
        let mut buffer = [0; 4096];
        while first.read(&mut buffer).await.map_err(FormatError::decode)? > 0 {}
        if let Some(path) = &self.edited {
            let mut text = std::fs::read(path).map_err(FormatError::decode)?;
            text.extend_from_slice(b"# more\n");
            std::fs::write(path, text).map_err(FormatError::decode)?;
        }
        FunctionalFormat.open(input, declarations).await
    }
}

#[tokio::test]
async fn a_file_is_opened_twice() {
    let fixture = Fixture::new();
    fixture.functional("a.ofn", "a", None, &[], &["A", "B"]);
    let loader = LocalLoader::reading(TwiceFormat::default())
        .directory(fixture.path())
        .build();
    let pool = common::pool(MemoryBudget::mebibytes(16));
    let registry = SessionRegistry::builder(pool, loader).build();
    let resolution = registry.resolve(&import("a")).await.unwrap();
    let root = resolution
        .graph()
        .root_component()
        .members()
        .next()
        .unwrap();
    assert_eq!(drain(registry.items(root).await.unwrap()).await.len(), 2);
}

#[tokio::test]
async fn a_file_that_changes_between_the_reads_is_an_error() {
    let fixture = Fixture::new();
    let path = fixture.functional("a.ofn", "a", None, &[], &["A"]);
    let source = LocalLoader::reading(TwiceFormat::default())
        .directory(fixture.path())
        .build()
        .locate(&import("a"))
        .await
        .unwrap()
        .unwrap();
    let loader = LocalLoader::reading(TwiceFormat { edited: Some(path) }).build();
    let Err(LoaderError::Format(failure)) = loader.summarize(&source).await else {
        panic!("a mix of two documents was read");
    };
    assert_eq!(failure.error().kind(), FormatErrorKind::Changed);
    assert!(
        failure
            .to_string()
            .contains("changed while it was being read")
    );
}
