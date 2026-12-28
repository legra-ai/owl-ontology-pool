//! Empty stand-ins for imports that FIBO does not ship.
//!
//! FIBO imports the OMG Commons, LCC and MVF ontologies, which are neither in
//! the FIBO repository nor in its catalog, and whose publisher refuses
//! automated downloads. A missing import is a fatal `ImportNotFound` for the
//! registry, so this loader answers each import the local loader cannot
//! locate with an empty Functional-Style document declaring only that
//! ontology IRI, and records it. Every FIBO document itself is loaded as
//! published.

use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Mutex, PoisonError},
};

use owl_ontology_pool::{DocumentFile, DocumentItems, FileLocation, LoaderError, LocalLoader};
use owl_structural_model::{
    DeclarationContext, DeclarationFacts, DocumentSource, DocumentSummary, DocumentSyntax,
    ImportIri, OntologyFormat, OntologyLoader, OpenedDocument, SourceFingerprint,
};

use crate::formats::Formats;

/// A [`LocalLoader`] that stubs the imports it cannot locate.
#[derive(Debug)]
pub struct StubbingLoader {
    inner: LocalLoader<Formats>,
    stubs: PathBuf,
    // bounded: one entry per import missing from the release.
    created: Mutex<BTreeSet<String>>,
}

impl StubbingLoader {
    /// Stub missing imports of `inner` under the directory `stubs`.
    #[must_use]
    pub fn new(inner: LocalLoader<Formats>, stubs: PathBuf) -> Self {
        Self {
            inner,
            stubs,
            created: Mutex::default(),
        }
    }

    /// The import IRIs answered with a stub.
    #[must_use]
    pub fn stubbed(&self) -> BTreeSet<String> {
        self.created
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    async fn stub(&self, import: &ImportIri) -> Result<DocumentSource, LoaderError> {
        let iri = import.iri().as_str();
        let name: String = iri
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let path = self.stubs.join(format!("{name}.ofn"));
        tokio::fs::create_dir_all(&self.stubs)
            .await
            .map_err(|error| LoaderError::Io {
                path: self.stubs.clone(),
                source: error,
            })?;
        tokio::fs::write(&path, format!("Ontology(<{iri}>)\n"))
            .await
            .map_err(|error| LoaderError::Io {
                path: path.clone(),
                source: error,
            })?;
        self.created
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(iri.to_owned());
        let location = FileLocation::try_from_path(&path)?.location()?;
        Ok(DocumentSource::new(location, DocumentSyntax::Functional))
    }
}

impl OntologyLoader for StubbingLoader {
    type Error = LoaderError;
    type Fingerprint = SourceFingerprint;
    type Declarations = DeclarationFacts;
    type Items<D: DeclarationContext + 'static> =
        DocumentItems<<Formats as OntologyFormat>::Items<DocumentFile, D>>;

    async fn locate(&self, import: &ImportIri) -> Result<Option<DocumentSource>, LoaderError> {
        match self.inner.locate(import).await? {
            Some(source) => Ok(Some(source)),
            None => self.stub(import).await.map(Some),
        }
    }

    async fn fingerprint(&self, source: &DocumentSource) -> Result<SourceFingerprint, LoaderError> {
        self.inner.fingerprint(source).await
    }

    async fn summarize(
        &self,
        source: &DocumentSource,
    ) -> Result<DocumentSummary<DeclarationFacts>, LoaderError> {
        self.inner.summarize(source).await
    }

    async fn open<D: DeclarationContext + 'static>(
        &self,
        source: &DocumentSource,
        declarations: D,
    ) -> Result<OpenedDocument<Self::Items<D>>, LoaderError> {
        self.inner.open(source, declarations).await
    }
}
