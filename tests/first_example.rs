//! The first example of the README.

#![cfg(feature = "local-files")]

mod common;

use std::{error::Error, path::Path};

use common::{EX, Fixture, FunctionalFormat, OwlXmlFormat, import};
use futures_util::StreamExt;
use owl_ontology_pool::{
    InProcessPool, LocalLoader, MemoryBudget, ProjectOntologies, SessionRegistry,
};
use owl_structural_model::{DocumentItem, ImportIri, OntologyRegistry};

async fn count_axioms(file: &Path, ontology: ImportIri) -> Result<usize, Box<dyn Error>> {
    let formats = (FunctionalFormat, OwlXmlFormat);
    let project = ProjectOntologies::of(file, formats).await?;
    let loader = LocalLoader::reading(formats).project(project).build();
    let pool = InProcessPool::new(MemoryBudget::mebibytes(256));
    let registry = SessionRegistry::builder(pool, loader).build();

    let resolution = registry.resolve(&ontology).await?;
    let mut axioms = 0;
    for component in resolution.graph().components_in_dependency_order() {
        for ontology in component.members() {
            let mut items = registry.items(ontology).await?;
            while let Some(item) = items.next().await {
                if let DocumentItem::Axiom(_) = item? {
                    axioms += 1;
                }
            }
        }
    }
    Ok(axioms)
}

#[tokio::test]
async fn the_example_reads_two_formats() {
    let fixture = Fixture::new();
    let root = fixture.functional("shop.ofn", "shop", None, &["base"], &["Order"]);
    fixture.write(
        "base.owx",
        &format!(
            "<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"{EX}base\">\
             <Declaration><Class IRI=\"{EX}Thing\"/></Declaration></Ontology>"
        ),
    );
    assert_eq!(count_axioms(&root, import("shop")).await.unwrap(), 2);
}
