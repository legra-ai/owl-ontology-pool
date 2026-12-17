---
title: Standards and limits
nav_order: 6
permalink: /limits/
---

# Standards and limits

## What this follows

- The registry and pool contracts of
  [`owl-structural-model`](https://crates.io/crates/owl-structural-model) 2.3.32,
  described in its `docs/ontology-registry.md`.
- [OWL 2 Structural Specification §3](https://www.w3.org/TR/owl2-syntax/#Ontologies)
  for ontology IRIs, version IRIs and imports. Anonymous ontologies can be
  roots but never import targets.
- [OASIS XML Catalogs](https://www.oasis-open.org/committees/download.php/14809/xml-catalogs.html)
  `uri` and `nextCatalog` entries, as written by Protégé.

## What it does not do

- **No network.** Imports are found only through `file:` IRIs, catalogs and
  directories. Nothing is downloaded.
- **No reasoning or validation.** It hands you axioms; what you do with them
  is up to you. [`owl-profile-validator`](https://github.com/legra-ai/owl-profile-validator)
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
  without a declaration), still leaves axioms refused.
- **The RDF mapping cannot wait for a declaration lookup.**
  `owl-rdf-mapping` 0.0.20 returns futures that are not `Send`, so each
  axiom is reversed to completion inside one poll. The pool's own context
  always answers at once; a custom pool whose context has to wait fails the
  document with `LoaderError::PendingDeclarationLookup`. Adopting
  `owl-rdf-mapping` 0.0.22 (`DocumentReader`, `Send` futures, a caller
  declaration lookup) removes this restriction.
- **Concurrent first reads decode twice.** Two readers of the same
  non-resident ontology each decode it from the file; the copy that
  finishes last is kept.
- **A first read briefly holds up to one budget's worth of axioms** in a
  copy that is not yet counted as resident, while it finds out whether the
  ontology fits.
