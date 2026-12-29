---
title: Standards and limits
nav_order: 6
permalink: /limits/
---

# Standards and limits

## What this follows

- The registry and pool contracts of
  [`owl-structural-model`](https://crates.io/crates/owl-structural-model) 2.3.38,
  described in its `docs/ontology-registry.md`.
- [OWL 2 Structural Specification §3](https://www.w3.org/TR/owl2-syntax/#Ontologies)
  for ontology IRIs, version IRIs and imports. Anonymous ontologies can be
  roots but never import targets.
- [OASIS XML Catalogs](https://www.oasis-open.org/committees/download.php/14809/xml-catalogs.html)
  `uri` and `nextCatalog` entries, as written by Protégé.

## What it does not do

- **No network.** Imports are found only through `file:` IRIs, catalogs,
  projects, directories and an `OntologyLocator` you may add. This crate
  downloads nothing.
- **No reasoning or validation.** It hands you ontology annotations and
  axioms; what you do with them is up to you. [`owl-profile-validator`](https://github.com/legra-ai/owl-profile-validator)
  checks profiles.
- **No writing.** Ontologies are read, never written back.
- **Catalog entries** other than `uri` and `nextCatalog` (for example
  `rewriteURI`) are ignored.
- **What a syntax can express** is decided by the format that you give. The
  [examples](formats.md) refuse JSON-LD contexts from elsewhere and read only the
  default graph of a JSON-LD document.

## Limits of a project scan

- **A `.git` folder in your home folder makes all of it the project** of
  every file below it that has no nearer `.git`. Some people keep their
  settings files that way. The first scan then reads the header of every
  ontology file in the home folder that is not ignored. Name a folder with
  `ProjectOntologies::within` to avoid that. The same happens, with or
  without `.git`, for a file that lies directly in the home folder.
- **At most 16 MiB of each file is read** to find its ontology header, unless
  you set another `HeaderLimit`. A larger file whose header does not end
  before that is not found under its IRI. The scan reports it as
  `HeaderBeyondLimit`, and an import that is not found names it.
- **A catalog of more than 16 MiB is not read.** The scan reports it as
  `CatalogTooLarge`; `XmlCatalog::load` fails with the error of that name.
- **Only regular files are opened**, and links to them where a catalog names
  one. A folder, named pipe or device is reported as `NotARegularFile`.
- **An RDF header must be in one place.** A version IRI or a second ontology
  stated further down is not noticed ([details](resolution.md#finding-the-ontologies-of-a-project)).

## Limits of memory

The budget covers ontology annotations, axioms, and the declarations on the
stubs. These are the things to know about it, and what lives outside it:

- **Declarations on stubs can be above the budget.** `InProcessPool` keeps every
  admitted ontology's declared entities in memory (`DeclarationFacts`), one entry per
  declared entity, for as long as the pool lives. If the format reads
  [properties that nothing declares](formats.md#when-the-rdf-mapping-refuses-a-statement),
  there is also one entry per property that the document uses without a
  declaration. They count towards the budget and are never evicted. When they alone
  are above it, the pool goes on without keeping any ontology, and
  `PoolStats::declarations_exceed_budget()` is true ([why](memory.md#what-a-stub-keeps)).
  While a document's declarations are collected, their table can take up to 1.7 times
  as much for a moment, and that is not counted. `ContentPool` over a storage-backed declaration lookup does
  not have this cost ([reuse.md](reuse.md)); `LocalLoader`, which reads
  files, has no storage to ask.
- **One RDF document's triples while it is read.** `RdfDocument` of
  `owl-rdf-mapping`, which a format for RDF uses, holds the triples of the
  document being decoded
  ([formats.md](formats.md#how-much-is-held-while-reading)). It is released
  when the read ends, but a single RDF document larger than memory cannot
  be read.
- **One axiom of each open RDF document while it is made.** The format decides
  how much that may be: 64 MiB unless you give each open document its share
  ([formats.md](formats.md#memory-for-one-axiom)).
- **What a project scan found.** The path and the IRIs of each ontology
  document, one entry per file a catalog of the project names, and one entry per file that could not be read. No statement of
  an ontology is kept.
- **Bookkeeping.** One stub per distinct content, one small record per
  (content, declaration context) pair that was read, and at most 4,096
  remembered reloads per content.
- **One list of numbers per distinct declaration scope.** To tell scopes
  apart exactly, the pool remembers each distinct set of contents a
  declaration context was built over: eight bytes per ontology of the set.
  A session that reads every ontology of a closure of *n* ontologies builds
  up to *n* such sets of up to *n* numbers each. For FIBO (183 ontologies)
  that is at most about a quarter of a megabyte. It is not evicted and not
  counted in the budget.

Nothing else grows with an ontology. In particular the body stream holds
nothing back: an earlier version kept the axioms of an RDF document's
ontology node in a list until that node's annotations had passed, and that
list had no bound.

## What the pool does not promise

- **No order between ontology annotations and axioms.** They arrive in the
  document's order. Functional-Style and OWL/XML put annotations first; an
  RDF document mixes in the axioms read from the ontology node itself.
- **`ContextIdentity` is valid within one pool.** It is a number the pool
  chose for a set of contents. Do not store it, and do not compare it
  across pools. A pool that is handed a declaration context another pool
  built refuses it with a typed error (`ForeignDeclarations`).
- **A scope read through the loader costs two loader calls per ontology.**
  With `LoaderDeclarations` (stubs that keep no declarations) the pool
  calls `fingerprint` and `declarations` for each ontology of the scope
  every time a context is built, which is once per `items` call of a
  registry. Both are meant to be cheap for a store: a reference, not a
  read of the graph.
- **A scope lookup asks each stub in turn.** With storage-backed
  declarations that is one storage lookup per ontology of the imports
  closure for each IRI the decoder asks about.

## Known gaps

- **Declarations outside the imports closure are unknown.** The RDF mapping
  types properties from the declarations of the document and of its imports
  closure. An import that is missing, or that relies on vocabulary it never
  declares (for example Dublin Core or SKOS annotation properties used
  without a declaration), still leaves axioms refused, unless the format is told to
  [read such properties](formats.md#when-the-rdf-mapping-refuses-a-statement). The same holds for
  an ontology's own annotations: a triple of the ontology node is an
  ontology annotation only when its property is a built-in or declared
  annotation property; otherwise it is refused like any other untyped
  property. The FIBO measurement reads 315 ontology annotations this way;
  ontology annotations whose property is declared nowhere in the closure
  are counted with the refusals.
- **The cheap reread check trusts file metadata.** A file whose size,
  modification time and (on Unix) device, inode and status-change time are
  all unchanged since a settled digest is not hashed again (see
  [memory.md](memory.md#reloading-and-verification)). Any write through the
  filesystem changes the status-change time, so this misses only changes
  made beneath it (for example a block device edited directly) or, on
  systems without a status-change time, a same-size rewrite that also
  restores the modification time. Every other file is hashed in full.
