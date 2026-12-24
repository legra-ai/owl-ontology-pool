//! `catalog-v001.xml`: ontology IRIs mapped to local files.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use iri_rfc3987::IriRef;
use owl_structural_model::{DocumentLocation, ImportIri};
use quick_xml::{Reader, XmlVersion, events::Event};

use crate::{FileLocation, LoaderError};

/// The most `nextCatalog` hops followed from one catalog.
const MAX_CATALOG_DEPTH: usize = 16;

/// An OASIS XML catalog: `<uri name="ontology IRI" uri="file"/>` entries,
/// where `file` is relative to the catalog or a `file:` URI, plus the entries of
/// every `<nextCatalog catalog=".."/>` it chains to.
///
/// Earlier entries win over later ones and over chained catalogs, as in the
/// OASIS resolution order.
#[derive(Debug, Clone, Default)]
pub struct XmlCatalog {
    // bounded: one entry per ontology document the catalog lists.
    entries: HashMap<String, PathBuf>,
}

impl XmlCatalog {
    /// Read a catalog file and the catalogs it chains to.
    ///
    /// # Errors
    ///
    /// Returns [`LoaderError::Io`] when a catalog cannot be read and
    /// [`LoaderError::Catalog`] when it is not well-formed XML or chains
    /// deeper than 16 catalogs.
    pub async fn load(path: &Path) -> Result<Self, LoaderError> {
        let mut catalog = Self::default();
        // bounded: the chain of catalogs still to read, at most 16 deep.
        let mut pending = vec![(path.to_path_buf(), 0)];
        while let Some((path, depth)) = pending.pop() {
            if depth > MAX_CATALOG_DEPTH {
                return Err(LoaderError::catalog(&path, "nextCatalog chain is too deep"));
            }
            let text = tokio::fs::read_to_string(&path)
                .await
                .map_err(|error| LoaderError::io(&path, error))?;
            let chained = catalog.read(&path, &text)?;
            pending.extend(chained.into_iter().rev().map(|next| (next, depth + 1)));
        }
        Ok(catalog)
    }

    /// The local file an import IRI is mapped to.
    #[must_use]
    pub fn resolve(&self, import: &ImportIri) -> Option<&Path> {
        self.entries
            .get(import.iri().as_str())
            .map(PathBuf::as_path)
    }

    /// The number of mapped IRIs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when the catalog maps nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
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

    /// Add the `uri` entries of one catalog file; return its chained catalogs.
    fn read(&mut self, path: &Path, text: &str) -> Result<Vec<PathBuf>, LoaderError> {
        let mut reader = Reader::from_str(text);
        // bounded: the nextCatalog elements of one catalog file.
        let mut chained = Vec::new();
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
                                self.entries
                                    .entry(name)
                                    .or_insert_with(|| Self::file_at(path, &uri));
                            }
                        }
                        "nextCatalog" => {
                            if let Some(next) = attributes.catalog {
                                chained.push(Self::file_at(path, &next));
                            }
                        }
                        _ => {}
                    }
                }
                Ok(Event::Eof) => return Ok(chained),
                Ok(_) => {}
                Err(error) => return Err(LoaderError::catalog(path, error)),
            }
        }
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
