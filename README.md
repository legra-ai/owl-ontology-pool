# owl-ontology-pool

**Load an ontology together with everything it imports, keep each one in
memory only once, and stay within a memory limit you choose.**

An OWL ontology rarely stands alone. It *imports* other ontologies, which
import others in turn: the full set is called the *imports closure*. A tool
that checks or edits an ontology usually needs that whole closure, and
closures get large. The [Financial Industry Business
Ontology](https://github.com/edmcouncil/fibo) alone is close to two hundred
documents.

This Rust library does two jobs:

- A **registry** answers *which ontologies are in play*. Give it the
  ontology you want, and it finds every import through XML catalogs (the
  `catalog-v001.xml` files Protégé writes and FIBO ships) or by searching
  directories, picks one version of each, and returns the import graph in
  the order you should read it.
- A **pool** answers *where their statements live while you work*. It keeps
  each ontology's statements in memory at most once, even when ten editor
  tabs or validation runs use the same one. When memory runs short it
  *evicts* ontologies nobody is reading, keeping only a small stub, and loads
  them again the moment someone asks.

It is the reference implementation of the registry and pool contracts
published in [`owl-structural-model`](https://crates.io/crates/owl-structural-model)
(see that crate's `docs/ontology-registry.md`).

## Where to start

| If you want to… | Read |
| --- | --- |
| Understand the terms (imports closure, eviction, pin, thrashing) | [Concepts in plain language](docs/concepts.md) |
| Call the library from Rust | [Getting started](docs/getting-started.md) |
| Know how memory, eviction and reloading behave | [How the pool manages memory](docs/memory.md) |
| Know how imports and versions are chosen | [How imports are resolved](docs/resolution.md) |
| See which file formats load and how | [File formats](docs/formats.md) |
| Know what this does *not* promise | [Standards and limits](docs/limits.md) |
| Build a pool for ontologies that are not files (a database, a graph store) | [Reusing the pool for your own storage](docs/reuse.md) |

## In one paragraph

Create one `InProcessPool` per program with a `MemoryBudget`, and one
`SessionRegistry` per session over a clone of that pool and a `LocalLoader`.
`resolve` returns the import graph; read its components in dependency order
with `items`, which hands you a stream you pull one item at a time: each
ontology's own annotations and its axioms, in the order of the document.
Every operation is `async`, because any ontology may have been evicted and
must be loaded again before you can read it. Identical documents share
memory across registries, a reloaded document is checked against the
content it had before, and a program that reloads the same ontology over and
over is stopped with a clear `Thrashing` error instead of running forever.

```rust,no_run
use futures_util::StreamExt;
use owl_ontology_pool::{InProcessPool, LocalLoader, MemoryBudget, SessionRegistry, XmlCatalog};
use owl_structural_model::{DocumentItem, ImportIri, OntologyRegistry};

# async fn run() -> Result<(), Box<dyn std::error::Error>> {
let pool = InProcessPool::new(MemoryBudget::mebibytes(256));
let catalog = XmlCatalog::load("fibo/catalog-v001.xml".as_ref()).await?;
let loader = LocalLoader::builder().catalog(catalog).build();
let registry = SessionRegistry::builder(pool.clone(), loader).build();

let root = ImportIri::new(iri_rfc3987::Iri::parse_owned(
    "https://spec.edmcouncil.org/fibo/ontology/FND/Agreements/Contracts/".to_owned(),
).map_err(|(error, _)| error)?);
let resolution = registry.resolve(&root).await?;
for component in resolution.graph().components_in_dependency_order() {
    for ontology in component.members() {
        let mut items = registry.items(ontology).await?;
        while let Some(item) = items.next().await {
            match item? {
                DocumentItem::OntologyAnnotation(_annotation) => {}
                DocumentItem::Axiom(_axiom) => {}
            }
        }
    }
}
println!("{}", pool.stats());
# Ok(())
# }
```

## Cargo features

| Feature | Default | Reads |
| --- | --- | --- |
| `rdf-xml` | yes | RDF/XML (`.rdf`, `.owl`), via `rdf-xml-codec` and `owl-rdf-mapping` |
| `turtle` | yes | Turtle (`.ttl`) and N-Triples (`.nt`), via `rdf-turtle-codec` and `owl-rdf-mapping` |
| `json-ld` | yes | JSON-LD (`.jsonld`), via `rdf-jsonld-codec` and `owl-rdf-mapping` |
| `owl-functional` | yes | OWL Functional-Style Syntax (`.ofn`), via `owl-functional-codec` |
| `owl-xml` | yes | OWL/XML (`.owx`), via `owl-xml-codec` |
| `test-assertions` | no | Panics on thrashing and on pins released only by `Drop`, for test builds |

## Related projects

- [`owl-structural-model`](https://github.com/legra-ai/owl-structural-model):
  the OWL 2 value types and the registry and pool contracts.
- [`owl-profile-validator`](https://github.com/legra-ai/owl-profile-validator):
  checks an imports closure against the OWL 2 profiles; it can read the
  closure from this registry.

## License

Apache-2.0.
