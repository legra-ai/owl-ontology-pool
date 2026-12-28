//! One catalog file, and the catalog files read so far.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use iri_rfc3987::IriRef;
use owl_structural_model::{DocumentBytes, DocumentLocation};
use quick_xml::{Reader, XmlVersion, events::Event};
use tokio::io::AsyncReadExt;

use super::CatalogEntry;
use crate::{FileLocation, LoaderError, loader::DocumentFile};

/// What one catalog file says itself.
#[derive(Debug, Default)]
pub(super) struct CatalogFile {
    // bounded: the `uri` elements of a file of at most `MAX_BYTES`.
    entries: Vec<(String, CatalogEntry)>,
    // bounded: the `nextCatalog` elements of a file of at most `MAX_BYTES`.
    next: Vec<PathBuf>,
}

/// Catalog files by path, each read once: many catalogs of a project often
/// chain to the same one.
#[derive(Debug, Default)]
pub(crate) struct CatalogFiles {
    /// None for a file that could not be read, which was reported.
    // bounded: one per catalog file that the catalogs of a project chain to.
    read: HashMap<PathBuf, Option<Arc<CatalogFile>>>,
}

impl CatalogFiles {
    /// The catalog file at `path`. If it cannot be read, that goes to
    /// `report` the first time.
    pub(super) async fn get(
        &mut self,
        path: &Path,
        report: &mut impl FnMut(LoaderError),
    ) -> Option<Arc<CatalogFile>> {
        if let Some(read) = self.read.get(path) {
            return read.clone();
        }
        let read = match CatalogFile::read(path).await {
            Ok(file) => Some(Arc::new(file)),
            Err(error) => {
                report(error);
                None
            }
        };
        self.read.insert(path.to_path_buf(), read.clone());
        read
    }
}

impl CatalogFile {
    /// The largest catalog file that is read: 16 MiB, room for more than
    /// 100,000 entries.
    const MAX_BYTES: u64 = 16 * 1024 * 1024;

    async fn read(path: &Path) -> Result<Self, LoaderError> {
        let mut file = DocumentFile::open(path, Some(Self::MAX_BYTES)).await?;
        let limit = file.watch();
        let mut reader = file
            .open()
            .await
            .map_err(|error| LoaderError::io(path, std::io::Error::other(error)))?;
        // bounded: at most `MAX_BYTES`.
        let mut text = String::new();
        match reader.read_to_string(&mut text).await {
            Ok(_) => Self::parse(path, &text),
            Err(_) if limit.has_stopped() => Err(LoaderError::CatalogTooLarge {
                path: path.to_path_buf(),
                limit: Self::MAX_BYTES,
            }),
            Err(error) => Err(LoaderError::io(path, error)),
        }
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = &(String, CatalogEntry)> {
        self.entries.iter()
    }

    /// The catalogs it chains to.
    pub(super) fn next(&self) -> impl DoubleEndedIterator<Item = &PathBuf> {
        self.next.iter()
    }

    fn parse(path: &Path, text: &str) -> Result<Self, LoaderError> {
        let catalog: Arc<Path> = path.into();
        let mut reader = Reader::from_str(text);
        let mut read = Self::default();
        loop {
            match reader.read_event() {
                Ok(Event::Empty(element) | Event::Start(element)) => {
                    let mut attributes = Attributes::default();
                    for attribute in element.attributes() {
                        let attribute =
                            attribute.map_err(|error| LoaderError::catalog(path, error))?;
                        let value = attribute
                            .normalized_value(XmlVersion::Implicit1_0)
                            .map_err(|error| LoaderError::catalog(path, error))?
                            .into_owned();
                        attributes.set(attribute.key.local_name().as_ref(), value);
                    }
                    match element.local_name().as_ref() {
                        "uri" => {
                            if let (Some(name), Some(uri)) = (attributes.name, attributes.uri) {
                                let entry = CatalogEntry::new(&catalog, Self::file_at(path, &uri));
                                read.entries.push((name, entry));
                            }
                        }
                        "nextCatalog" => {
                            if let Some(next) = attributes.catalog {
                                read.next.push(Self::file_at(path, &next));
                            }
                        }
                        _ => {}
                    }
                }
                Ok(Event::Eof) => return Ok(read),
                Ok(_) => {}
                Err(error) => return Err(LoaderError::catalog(path, error)),
            }
        }
    }

    /// The file a reference of the catalog at `catalog` names.
    ///
    /// A reference is a URI: relative to the catalog or a `file:` URI, with
    /// special characters percent-encoded. Hand-written catalogs hold plain
    /// paths instead, with spaces for example; what is no URI is taken as a
    /// path relative to the catalog.
    fn file_at(catalog: &Path, reference: &str) -> PathBuf {
        Self::resolved(catalog, reference)
            .unwrap_or_else(|| catalog.parent().unwrap_or(Path::new(".")).join(reference))
    }

    fn resolved(catalog: &Path, reference: &str) -> Option<PathBuf> {
        let reference = IriRef::parse(reference).ok()?;
        let base = FileLocation::try_from_path(catalog).ok()?.location().ok()?;
        let resolved = reference.resolve_against(base.iri()).ok()?;
        let file = FileLocation::try_from_location(&DocumentLocation::new(resolved)).ok()?;
        Some(file.path().to_path_buf())
    }
}

/// The catalog attributes of one element.
#[derive(Default)]
struct Attributes {
    name: Option<String>,
    uri: Option<String>,
    catalog: Option<String>,
}

impl Attributes {
    fn set(&mut self, key: &str, value: String) {
        match key {
            "name" => self.name = Some(value),
            "uri" => self.uri = Some(value),
            "catalog" => self.catalog = Some(value),
            _ => {}
        }
    }
}
