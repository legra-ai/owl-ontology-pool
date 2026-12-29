//! A program that has several documents open gives each its share of the memory
//! for the axiom that is being made. An axiom that needs more is an error,
//! never left out.

#![cfg(feature = "local-files")]

mod common;

use std::{fmt::Write, num::NonZeroU64};

use common::{EX, Fixture, RdfFormat, TurtleFormat, drain, import};
use owl_ontology_pool::{LoaderError, LocalLoader, MemoryBudget, SessionRegistry};
use owl_rdf_mapping::Limits;
use owl_structural_model::{Axiom, FormatErrorKind, OntologyRegistry, RegistryError};

const CLASSES: usize = 2_000;

/// One axiom about a union of [`CLASSES`] classes.
fn large_axiom() -> Fixture {
    let fixture = Fixture::new();
    let mut text = format!(
        "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix : <{EX}a#> .\n\
         <{EX}a> a owl:Ontology .\n:A a owl:Class ;\n  \
         owl:equivalentClass [ a owl:Class ; owl:unionOf ("
    );
    for class in 0..CLASSES {
        write!(text, " :C{class}").unwrap();
    }
    text.push_str(" ) ] .\n");
    fixture.write("a.ttl", &text);
    fixture
}

#[tokio::test]
async fn each_open_document_gets_its_share_of_the_memory() {
    let fixture = large_axiom();
    let memory = MemoryBudget::mebibytes(16);
    for (documents, fits) in [(1, true), (64, false)] {
        let documents = NonZeroU64::new(documents).unwrap();
        let share = MemoryBudget::bytes(memory.limit().get() / documents);
        let format = RdfFormat::new(TurtleFormat).with_limits(Limits::within(share));
        let loader = LocalLoader::reading(format)
            .directory(fixture.path())
            .build();
        let registry = SessionRegistry::builder(common::pool(memory), loader).build();
        let resolution = registry.resolve(&import("a")).await.unwrap();
        let mut members = resolution.graph().root_component().members();
        let items = registry.items(members.next().unwrap()).await.unwrap();
        if fits {
            let axioms = drain(items).await;
            let whole = |axiom: &Axiom| matches!(axiom, Axiom::EquivalentClasses { .. });
            assert!(axioms.iter().any(whole), "{axioms:?}");
            continue;
        }
        let failure = first_failure(items).await;
        let RegistryError::Source(LoaderError::Format(document)) = &failure else {
            panic!("{failure:?}");
        };
        assert_eq!(document.error().kind(), FormatErrorKind::Limit);
        assert!(failure.to_string().contains("a.ttl"), "{failure}");
    }
}

async fn first_failure<T, E>(
    mut items: impl futures_util::Stream<Item = Result<T, E>> + Unpin,
) -> E {
    loop {
        let item = futures_util::StreamExt::next(&mut items).await;
        if let Err(error) = item.expect("the axiom does not fit") {
            return error;
        }
    }
}
