---
title: Reusing the pool for your own storage
nav_order: 7
permalink: /reuse/
---

# Reusing the pool for your own storage

## In plain language

This crate started as a pool for ontology *files*: it identifies a file by a
hash of its bytes, decodes it into memory, and throws the decoded copy away
when memory runs short. Everything except the first part of that sentence
has nothing to do with files. Sharing one decoded copy between readers,
keeping to a memory budget, evicting, reloading, checking that what is
reloaded is still the same thing, and stopping a program that reloads in
circles are the same whether an ontology is a file, a row in a database or
a graph in a graph store.

So the pool is written once, as `ContentPool<C, D>`, and you choose two
things:

- **`C`: how you identify content.** For files that is a digest of the
  bytes. For a graph store it may be "this graph at this commit". Any type
  works that can be compared, ordered, hashed and printed.
- **`D`: what a stub keeps to answer "what does this ontology declare?"**
  For files that is a table in memory. For a database it is nothing at
  all: the pool asks your loader when it needs the answer.

`InProcessPool`, the pool the rest of this documentation describes, is
simply `ContentPool<DocumentDigest, DeclarationFacts>`.

You do **not** write any of the pool. You write a *loader* for your storage,
and the pool does the rest.

## What to depend on

The file loader and the XML catalog are Cargo features, on by default. For your
own storage you need neither:

```toml
owl-ontology-pool = { version = "0.0", default-features = false }
```

What is left is the generic core. It reads no file and does not depend on
`blake3`, `quick-xml` or Tokio's file system support. The repository's CI
checks that on every change.

## What you write

An `OntologyLoader` (the trait is in `owl-structural-model`) with four
required methods and one optional one, all `async`:

| Method | What it does for your storage |
| --- | --- |
| `locate` | Turn an import IRI into a `DocumentSource`. For a stored graph the syntax is `DocumentSyntax::StoredGraph` |
| `fingerprint` | Say which content is at that source now, without decoding it. Its return type is yours: name it as `type Fingerprint` |
| `summarize` | Return the header (ontology IRI, version IRI, imports) and the document's declarations. The declarations' type is yours too: name it as `type Declarations` |
| `open` | Return the header and a stream of the body, decoded under the declaration context you are given |
| `declarations` (optional) | Give the document's declarations again, without the header. If you leave it out, it calls `summarize`. Write it when your storage can answer without reading the header |

Two type choices connect the loader to the pool:

- `ContentPool<C, D>` accepts your loader when `C` can be made from your
  `Fingerprint` and `D` from your `Declarations`. If your loader's
  fingerprint *is* your content identity and its declarations *are* what
  the stub should keep, name the same types and there is nothing more to
  write.
- If they differ, implement `FromFingerprint<YourFingerprint> for C` (and
  `From<YourDeclarations> for D`). `DocumentDigest` does exactly this for
  the stock `SourceFingerprint` of byte documents.

The compiler checks the match. A loader that does not fit a pool does not
compile with it; there is no byte encoding to agree on and no run-time
"wrong kind of fingerprint" error.

## Where the declarations live

A document read as RDF cannot be decoded alone: whether an IRI is a class
or a property may be declared in an ontology it imports. So the pool must
be able to ask "what does this imported ontology declare?" long after that
ontology's body was evicted. You choose where the answer lives, with `D`:

| `D` | What a stub keeps | Who answers a lookup | Suits |
| --- | --- | --- | --- |
| A `DeclarationContext`, such as `DeclarationFacts` | The lookup your `summarize` returned, for as long as the pool lives | The stub | Files: there is nothing else to ask |
| `LoaderDeclarations` | Nothing | Your loader, asked again each time a context is built | A store that can answer the question itself |

With `LoaderDeclarations` a stub holds the content identity and the header
and nothing else. That matters twice over for a store. No stub keeps a
reader of your store open for the life of the pool. And the pool's type
does not mention your store's type, so a store that is a type parameter of
your loader does not become a type parameter of the pool and of everything
that holds it.

When the pool builds a context this way, it first asks your loader for the
fingerprint of each ontology of the scope and compares it with the stub.
If a graph has moved on, you get `ContentChanged` rather than declarations
of something other than what was admitted.

## A worked example: a pool over a store

This is the shape a second, independent implementation of the contracts
took, over a graph store. The code below is cut from
`tests/store_backed.rs` in this repository, which compiles and runs with
`default-features = false`; a script in CI keeps this page and that file
the same.

**The identity is composite**: one graph at one immutable commit. It is
not a digest and it is not 32 bytes.

