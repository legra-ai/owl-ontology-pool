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
- **`D`: how a stub answers "what does this ontology declare?"** For files
  that is a table in memory. For a database it is a small reference that
  looks the answer up when asked.

`InProcessPool`, the pool the rest of this documentation describes, is
simply `ContentPool<DocumentDigest, DeclarationFacts>`.

You do **not** write any of the pool. You write a *loader* for your storage,
and the pool does the rest.

## What you write

An `OntologyLoader` (the trait is in `owl-structural-model`) with four
methods, all `async`:

| Method | What it does for your storage |
| --- | --- |
| `locate` | Turn an import IRI into a `DocumentSource`. For a stored graph the syntax is `DocumentSyntax::StoredGraph` |
| `fingerprint` | Say which content is at that source now, without decoding it. Its return type is yours: name it as `type Fingerprint` |
| `summarize` | Return the header (ontology IRI, version IRI, imports) and the document's declarations. The declarations' type is yours too: name it as `type Declarations` |
| `open` | Return the header and a stream of the body, decoded under the declaration context you are given |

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

```rust,ignore
use owl_ontology_pool::{ContentPool, MemoryBudget, SessionRegistry};

// Your identity: one graph at one immutable commit.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct GraphAtCommit { commit: CommitId, graph: GraphId }

// Your declarations: a reference into the store, a few bytes whatever the
// size of the graph. It implements `DeclarationContext` with one `async fn`.
struct StoredDeclarations { store: Arc<Store>, content: GraphAtCommit }

let pool = ContentPool::<GraphAtCommit, StoredDeclarations>::new(MemoryBudget::mebibytes(256));
let registry = SessionRegistry::builder(pool.clone(), GraphLoader::new(store)).build();
```

`tests/generic_pool.rs` in this repository is a complete, running example:
a composite identity, a loader over an in-memory stand-in for a store, and
the same behaviours the file pool is tested for.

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
| `ContentPool<C, D>` | The pool. `new`, `budget`, `stats`, `contents`, and the `OntologyPool` contract |
| `ContentKey` | The bounds a content identity needs, under one name. Implemented for you |
| `InProcessPool`, `DocumentDigest` | The instantiation for byte documents, and its identity |
| `PoolPin<C, D>`, `PoolItems<'p, E, C>` | The pin and the body stream the pool hands out |
| `ScopeDeclarations<D>`, `ContextIdentity` | The declaration context of a scope of stubs, and its identity |
| `PoolStats`, `ContentReport<C>` | Counters, and one row per content |
| `ThrashPolicy` | The constants of the thrash rule |
| `SessionRegistry<L, P>`, `SessionRegistryBuilder<L, P>`, `VersionPin` | The registry, over any pool |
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
- **Keep the stub's declarations small.** They live as long as the pool.
  A reference into your storage is small; a table in memory is not, for a
  large ontology.
- **Lookups cost what your storage charges.** The scope's context asks each
  ontology of the imports closure in turn, once per IRI the decoder asks
  about.

## Reading an RDF graph from a store

If your ontologies are RDF graphs and you decode them with
`owl-rdf-mapping`, read the "Guidance for implementers" section of
`owl-structural-model`'s `docs/ontology-registry.md` first. In short:
implement the mapper's `RdfRead` and `TripleCursor` for your store and use
its `DocumentReader`; do not try to implement `QuadIndex`, which needs a
dense numbering of every triple that a store with subject, predicate and
object lookups does not have.
