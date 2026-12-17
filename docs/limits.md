---
title: Standards and limits
nav_order: 6
permalink: /limits/
---

# Standards and limits

## What this follows

- The registry and pool contracts of
  [`owl-structural-model`](https://crates.io/crates/owl-structural-model) 2.3.31,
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
- **JSON-LD** is not loaded. `rdf-jsonld-codec` is published, but the
  `DocumentSyntax` of `owl-structural-model` has no JSON-LD variant, so a
  JSON-LD document cannot be described to the pool.
- **Manchester Syntax** is not loaded.

## Known gaps

- **RDF documents are mapped one at a time.** The OWL 2 mapping from RDF
  needs to know whether a property is an object or a data property, and
  ontologies usually declare that in an imported document. The loader opens
  one document without its imports, so `owl-rdf-mapping` refuses those
  axioms. On FIBO most axioms are refused this way.
- **The digest is computed over decoded axioms**, not file bytes, because
  the contract gives the pool decoded axioms. Two files that decode to the
  same statements share memory. Anonymous individuals are scoped to their
  file, so documents with anonymous individuals only share memory with
  copies at the same location.
- **Admitting a document always decodes it**, even if the pool already holds
  the same content, because only decoding yields the digest.