<!-- excerpt of tests/store_backed.rs -->
```rust,ignore
/// One graph at one immutable commit: the content identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct GraphAtCommit {
    commit: u64,
    graph: u64,
}
```

**The loader's fingerprint is that identity**, so nothing is converted or
encoded, and its declarations are a reference into the store:

<!-- excerpt of tests/store_backed.rs -->
```rust,ignore
type Error = Infallible;
// The store already identifies content: the fingerprint is the identity.
type Fingerprint = GraphAtCommit;
type Declarations = GraphDeclarations<S>;
type Items<D: DeclarationContext + 'static> =
    BoxStream<'static, Result<DocumentItem, Infallible>>;
```

<!-- excerpt of tests/store_backed.rs -->
```rust,ignore
/// The declarations of one stored graph: a reader of the store and the
/// graph's number. It lives as long as the scope's context that asked for
/// it, never on a stub.
struct GraphDeclarations<S> {
    store: Arc<S>,
    graph: u64,
}

impl<S: GraphStore> DeclarationContext for GraphDeclarations<S> {
    async fn declared_kinds(
        &self,
        entity: &Iri<String>,
    ) -> Result<EntityKinds, DeclarationLookupError> {
        let declared = self.store.declares(self.graph, entity.as_str()).await;
        Ok(if declared {
            EntityKinds::empty().with(EntityKind::Class)
        } else {
            EntityKinds::empty()
        })
    }
}
```

**The loader gives that reference again when asked.** Building it costs
nothing, so it does not read the header a second time:

<!-- excerpt of tests/store_backed.rs -->
```rust,ignore
// The pool asks for this when it builds a scope's context. A reference
// costs nothing to build, so the header is not read again.
async fn declarations(
    &self,
    source: &DocumentSource,
) -> Result<GraphDeclarations<S>, Infallible> {
    Ok(GraphDeclarations {
        store: Arc::clone(&self.store),
        graph: Self::graph(source),
    })
}
```

**The pool is one line**, and the store's type `S` is nowhere in it:

<!-- excerpt of tests/store_backed.rs -->
```rust,ignore
/// The pool: keyed by the composite identity, with stubs that keep no
/// declarations. The store's type does not appear.
type GraphPool = ContentPool<GraphAtCommit, LoaderDeclarations>;
```

The test then shows three things: an axiom of one graph is typed from a
declaration looked up in the graph it imports; after the session is dropped
the pool still holds both stubs and *no* reference to the store; and one
pool serves two loaders over stores of different types.

`tests/generic_pool.rs` runs the behaviours the file pool is tested for
(sharing, eviction, reload, changed content, thrashing) against a
store-backed loader whose stubs *keep* a reference: the other choice of `D`.

## Naming your own types

A type alias of `ContentPool<…>` or `SessionRegistry<…>` cannot be given
constructors of its own in your crate: Rust does not allow methods on
another crate's type. You do not need them. Both types have constructors
that are reachable through an alias and take *your* configuration.

Implement `PoolConfig` for your configuration type:

<!-- excerpt of tests/store_backed.rs -->
```rust,ignore
/// The application's own configuration.
struct AppConfig {
    ontology_cache_mebibytes: u64,
}

impl PoolConfig for AppConfig {
    fn memory_budget(&self) -> MemoryBudget {
        MemoryBudget::mebibytes(self.ontology_cache_mebibytes)
    }
}
```

Then `GraphPool::from_config(&config)` builds the pool, and
`SessionRegistry::new(pool, loader)` (or `SessionRegistry::builder(pool,
loader).pin_versions(pins).build()`) builds a registry. No extension trait
and no helper function.

If you want a type with your own name and your own methods, wrap the pool
in a newtype. It does not have to implement any trait of the contracts: it
owns the pool and hands out registries over a clone of it (a clone is the
same pool).

<!-- excerpt of tests/store_backed.rs -->
```rust,ignore
/// The application's own named type: a newtype that owns the pool and
/// hands out sessions. No trait of the contracts is implemented for it.
#[derive(Clone)]
struct OntologyCache(GraphPool);

impl OntologyCache {
    fn new(config: &AppConfig) -> Self {
        Self(GraphPool::from_config(config))
    }

    /// One session over `store`, sharing this cache's memory.
    fn session<S: GraphStore>(&self, store: &Arc<S>) -> SessionRegistry<GraphLoader<S>, GraphPool> {
        let loader = GraphLoader {
            store: Arc::clone(store),
        };
        SessionRegistry::new(self.0.clone(), loader)
    }
}
```

