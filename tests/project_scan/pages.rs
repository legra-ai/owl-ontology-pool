//! HTML pages and files whose format nobody gave.

use owl_ontology_pool::{LoaderError, LocalLoader, ProjectDiagnostic, ProjectOntologies};
use owl_structural_model::{
    DeclarationContext, DocumentBytes, DocumentSyntax, FormatError, FormatInput, ImportIri,
    OntologyFormat, OntologyLoader, OpenedDocument,
};

use super::{
    common::{EX, Fixture, Formats, FunctionalFormat, formats, import},
    files, ontology,
};

/// Reads "RDFa": enough to see whether a page is read at all.
#[derive(Debug, Clone, Copy)]
struct PageFormat;

impl OntologyFormat for PageFormat {
    type Items<S, D>
        = <FunctionalFormat as OntologyFormat>::Items<S, D>
    where
        S: DocumentBytes + 'static,
        D: DeclarationContext + 'static;

    fn reads(&self, syntax: DocumentSyntax) -> bool {
        syntax == DocumentSyntax::Rdfa
    }

    async fn open<S, D>(
        &self,
        input: FormatInput<'_, S>,
        declarations: D,
    ) -> Result<OpenedDocument<Self::Items<S, D>>, FormatError>
    where
        S: DocumentBytes + 'static,
        D: DeclarationContext + 'static,
    {
        FunctionalFormat.open(input, declarations).await
    }
}

fn with_pages() -> (Formats, PageFormat) {
    (formats(), PageFormat)
}

#[tokio::test]
async fn a_scan_passes_over_pages_and_a_named_page_is_read() {
    let fixture = Fixture::new();
    ontology(&fixture, "a.ofn", "a");
    for name in ["page.html", "page.HTM", "page.xhtml"] {
        ontology(&fixture, name, "page");
    }
    let project = ProjectOntologies::within(fixture.path(), with_pages());
    let scan = project.scan().await.unwrap();
    assert_eq!(files(&fixture, &scan), ["a.ofn"]);
    assert_eq!(scan.diagnostics().len(), 0);

    let page = fixture.path().join("page.html");
    let location = owl_ontology_pool::FileLocation::try_from_path(&page)
        .and_then(|file| file.location())
        .unwrap();
    let named = ImportIri::new(location.iri().clone());
    let loader = LocalLoader::reading(with_pages()).project(project).build();
    let source = loader.locate(&named).await.unwrap().unwrap();
    assert_eq!(source.syntax(), DocumentSyntax::Rdfa);
    let summary = loader.summarize(&source).await.unwrap();
    assert_eq!(
        summary.header().id().ontology_iri().unwrap().as_str(),
        format!("{EX}page")
    );
}

#[tokio::test]
async fn a_catalog_can_name_a_page() {
    let fixture = Fixture::new();
    ontology(&fixture, "docs/page.html", "page");
    fixture.write(
        "catalog-v001.xml",
        &format!(
            "<catalog xmlns=\"urn:oasis:names:tc:entity:xmlns:xml:catalog\">\
             <uri name=\"{EX}page\" uri=\"docs/page.html\"/></catalog>"
        ),
    );
    let project = ProjectOntologies::within(fixture.path(), with_pages());
    let loader = LocalLoader::reading(with_pages()).project(project).build();
    let source = loader.locate(&import("page")).await.unwrap().unwrap();
    assert_eq!(source.syntax(), DocumentSyntax::Rdfa);
}

#[tokio::test]
async fn a_file_without_a_format_is_reported_with_its_format_and_extension() {
    let fixture = Fixture::new();
    ontology(&fixture, "a.ofn", "a");
    let turtle = fixture.write("b.ttl", "# not read\n");
    let project = ProjectOntologies::within(fixture.path(), FunctionalFormat);
    let scan = project.scan().await.unwrap();
    assert_eq!(files(&fixture, &scan), ["a.ofn"]);
    let found: Vec<_> = scan.diagnostics().collect();
    let [ProjectDiagnostic::Document { path, error }] = found.as_slice() else {
        panic!("expected one document, got {found:?}");
    };
    assert_eq!(**path, *turtle);
    assert!(matches!(
        error,
        LoaderError::NoFormat { syntax: DocumentSyntax::Turtle, extension, .. } if extension == ".ttl"
    ));
    assert_eq!(
        error.to_string(),
        format!(
            "no format for Turtle (.ttl) was given: {}",
            turtle.display()
        )
    );
}
