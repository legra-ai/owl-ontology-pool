---
title: How imports are resolved
nav_order: 4
permalink: /resolution/
---

# How imports are resolved

## Finding a document

`LocalLoader` turns an import IRI into a file, trying in order:

1. **A `file:` IRI** that names an existing file. Use this to start from a
   file: `FileLocation::try_from_path(path)?.location()?`.
2. **XML catalogs**, in the order you added them. A catalog maps an
   ontology IRI to a file relative to the catalog itself:

   ```xml
   <catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog">
     <uri name="https://example.org/shop/" uri="shop.rdf"/>
     <nextCatalog catalog="vendor/catalog-v001.xml"/>
   </catalog>
   ```

   `uri` may also be a `file:` URI. Special characters such as spaces are
   percent-encoded in a URI (`my%20file.rdf`); a plain path with spaces is
   accepted too. `nextCatalog` chains to further catalogs (up to 16 deep). Earlier entries
   win.
3. **Directories**: on first use the loader reads the header of every
   recognised document under its directories, recursively, and indexes the
   ontology IRI and version IRI each one declares.

The file's format is told from its extension, and for `.rdf`, `.owl` and
`.xml` from its first bytes. See [File formats](formats.md).

## Choosing a version

The loader never silently picks one of several documents. If two documents
in your directories declare the same imported IRI, locating it fails with
`AmbiguousImport`, listing both files. Choose one with a `VersionPin`:

```rust,ignore
SessionRegistry::builder(pool, loader)
    .pin_version(VersionPin::new(shop_iri, shop_version_2_iri))
    .build()
```

An import of the shop ontology IRI is then located by the version IRI.

The registry also pins every import it has resolved for the rest of the
session: the same import IRI resolves to the same document every time, even
if files change on disk. Start a new registry to pick up changes.

## The import graph

`resolve` returns a `Resolution`: the **import graph** and its
**diagnostics**. The graph groups ontologies into components (one ontology,
or several in an import cycle) and lists them imported-first; the root's
component is last. Members of a cycle come in a fixed order (ontology IRI,
then version IRI, then digest), the same on every machine.

## Divergent ontologies

If one closure ends up with two versions or two different contents of the
same ontology IRI, for example because one ontology imports version 1 of the
shop ontology and another imports version 2, the resolution carries a
`DivergentOntology` diagnostic naming the IRI and each variant. It is not an
error: the run continues, and you decide whether to pin differently and
resolve again.
