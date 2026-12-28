//! Admission deduplicates by fingerprint before reading any further.

#![cfg(feature = "local-files")]

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use common::{Fixture, Formats, import};
use owl_ontology_pool::{LoaderError, LocalLoader, MemoryBudget, SessionRegistry};
use owl_structural_model::{
    DeclarationContext, DeclarationFacts, DocumentSource, DocumentSummary, ImportIri,
    OntologyLoader, OntologyRegistry, OpenedDocument, RegistryError, SourceFingerprint,
};

/// A local loader that counts summaries and opens.
struct Counting {
    inner: LocalLoader<Formats>,
    summaries: AtomicUsize,
    opens: AtomicUsize,
}

impl OntologyLoader for Counting {
    type Error = LoaderError;
    type Fingerprint = SourceFingerprint;
    type Declarations = DeclarationFacts;
    type Items<D: DeclarationContext + 'static> =
        <LocalLoader<Formats> as OntologyLoader>::Items<D>;

    async fn locate(&self, import: &ImportIri) -> Result<Option<DocumentSource>, LoaderError> {
        self.inner.locate(import).await
    }

    async fn fingerprint(&self, source: &DocumentSource) -> Result<SourceFingerprint, LoaderError> {
        self.inner.fingerprint(source).await
    }

    async fn summarize(
        &self,
        source: &DocumentSource,
    ) -> Result<DocumentSummary<DeclarationFacts>, LoaderError> {
        self.summaries.fetch_add(1, Ordering::Relaxed);
        self.inner.summarize(source).await
    }

    async fn open<D: DeclarationContext + 'static>(
        &self,
        source: &DocumentSource,
        declarations: D,
    ) -> Result<OpenedDocument<Self::Items<D>>, LoaderError> {
        self.opens.fetch_add(1, Ordering::Relaxed);
        self.inner.open(source, declarations).await
    }
}

fn counting(fixture: &Fixture) -> Counting {
    Counting {
        inner: fixture.loader(),
        summaries: AtomicUsize::new(0),
        opens: AtomicUsize::new(0),
    }
}

#[tokio::test]
async fn identical_bytes_elsewhere_are_admitted_without_summarizing_or_decoding() {
    let first = Fixture::new();
    let second = Fixture::new();
    for fixture in [&first, &second] {
        fixture.functional("a.ofn", "a", None, &[], &["A"]);
    }
    let pool = common::pool(MemoryBudget::mebibytes(16));
    let one = SessionRegistry::builder(pool.clone(), counting(&first)).build();
    let two = SessionRegistry::builder(pool.clone(), counting(&second)).build();
    one.resolve(&import("a")).await.unwrap();
    two.resolve(&import("a")).await.unwrap();
    assert_eq!(one.loader().summaries.load(Ordering::Relaxed), 1);
    assert_eq!(two.loader().summaries.load(Ordering::Relaxed), 0);
    assert_eq!(two.loader().opens.load(Ordering::Relaxed), 0);
    assert_eq!(pool.stats().deduplicated(), 1);
    assert_eq!(pool.stats().loads(), 0);
}

#[tokio::test]
async fn changed_bytes_are_refused_before_decoding() {
    let fixture = Fixture::new();
    let path = fixture.functional("a.ofn", "a", None, &[], &["A"]);
    let pool = common::pool(MemoryBudget::mebibytes(16));
    let registry = SessionRegistry::builder(pool.clone(), counting(&fixture)).build();
    let resolution = registry.resolve(&import("a")).await.unwrap();
    let handle = resolution
        .graph()
        .root_component()
        .members()
        .next()
        .unwrap()
        .clone();
    let opens = registry.loader().opens.load(Ordering::Relaxed);
    std::fs::write(
        &path,
        common::OntologyText::functional("a", None, &[], &["B"]),
    )
    .unwrap();
    assert!(matches!(
        registry.items(&handle).await,
        Err(RegistryError::ContentChanged { .. })
    ));
    assert_eq!(registry.loader().opens.load(Ordering::Relaxed), opens);
}

/// A settled digest is reused while the file is untouched, and any rewrite,
/// even of the same size, is hashed again.
#[tokio::test]
async fn a_rewritten_file_is_hashed_again_after_a_settled_digest() {
    let fixture = Fixture::new();
    fixture.functional("a.ofn", "a", None, &[], &["A1"]);
    let loader = fixture.loader();
    let source = loader.locate(&import("a")).await.unwrap().unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
    let first = loader.fingerprint(&source).await.unwrap();
    assert_eq!(loader.fingerprint(&source).await.unwrap(), first);
    fixture.functional("a.ofn", "a", None, &[], &["A2"]);
    let rewritten = loader.fingerprint(&source).await.unwrap();
    assert_ne!(rewritten, first, "same size, different bytes");
}
