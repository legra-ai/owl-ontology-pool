//! What a format did not read of a document reaches every session, not only
//! the one that reads the document first.

#![cfg(feature = "local-files")]

mod common;

use common::{EX, Fixture, FunctionalFormat, import, pool};
use owl_ontology_pool::{InProcessPool, LocalLoader, MemoryBudget, SessionRegistry};
use owl_structural_model::{
    DeclarationContext, DocumentBytes, DocumentSyntax, FormatError, FormatInput, NoDeclarations,
    OntologyFormat, OntologyLoader, OntologyRegistry, OpenedDocument, PassedOver,
    RegistryDiagnostic,
};

/// Reads Functional-Style Syntax and says that it left three statements out.
#[derive(Clone, Copy)]
struct Partly;

const LEFT: PassedOver = PassedOver::NOTHING.with_named_graph_statements(3);

impl OntologyFormat for Partly {
    type Items<S, D>
        = <FunctionalFormat as OntologyFormat>::Items<S, D>
    where
        S: DocumentBytes + 'static,
        D: DeclarationContext + 'static;

    fn reads(&self, syntax: DocumentSyntax) -> bool {
        FunctionalFormat.reads(syntax)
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
        let opened = FunctionalFormat.open(input, declarations).await?;
        Ok(opened.with_passed_over(LEFT))
    }
}

/// An ontology that imports another one.
fn shop() -> Fixture {
    let fixture = Fixture::new();
    fixture.functional("shop.ofn", "shop", None, &["sales"], &["Customer"]);
    fixture.functional("sales.ofn", "sales", None, &[], &["Order"]);
    fixture
}

fn session(fixture: &Fixture, pool: &InProcessPool) -> SessionRegistry<LocalLoader<Partly>> {
    let loader = LocalLoader::reading(Partly)
        .directory(fixture.path())
        .build();
    SessionRegistry::builder(pool.clone(), loader).build()
}

/// The ontologies that `session` reports, with what was not read of each.
async fn reported(session: &SessionRegistry<LocalLoader<Partly>>) -> Vec<(String, PassedOver)> {
    let resolution = session.resolve(&import("shop")).await.unwrap();
    resolution
        .diagnostics()
        .map(|diagnostic| match diagnostic {
            RegistryDiagnostic::PassedOver {
                ontology,
                passed_over,
            } => {
                let iri = ontology.id().ontology_iri().expect("a name");
                (iri.as_str().to_owned(), *passed_over)
            }
            other => panic!("unexpected: {other:?}"),
        })
        .collect()
}

/// The first session reads the documents. The second finds them in the pool,
/// and the first finds them in its own pins when it resolves again.
#[tokio::test]
async fn every_session_hears_what_was_not_read() {
    let fixture = shop();
    let pool = pool(MemoryBudget::mebibytes(16));
    let expected = [(format!("{EX}sales"), LEFT), (format!("{EX}shop"), LEFT)];
    let first = session(&fixture, &pool);
    assert_eq!(reported(&first).await, expected);
    assert_eq!(reported(&first).await, expected);
    assert_eq!(reported(&session(&fixture, &pool)).await, expected);
}

/// The loader's own functions say it too, for a program without a registry.
#[tokio::test]
async fn an_opened_document_and_its_summary_say_it() {
    let fixture = shop();
    let loader = LocalLoader::reading(Partly)
        .directory(fixture.path())
        .build();
    let source = loader.locate(&import("sales")).await.unwrap().unwrap();
    let opened = loader.open(&source, NoDeclarations).await.unwrap();
    assert_eq!(opened.passed_over(), LEFT);
    let summary = loader.summarize(&source).await.unwrap();
    assert_eq!(summary.passed_over(), LEFT);
}
