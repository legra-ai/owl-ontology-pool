//! OASIS XML catalogs, as Protégé writes and FIBO ships them.

mod entry;
mod file;
mod locator;
mod xml_catalog;

pub(crate) use entry::CatalogEntry;
pub(crate) use file::CatalogFiles;
pub use xml_catalog::XmlCatalog;
