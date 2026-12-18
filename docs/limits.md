---
title: Standards and limits
nav_order: 6
permalink: /limits/
---

# Standards and limits

## What this follows

- The registry and pool contracts of
  [`owl-structural-model`](https://crates.io/crates/owl-structural-model) 2.3.35,
  described in its `docs/ontology-registry.md`.
- [OWL 2 Structural Specification §3](https://www.w3.org/TR/owl2-syntax/#Ontologies)
  for ontology IRIs, version IRIs and imports. Anonymous ontologies can be
  roots but never import targets.
- [OASIS XML Catalogs](https://www.oasis-open.org/committees/download.php/14809/xml-catalogs.html)
  `uri` and `nextCatalog` entries, as written by Protégé.

## What it does not do

- **No network.** Imports are found only through `file:` IRIs, catalogs and
  directories. Nothing is downloaded.
- **No reasoning or validation.** It hands you ontology annotations and
  axioms; what you do with them is up to you. [`owl-profile-validator`](https://github.com/legra-ai/owl-profile-validator)
  checks profiles.
- **No writing.** Ontologies are read, never written back.
- **Catalog entries** other than `uri` and `nextCatalog` (for example
  `rewriteURI`) are ignored.
- **JSON-LD remote contexts** are refused; only the default graph of a
  JSON-LD document is read.
- **Manchester Syntax** is not loaded.

## Known gaps

- **Declarations outside the imports closure are unknown.** The RDF mapping
  types properties from the declarations of the document and of its imports
  closure. An import that is missing, or that relies on vocabulary it never
  declares (for example Dublin Core or SKOS annotation properties used
  without a declaration), still leaves axioms refused. The same holds for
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
