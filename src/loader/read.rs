//! Reading one local file with the caller's formats.

use std::{num::NonZeroUsize, path::PathBuf};

use iri_rfc3987::Iri;
use owl_structural_model::{
    DeclarationContext, DeclarationFacts, DocumentSource, DocumentSummary, EntityKinds,
    FormatError, FormatInput, OntologyFormat, OntologyId, OpenedDocument,
};

use super::{DocumentFile, DocumentItems, FileLocation, HeaderLimit, LoaderError};

/// One local document and the formats that may read it.
///
/// What a format does is boxed, once for a document. A codec is deep in
/// itself, and with several of them the type of a caller's own function would
/// be deeper than the compiler accepts without a `recursion_limit`.
pub(crate) struct LocalDocument<'a, F> {
    formats: &'a F,
    source: &'a DocumentSource,
}

impl<'a, F: OntologyFormat> LocalDocument<'a, F> {
    pub(crate) fn new(formats: &'a F, source: &'a DocumentSource) -> Self {
        Self { formats, source }
    }

    fn path(&self) -> Result<PathBuf, LoaderError> {
        let file = FileLocation::try_from_location(self.source.location())?;
        Ok(file.path().to_path_buf())
    }

    async fn file(&self, limit: Option<HeaderLimit>) -> Result<DocumentFile, LoaderError> {
        let path = self.path()?;
        let syntax = self.source.syntax();
        if !self.formats.reads(syntax) {
            return Err(LoaderError::no_format(path, syntax));
        }
        DocumentFile::open(&path, limit.map(HeaderLimit::get)).await
    }

    fn input(&self, file: DocumentFile) -> FormatInput<'a, DocumentFile> {
        // A codec that asks for one number may hold the whole document, as it
        // does for one statement that is as long as the document.
        let size = usize::try_from(file.size()).unwrap_or(usize::MAX);
        let size = NonZeroUsize::new(size).unwrap_or(NonZeroUsize::MIN);
        FormatInput::new(file, self.source.location(), self.source.syntax()).with_held_bytes(size)
    }

    pub(crate) async fn open<D: DeclarationContext + 'static>(
        &self,
        declarations: D,
    ) -> Result<OpenedDocument<DocumentItems<F::Items<DocumentFile, D>>>, LoaderError> {
        let input = self.input(self.file(None).await?);
        let opened = Box::pin(self.formats.open(input, declarations)).await;
        let (header, items) = opened.map_err(|error| self.failed(error))?.into_parts();
        let items = DocumentItems::new(items, self.source.location().clone());
        Ok(OpenedDocument::new(header, items))
    }

    pub(crate) async fn summarize(&self) -> Result<DocumentSummary<DeclarationFacts>, LoaderError> {
        let input = self.input(self.file(None).await?);
        let summary = Box::pin(self.formats.summarize(input)).await;
        summary.map_err(|error| self.failed(error))
    }

    pub(crate) async fn declared_kinds(
        &self,
        term: &Iri<String>,
    ) -> Result<EntityKinds, LoaderError> {
        let input = self.input(self.file(None).await?);
        let kinds = Box::pin(self.formats.declared_kinds(input, term)).await;
        kinds.map_err(|error| self.failed(error))
    }

    /// The name the document declares, reading at most `limit` of it.
    pub(crate) async fn name(&self, limit: HeaderLimit) -> Result<Option<OntologyId>, LoaderError> {
        let file = self.file(Some(limit)).await?;
        let watch = file.watch();
        match Box::pin(self.formats.name(self.input(file))).await {
            Ok(name) => Ok(name),
            // The codecs wrap the error of the limit in their own.
            Err(_) if watch.has_stopped() => Err(LoaderError::HeaderBeyondLimit {
                path: self.path()?,
                limit,
            }),
            Err(error) => Err(self.failed(error)),
        }
    }

    fn failed(&self, error: FormatError) -> LoaderError {
        LoaderError::format(self.source.location(), error)
    }
}
