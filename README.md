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
  ontology you want, and it finds every import by searching the project the
  file is in, through XML catalogs (the `catalog-v001.xml` files Protégé
  writes and FIBO ships) or in directories you name, picks one version of each, and returns the import graph in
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

The library contains no parser. You choose the formats, and pass them in as one
value or as a tuple. Each is a small file in your own program that connects a
codec of your choice: copy
[`functional.rs`](https://github.com/legra-ai/owl-ontology-pool/blob/main/tests/common/formats/functional.rs)
and
[`owl_xml.rs`](https://github.com/legra-ai/owl-ontology-pool/blob/main/tests/common/formats/owl_xml.rs)
for these two, or see [File formats](docs/formats.md) for the others.

<!-- excerpt of tests/first_example.rs -->
```rust,ignore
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
```

This searches the project that `file` is in, such as its Git repository, for the
ontology and everything it imports. An XML catalog can say where they are
instead: `LocalLoader::reading(formats).catalog(catalog)`.

### Which file holds this ontology?

You can also ask that alone, without loading anything:

```rust,no_run
use owl_ontology_pool::ProjectOntologies;
use owl_structural_model::{ImportIri, OntologyFormat};

# async fn run(import: ImportIri, formats: impl OntologyFormat) -> Result<(), Box<dyn std::error::Error>> {
let project = ProjectOntologies::of("shop/orders.ttl".as_ref(), formats).await?;
for ontology in project.scan().await?.candidates(&import) {
    println!("{}", ontology.path().display());
}
# Ok(())
# }
```

It reads the header of every ontology file in the Git project of
`orders.ttl`, once, and respects `.gitignore`
([details](docs/resolution.md#finding-the-ontologies-of-a-project)).

## Formats and codecs

This library depends on no codec, so it never decides which version of one you
use. A new release of a codec needs no release of this library: update the codec
in your own `Cargo.toml`. A syntax that this library does not know better than by
its file extension, such as OWL/JSON, Manchester, Notation3 or RDFa, needs no
change here either, only a format that reads it.

A file in a syntax that none of your formats reads is never skipped silently.
Opening it is `LoaderError::NoFormat`, which names the syntax and the extension,
and a scan of a project lists the file with that error.

## Cargo features

| Feature | Default | Gives |
| --- | --- | --- |
| `local-files` | yes | `LocalLoader`, `ProjectOntologies`, `XmlCatalog`, `FileLocation`, `LoaderError`: ontologies read from local files |
| `byte-digest` | yes, through `local-files` | Derives `DocumentDigest` from a byte document's fingerprint (BLAKE3) |

A plain dependency line gives you everything above:

```toml
owl-ontology-pool = "0.0"
```

### Only the pool, for your own storage

If you bring your own loader (a database, a graph store) you need no files at
all. Turn the defaults off:

```toml
owl-ontology-pool = { version = "0.0", default-features = false }
```

That leaves the generic core: `ContentPool`, `SessionRegistry`, pins,
streams, statistics and the thrash rule. It reads no file, and it does not
depend on `blake3`, `quick-xml` or Tokio's file system support (only on
Tokio's `sync` primitives). CI checks this on every change
(`scripts/test_core_dependencies.py`). See
[Reusing the pool for your own storage](docs/reuse.md).

### Failing tests hard

Thrashing is always a typed, fatal error. A test harness can ask for more:
a pool built with `PoolSettings::for_tests(budget)` panics at a thrash and
at a pin that was dropped without being released, so no test passes with
either. This is a value given when the pool is built, not a Cargo feature,
so a test build of one crate can never switch it on in another crate's
production build.

```rust
use owl_ontology_pool::{FaultResponse, InProcessPool, MemoryBudget, PoolSettings};

let pool = InProcessPool::from_config(&PoolSettings::for_tests(MemoryBudget::mebibytes(4)));
assert_eq!(pool.fault_response(), FaultResponse::Panic);
```

## Related projects

- [`owl-structural-model`](https://github.com/legra-ai/owl-structural-model):
  the OWL 2 value types and the registry and pool contracts.
- [`owl-profile-validator`](https://github.com/legra-ai/owl-profile-validator):
  checks an imports closure against the OWL 2 profiles; it can read the
  closure from this registry.

## License

Apache-2.0.
