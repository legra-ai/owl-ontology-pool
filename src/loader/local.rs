//! The loader over local catalogs and directories.

use std::path::PathBuf;

use owl_structural_model::{
    DeclarationContext, DeclarationFacts, DocumentSource, DocumentSummary, ImportIri,
    OntologyFormat, OntologyLoader, OpenedDocument, PassedOver, SourceFingerprint,
};

use super::{
    DocumentFile, DocumentItems, FileLocation, LoaderError, LocalDocument,
    fingerprint::FileDigests, substitutions::Substitutions,
};

use crate::{NoLocator, OntologyLocator, ProjectOntologies, XmlCatalog};

/// An [`OntologyLoader`] over local files.
///
/// It locates an import IRI, in this order, as a `file:` IRI naming an
/// existing file, through its XML catalogs (first entry wins), then by the
/// ontology and version IRIs that the documents of its projects and
/// directories declare, then through the Protégé catalogs in those. An IRI
/// declared by several documents there is an
/// [`LoaderError::AmbiguousImport`], unless
/// [`ProjectScan::choice`](crate::ProjectScan::choice) decides; or pin a
/// version IRI. If no
/// document declares it and some could not be read, the error is
/// [`LoaderError::NotFoundAmongUnreadable`], which names them.
///
/// `L` is a further place to look, asked last; see
/// [`LocalLoaderBuilder::locator`].
///
/// Documents are decoded by the codecs enabled as Cargo features:
/// `rdf-xml`, `turtle` (also N-Triples), `json-ld`, `owl-functional` and
/// `owl-xml`. A document is fingerprinted by the BLAKE3 digest of its
/// bytes, re-hashed only when the file's size, modification time or (on
/// Unix) inode or status-change time changed since a settled digest. The RDF syntaxes type entities with the document's own
/// declarations and those of the declaration context.
#[derive(Debug)]
pub struct LocalLoader<F, L = NoLocator> {
    catalogs: Vec<XmlCatalog>,
    // bounded: the projects and folders the caller names.
    projects: Vec<ProjectOntologies<F>>,
    formats: F,
    digests: FileDigests,
    locator: L,
    substitutions: Substitutions,
}

/// Configures a [`LocalLoader`].
#[derive(Debug)]
pub struct LocalLoaderBuilder<F, L = NoLocator> {
    catalogs: Vec<XmlCatalog>,
    projects: Vec<ProjectOntologies<F>>,
    formats: F,
    locator: L,
    substitutions: Substitutions,
}

impl<F> LocalLoader<F> {
    /// Start configuring a loader.
    #[must_use]
    pub fn reading(formats: F) -> LocalLoaderBuilder<F> {
        LocalLoaderBuilder {
            catalogs: Vec::new(),
            projects: Vec::new(),
            formats,
            locator: NoLocator,
            substitutions: Substitutions::default(),
        }
    }
}

impl<F, L> LocalLoader<F, L> {
    pub(super) fn locator(&self) -> &L {
        &self.locator
    }

    pub(super) fn substitutions(&self) -> &Substitutions {
        &self.substitutions
    }

    pub(super) fn catalogs(&self) -> impl Iterator<Item = &XmlCatalog> {
        self.catalogs.iter()
    }

    pub(super) fn projects(&self) -> impl Iterator<Item = &ProjectOntologies<F>> {
        self.projects.iter()
    }
}

impl<F, L> LocalLoaderBuilder<F, L> {
    /// Ask `locator` for an import that no local place knows, instead of an
    /// earlier locator. It is not asked about `file:` IRIs.
    ///
    /// The loader reads files, so the locator must name `file:` locations,
    /// for instance of copies it keeps; another location is
    /// [`LoaderError::NotAFile`]. If the locator fails, the import fails with
    /// [`LoaderError::Locator`]. If it offers several documents, that is an
    /// [`LoaderError::AmbiguousImport`].
    ///
    /// A broken local file does not stop the search, so the locator may
    /// answer for an ontology that this file holds. The import then succeeds,
    /// and `substitutions` says so: pass a clone and read yours after loading.
    /// It is asked for here so that no caller misses it.
    #[must_use]
    pub fn locator<M: OntologyLocator>(
        self,
        locator: M,
        substitutions: Substitutions,
    ) -> LocalLoaderBuilder<F, M> {
        LocalLoaderBuilder {
            catalogs: self.catalogs,
            projects: self.projects,
            formats: self.formats,
            locator,
            substitutions,
        }
    }

