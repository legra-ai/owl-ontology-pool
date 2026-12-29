---
title: Getting started
nav_order: 2
permalink: /getting-started/
---

# Getting started

## Add the dependency

```sh
cargo add owl-ontology-pool futures-util
cargo add owl-structural-model --features format
cargo add owl-functional-codec owl-xml-codec # the codecs of your choice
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

## 2. The formats that you want to read

The library contains no parser. A *format* is a small file in your program that
connects a codec. Copy the ones you need from
[`tests/common/formats`](https://github.com/legra-ai/owl-ontology-pool/tree/main/tests/common/formats),
or write one ([File formats](formats.md)). Several formats are a tuple:

```rust,ignore
let formats = (FunctionalFormat, OwlXmlFormat);
```

## 3. A loader that knows where your files are

```rust,ignore
use owl_ontology_pool::{LocalLoader, XmlCatalog};

let catalog = XmlCatalog::load("ontologies/catalog-v001.xml".as_ref()).await?;
let loader = LocalLoader::reading(formats)
    .catalog(catalog)              // checked first, in order
    .directory("ontologies/extra") // then documents found here
    .build();
```

You often need no catalog. `ProjectOntologies` finds the ontologies in the
project of a file by itself:

```rust,ignore
let project = ProjectOntologies::of("ontologies/shop.ttl".as_ref(), formats).await?;
let loader = LocalLoader::reading(formats).project(project).build();
```

See [How imports are resolved](resolution.md#finding-the-ontologies-of-a-project)
for what is searched.

## 4. One registry per session

```rust,ignore
use owl_ontology_pool::{SessionRegistry, VersionPin};

let registry = SessionRegistry::builder(pool.clone(), loader)
    .pin_version(VersionPin::new(ontology_iri, version_iri)) // optional
    .build();
```

## 5. Resolve, then read in dependency order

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
                // annotations of the ontology itself; they may arrive
                // between axioms
                DocumentItem::OntologyAnnotation(annotation) => { /* use it */ }
                DocumentItem::Axiom(axiom) => { /* use it */ }
            }
        }
    }
}
```

A component holds one ontology, or several that import one another in a
cycle. Components come imported-first; the ontology you asked for is last.

Each ontology's stream holds the annotations of the ontology itself (its
label, licence, change notes; an annotation may carry annotations of its
own) and its axioms. Do not rely on their order: Functional-Style and
OWL/XML documents put the annotations first, but in an RDF document an axiom
about the ontology's own IRI arrives between them. If you only want the
annotations, keep the items for which `DocumentItem::as_ontology_annotation`
answers and read to the end. If you only want axioms,
`DocumentItem::into_axiom` skips the rest.

## 6. Look at what the pool did

```rust,ignore
println!("{}", pool.stats());
for content in pool.contents() {
    println!("{:?}: {} loads, {} reloads", content.id(), content.loads(), content.reloads());
}
```

A *load* is a body decoded to its end for the first time, a *reload* one
decoded to its end again. Reads the pool refused, or that stopped early,
are counted apart: see [what the counters mean](memory.md#what-the-counters-mean).

## Errors you should expect

| Error | Meaning | What to do |
| --- | --- | --- |
| `RootNotFound` | The ontology you asked for has no catalog entry, file or directory document | Check the IRI, or add a catalog entry or directory |
| `ImportNotFound` | No catalog entry, file or directory document for an import | Add a catalog entry or directory. If the document states where a copy is, as OWL/JSON can, the error names that place; nothing opens it |
| `Source(AmbiguousImport)` | Several documents in your directories declare the imported IRI | Add a `VersionPin`, or a catalog entry |
| `Source(NotFoundAmongUnreadable)` | No document declares the import, but some files could not be read | Repair the files the error names; one of them may be the missing one |
| `ContentChanged` | A file changed after it was first loaded | Resolve again with a new registry |
| `Thrashing` | The program reloads the same ontology over and over | The error's report says which: `OntologyExceedsBudget` means the budget is smaller than that one ontology (raise it, or read the ontology once); `EvictedBetweenReads` means the ontology fits but the reading order keeps pushing it out (read in dependency order, or pin it). Never retry |
| `NotAdmitted` | A handle was given to a pool that never admitted it | Use the handles of this pool's own resolutions |
| `Source(NoFormat)` | None of your formats reads the syntax of the file; the error names it | Add a format for it |
| `Source(..)` | The file could not be read or parsed | See the wrapped `LoaderError` |
