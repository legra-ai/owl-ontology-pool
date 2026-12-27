//! What an RDF document declares one term as.

use std::path::Path;

use iri_rfc3987::Iri;
use owl_structural_model::{DocumentLocation, DocumentSyntax, EntityKinds};
use rdf_structural_model::{Subject, Term};

use super::{read::TripleReader, vocabulary::DeclarationType};
use crate::{LoaderError, loader::document_file::DocumentFile};

/// Reads the declarations of one term (Mapping Table 7).
pub(in crate::loader) struct RdfTerm;

impl RdfTerm {
    pub(in crate::loader) async fn read(
        path: &Path,
        location: &DocumentLocation,
        syntax: DocumentSyntax,
        term: &Iri<String>,
    ) -> Result<EntityKinds, LoaderError> {
        let file = DocumentFile::open(path, None).await?;
        let mut triples = TripleReader::open(file, location, syntax)?;
        let mut kinds = EntityKinds::empty();
        while let Some(triple) = triples.next(location).await? {
            if let (Subject::Iri(subject), Term::Iri(object)) = (triple.subject(), triple.object())
                && subject == term
                && triple.predicate().as_str() == DeclarationType::RDF_TYPE
                && let Some(kind) = DeclarationType::kind_of(object.as_str())
            {
                kinds = kinds.with(kind);
            }
        }
        Ok(kinds)
    }
}
