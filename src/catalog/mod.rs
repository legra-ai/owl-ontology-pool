//! OASIS XML catalogs, as Protégé writes and FIBO ships them.

mod entry;
mod xml_catalog;

pub(crate) use entry::CatalogEntry;
pub use xml_catalog::XmlCatalog;