    /// Resolve imports through `catalog`, after earlier catalogs.
    #[must_use]
    pub fn catalog(mut self, catalog: XmlCatalog) -> Self {
        self.catalogs.push(catalog);
        self
    }

    /// Resolve imports by the ontology and version IRIs declared by the
    /// documents under `directory`, searched recursively: the same as
    /// [`project`](Self::project) with [`ProjectOntologies::within`].
    #[must_use]
    pub fn directory(self, directory: impl Into<PathBuf>) -> Self
    where
        F: Clone,
    {
        let project = ProjectOntologies::within(directory, self.formats.clone());
        self.project(project)
    }

    /// Resolve imports by the ontology and version IRIs declared by the
    /// documents of `project`. Clones of one [`ProjectOntologies`] share one
    /// scan, also between loaders.
    #[must_use]
    pub fn project(mut self, project: ProjectOntologies<F>) -> Self {
        self.projects.push(project);
        self
    }

    /// The configured loader.
    #[must_use]
    pub fn build(self) -> LocalLoader<F, L> {
        LocalLoader {
            catalogs: self.catalogs,
            projects: self.projects,
            formats: self.formats,
            digests: FileDigests::default(),
            locator: self.locator,
            substitutions: self.substitutions,
        }
    }
}

impl<F: OntologyFormat, L> LocalLoader<F, L> {
    /// What the format left out of an opened document and only knew after the
    /// last of its `items`. Add it with [`PassedOver::and`] to what the
    /// document [said when it was opened](OpenedDocument::passed_over).
    ///
    /// Only a program that calls [`open`](OntologyLoader::open) itself needs
    /// it. A summary has both parts, and so has the diagnostic of a resolution.
    /// `D` is the type of the declarations that the document was opened with,
    /// which the compiler can't tell from `items`:
    /// `loader.passed_over::<NoDeclarations>(&items)`.
    pub fn passed_over<D: DeclarationContext + 'static>(
        &self,
        items: &DocumentItems<F::Items<DocumentFile, D>>,
    ) -> PassedOver {
        self.formats
            .passed_over::<DocumentFile, D>(items.of_format())
    }
}

impl<F: OntologyFormat, L: OntologyLocator> OntologyLoader for LocalLoader<F, L> {
    type Error = LoaderError;
    type Fingerprint = SourceFingerprint;
    type Declarations = DeclarationFacts;
    type Items<D: DeclarationContext + 'static> = DocumentItems<F::Items<DocumentFile, D>>;

    async fn locate(&self, import: &ImportIri) -> Result<Option<DocumentSource>, LoaderError> {
        self.find(import).await
    }

    async fn fingerprint(&self, source: &DocumentSource) -> Result<SourceFingerprint, LoaderError> {
        let file = FileLocation::try_from_location(source.location())?;
        Ok(self.digests.of(file.path()).await?.into())
    }

    async fn summarize(
        &self,
        source: &DocumentSource,
    ) -> Result<DocumentSummary<DeclarationFacts>, LoaderError> {
        LocalDocument::new(&self.formats, source).summarize().await
    }

    async fn open<D: DeclarationContext + 'static>(
        &self,
        source: &DocumentSource,
        declarations: D,
    ) -> Result<OpenedDocument<Self::Items<D>>, LoaderError> {
        LocalDocument::new(&self.formats, source)
            .open(declarations)
            .await
    }
}
