---
title: Getting started
nav_order: 2
permalink: /getting-started/
---

# Getting started

## Add the dependency

```sh
cargo add owl-ontology-pool owl-structural-model futures-util
```

What you read from an ontology are values of
`owl_structural_model::DocumentItem`: an annotation of the ontology itself
(`Annotation`) or an axiom (`Axiom`). The traits you call
(`OntologyRegistry`, `OntologyPool`, `OntologyPin`) also come from
`owl-structural-model`.

Everything is `async`. The library uses Tokio's file system functions, so
run it on a [Tokio](https://tokio.rs) runtime.

## 1. One pool for the whole program

```rust
use owl_ontology_pool::{InProcessPool, MemoryBudget};

let pool = InProcessPool::new(MemoryBudget::mebibytes(512));
```

Clone the pool to share it; every clone is the same pool. There is no
global pool: pass it to whatever needs it.

## 2. A loader that knows where your files are

```rust,ignore
use owl_ontology_pool::{LocalLoader, XmlCatalog};

let catalog = XmlCatalog::load("ontologies/catalog-v001.xml".as_ref()).await?;
let loader = LocalLoader::builder()
    .catalog(catalog)              // checked first, in order
    .directory("ontologies/extra") // then documents found here
    .build();
```

## 3. One registry per session

```rust,ignore
use owl_ontology_pool::{SessionRegistry, VersionPin};

let registry = SessionRegistry::builder(pool.clone(), loader)
    .pin_version(VersionPin::new(ontology_iri, version_iri)) // optional
    .build();
```

## 4. Resolve, then read in dependency order

```rust,ignore
use futures_util::StreamExt;
use owl_structural_model::{DocumentItem, ImportIri, OntologyRegistry};

let resolution = registry.resolve(&ImportIri::new(root_iri)).await?;
for finding in resolution.diagnostics() {
    eprintln!("{finding:?}"); // for example a DivergentOntology
}
for component in resolution.graph().components_in_dependency_order() {
    for ontology in component.members() {
        let mut items = registry.items(ontology).await?;
        while let Some(item) = items.next().await {
            match item? {
                // the ontology's own annotations come first
                DocumentItem::OntologyAnnotation(annotation) => { /* use it */ }
                DocumentItem::Axiom(axiom) => { /* use it */ }
            }
        }
    }
}
```

A component holds one ontology, or several that import one another in a
cycle. Components come imported-first; the ontology you asked for is last.

Each ontology's stream starts with the annotations of the ontology itself
(its label, licence, change notes; an annotation may carry annotations of
its own), followed by its axioms. If you only want the annotations, stop
pulling at the first axiom: nothing after it is decoded. If you only want
axioms, `DocumentItem::into_axiom` skips the rest.

## 5. Look at what the pool did

```rust,ignore
println!("{}", pool.stats());
for content in pool.contents() {
    println!("{:?}: {} loads, {} reloads", content.id(), content.loads(), content.reloads());
}
```

## Errors you should expect

| Error | Meaning | What to do |
| --- | --- | --- |
| `RootNotFound` | The ontology you asked for has no catalog entry, file or directory document | Check the IRI, or add a catalog entry or directory |
| `ImportNotFound` | No catalog entry, file or directory document for an import | Add a catalog entry or directory |
| `Source(AmbiguousImport)` | Several documents in your directories declare the imported IRI | Add a `VersionPin`, or a catalog entry |
| `ContentChanged` | A file changed after it was first loaded | Resolve again with a new registry |
| `Thrashing` | The program reloads the same ontology over and over | Read in dependency order; raise the budget. Never retry |
| `Source(..)` | The file could not be read or parsed | See the wrapped `LoaderError` |
