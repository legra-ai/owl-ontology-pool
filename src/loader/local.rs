//! The loader over local catalogs and directories.

use std::path::{Path, PathBuf};

#[cfg(any(
    feature = "owl-functional",
    feature = "owl-xml",
    feature = "rdf-mapping"
))]
use owl_structural_model::DocumentSyntax;
use owl_structural_model::{
    DeclarationContext, DeclarationFacts, DocumentSource, DocumentSummary, ImportIri,
    NoDeclarations, OntologyLoader, OpenedDocument, SourceFingerprint,
};

#[cfg(any(feature = "owl-functional", feature = "owl-xml"))]
use super::document_file::DocumentFile;
use super::{
    DocumentItems, FileLocation, LoaderError, MappingRefusals, fingerprint::FileDigests,
    substitutions::Substitutions, summary::StreamedSummary,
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
pub struct LocalLoader<L = NoLocator> {
    catalogs: Vec<XmlCatalog>,
    // bounded: the projects and folders the caller names.
    projects: Vec<ProjectOntologies>,
    refusals: MappingRefusals,
    digests: FileDigests,
    locator: L,
    substitutions: Substitutions,
}

/// Configures a [`LocalLoader`].
#[derive(Debug, Default)]
pub struct LocalLoaderBuilder<L = NoLocator> {
    catalogs: Vec<XmlCatalog>,
    projects: Vec<ProjectOntologies>,
    refusals: MappingRefusals,
    locator: L,
    substitutions: Substitutions,
}

impl LocalLoader {
    /// Start configuring a loader.
    #[must_use]
    pub fn builder() -> LocalLoaderBuilder {
        LocalLoaderBuilder::default()
    }

    /// The source for a local file, with its syntax detected.
    pub(crate) async fn source_of(path: &Path) -> Result<Option<DocumentSource>, LoaderError> {
        let Some(syntax) = super::syntax::SyntaxSniffer::detect(path).await? else {
            return Ok(None);
        };
        let location = FileLocation::try_from_path(path)?.location()?;
        Ok(Some(DocumentSource::new(location, syntax)))
    }
}

impl<L> LocalLoader<L> {
    pub(super) fn locator(&self) -> &L {
        &self.locator
    }

    pub(super) fn substitutions(&self) -> &Substitutions {
        &self.substitutions
    }

    pub(super) fn catalogs(&self) -> impl Iterator<Item = &XmlCatalog> {
        self.catalogs.iter()
    }

    pub(super) fn projects(&self) -> impl Iterator<Item = &ProjectOntologies> {
        self.projects.iter()
    }

    /// Decode `source` under `declarations`, which only the RDF syntaxes
    /// consult.
    async fn open_source<D: DeclarationContext + 'static>(
        &self,
        source: &DocumentSource,
        declarations: D,
    ) -> Result<OpenedDocument<DocumentItems>, LoaderError> {
        let location = source.location();
        let file = FileLocation::try_from_location(location)?;
        let path = file.path();
        match source.syntax() {
            #[cfg(feature = "owl-functional")]
            DocumentSyntax::Functional => {
                super::functional::FunctionalDocument::open(
                    DocumentFile::open(path, None).await?,
                    location,
                )
                .await
            }
            #[cfg(feature = "owl-xml")]
            DocumentSyntax::OwlXml => {
                super::owl_xml::OwlXmlDocument::open(
                    DocumentFile::open(path, None).await?,
                    location,
                )
                .await
            }
            #[cfg(feature = "rdf-mapping")]
            syntax @ (DocumentSyntax::RdfXml
            | DocumentSyntax::Turtle
            | DocumentSyntax::NTriples
            | DocumentSyntax::JsonLd) => {
                let document = super::rdf::RdfDocument::read(path, location, syntax).await?;
                Ok(document.open(&self.refusals, declarations))
            }
            other => {
                let _ = (path, &self.refusals, declarations);
                Err(LoaderError::UnsupportedSyntax(other))
            }
        }
    }

    /// The header and declarations of `source`.
    async fn summarize_source(
        &self,
        source: &DocumentSource,
    ) -> Result<DocumentSummary<DeclarationFacts>, LoaderError> {
        match source.syntax() {
            #[cfg(feature = "rdf-mapping")]
            syntax @ (DocumentSyntax::RdfXml
            | DocumentSyntax::Turtle
            | DocumentSyntax::NTriples
            | DocumentSyntax::JsonLd) => {
                let location = source.location();
                let file = FileLocation::try_from_location(location)?;
                let document = super::rdf::RdfDocument::read(file.path(), location, syntax).await?;
                Ok(document.summary())
            }
            _ => StreamedSummary::of(self.open_source(source, NoDeclarations).await?).await,
        }
    }
}

impl<L> LocalLoaderBuilder<L> {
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
    ) -> LocalLoaderBuilder<M> {
        LocalLoaderBuilder {
            catalogs: self.catalogs,
            projects: self.projects,
            refusals: self.refusals,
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
    pub fn directory(self, directory: impl Into<PathBuf>) -> Self {
        self.project(ProjectOntologies::within(directory))
    }

    /// Resolve imports by the ontology and version IRIs declared by the
    /// documents of `project`. Clones of one [`ProjectOntologies`] share one
    /// scan, also between loaders.
    #[must_use]
    pub fn project(mut self, project: ProjectOntologies) -> Self {
        self.projects.push(project);
        self
    }

    /// What a refusal of the RDF mapping does; [`MappingRefusals::Fail`] by
    /// default.
    #[must_use]
    pub fn mapping_refusals(mut self, refusals: MappingRefusals) -> Self {
        self.refusals = refusals;
        self
    }

    /// The configured loader.
    #[must_use]
    pub fn build(self) -> LocalLoader<L> {
        LocalLoader {
            catalogs: self.catalogs,
            projects: self.projects,
            refusals: self.refusals,
            digests: FileDigests::default(),
            locator: self.locator,
            substitutions: self.substitutions,
        }
    }
}

impl<L: OntologyLocator> OntologyLoader for LocalLoader<L> {
    type Error = LoaderError;
    type Fingerprint = SourceFingerprint;
    type Declarations = DeclarationFacts;
    type Items<D: DeclarationContext + 'static> = DocumentItems;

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
        self.summarize_source(source).await
    }

    async fn open<D: DeclarationContext + 'static>(
        &self,
        source: &DocumentSource,
        declarations: D,
    ) -> Result<OpenedDocument<DocumentItems>, LoaderError> {
        self.open_source(source, declarations).await
    }
}
