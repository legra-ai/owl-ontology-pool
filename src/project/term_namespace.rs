//! Which ontology IRI a term's own IRI suggests.

use iri_rfc3987::Iri;
use owl_structural_model::ImportIri;

/// The namespace of a term: its IRI up to the `#`, or without one up to the
/// last `/`.
pub(super) struct TermNamespace;

impl TermNamespace {
    /// The IRIs an ontology that defines `term` may have, the longest first:
    /// the namespace with and without the character it ends in.
    pub(super) fn of(term: &Iri<String>) -> impl Iterator<Item = ImportIri> {
        let term = term.as_str();
        term.find('#')
            .or_else(|| term.rfind('/'))
            .into_iter()
            .flat_map(|end| [&term[..=end], &term[..end]])
            .filter_map(|namespace| Iri::parse_owned(namespace.to_owned()).ok())
            .map(ImportIri::new)
    }
}

#[cfg(test)]
mod tests {
    use iri_rfc3987::Iri;

    use super::TermNamespace;

    fn of(term: &str) -> Vec<String> {
        TermNamespace::of(&Iri::parse_owned(term.to_owned()).unwrap())
            .map(|it| it.iri().as_str().to_owned())
            .collect()
    }

    #[test]
    fn the_namespace_ends_at_the_hash_or_the_last_slash() {
        assert_eq!(
            of("http://ex.org/o#C"),
            ["http://ex.org/o#", "http://ex.org/o"]
        );
        assert_eq!(
            of("http://ex.org/o/C"),
            ["http://ex.org/o/", "http://ex.org/o"]
        );
        assert_eq!(
            of("http://ex.org/o/#C"),
            ["http://ex.org/o/#", "http://ex.org/o/"]
        );
        // A slash in the local name does not move the end.
        assert_eq!(
            of("http://ex.org/o#a/b"),
            ["http://ex.org/o#", "http://ex.org/o"]
        );
        assert_eq!(of("urn:example:C"), [""; 0]);
    }
}