`PoolSettings` is the ready-made configuration when you have none of your
own, and `PoolSettings::for_tests(budget)` is the one for test harnesses:
such a pool panics at a thrash and at a pin dropped without release.

## What you get

All of this is the pool's, unchanged, for any `C` and `D`:

- one decoded copy per content (and, for RDF, per declaration context),
  shared by every registry over the pool;
- concurrent readers of one content share one load;
- a memory budget, with least-recently-used eviction to stubs, never of a
  pinned ontology or one being read;
- an ontology larger than the budget is streamed through, never held whole;
- reloading through your loader, with the content identity checked first
  (`ContentChanged` before anything is decoded);
- thrash detection, with an error that names the ontology, the reloads, the
  window and the budget;
- `SessionRegistry`: import resolution, version pins, the import graph and
  the declaration scope of each ontology. It is generic over the pool too,
  `SessionRegistry<L, P>`, and uses the pool only through the
  `OntologyPool` contract.

## What is public and what is not

**Public, and meant to be built on:**

| Item | Role |
| --- | --- |
| `ContentPool<C, D>` | The pool. `new`, `from_config`, `budget`, `fault_response`, `stats`, `contents`, and the `OntologyPool` contract |
| `PoolConfig`, `PoolSettings`, `FaultResponse` | What a pool is built from: your configuration type, or the ready-made one; and what the pool does at a thrash or a forgotten pin |
| `StubDeclarations`, `LoaderDeclarations`, `LoaderLookup` | What `D` can be: any `DeclarationContext`, or the marker for "ask the loader"; and the lookup the loader then gives |
| `ContentKey` | The bounds a content identity needs, under one name. Implemented for you |
| `InProcessPool`, `DocumentDigest` | The instantiation for byte documents, and its identity |
| `PoolPin<C, D>`, `PoolItems<'p, E, C>` | The pin and the body stream the pool hands out |
| `ScopeDeclarations<D>`, `ContextIdentity`, `ForeignDeclarations` | The declaration context of a scope of stubs, its identity, and the error for a context handed to a pool that did not build it |
| `PoolStats`, `ContentReport<C>` | Counters, and one row per content |
| `ThrashPolicy` | The constants of the thrash rule |
| `SessionRegistry<L, P>`, `SessionRegistryBuilder<L, P>`, `VersionPin` | The registry, over any pool. `new`, or `builder` with `pin_version` / `pin_versions` |
| `ApproxBytes`, `MemoryBudget` | Re-exported from `owl-structural-model`, where the contracts use them |

**Internal, and free to change:** how a load in flight is shared between
readers, how the filling and following readers work, the eviction plan, the
key a decoded copy is stored under, how an item's size is measured and the
thrash monitor's history. None of these types is exported. If you need one
of them to behave differently, that is a change to this crate, not a reason
to copy it.

## What stays your responsibility

- **Equal identities must mean equal content.** The pool trusts it. An
  identity that includes an immutable commit or a digest gives you this for
  free; a mutable name does not.
- **Deterministic decoding.** Reloading the same content must yield the
  same items. Label anonymous individuals from the content, never per load.
- **Declarations must match the body.** What `summarize` reports as
  declared must be exactly what the body's `Declaration` axioms declare.
- **Keep the stub's declarations small, or keep none.** What a stub keeps
  lives as long as the pool and takes a part of its budget. If your type keeps a
  table, tell its size with `DeclarationContext::approx_bytes`; without that it counts
  as nothing. `LoaderDeclarations` keeps nothing.
- **Lookups cost what your storage charges.** The scope's context asks each
  ontology of the imports closure in turn, once per IRI the decoder asks
  about. With `LoaderDeclarations`, building the context also costs one
  `fingerprint` and one `declarations` call per ontology of the scope, so
  keep both cheap.
- **Read the counters as they are defined.** `loads` and `reloads` count
  bodies decoded to their end. A read the pool refused (changed content,
  thrashing) is in `refused_loads`, and one that stopped early in
  `abandoned_loads` ([what the counters mean](memory.md#what-the-counters-mean)).

## Reading an RDF graph from a store

If your ontologies are RDF graphs and you decode them with
`owl-rdf-mapping`, read the "Guidance for implementers" section of
`owl-structural-model`'s `docs/ontology-registry.md` first. In short:
implement the mapper's `RdfRead` and `TripleCursor` for your store and use
its `DocumentReader`; do not try to implement `QuadIndex`, which needs a
dense numbering of every triple that a store with subject, predicate and
object lookups does not have.
