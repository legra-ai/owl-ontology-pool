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
3. **Projects and directories**: the loader looks up which file declares
   the IRI as its ontology IRI or version IRI. It knows that from a scan of
   the files, made on first use. The next section describes it.

The file's format is told from its extension, and for `.rdf`, `.owl` and
`.xml` from its first bytes. See [File formats](formats.md).

## Finding the ontologies of a project

Most of the time you do not have to say where the ontologies are. Give the
file you work on, and its project is searched:

```rust,ignore
let project = ProjectOntologies::of("shop/orders.ttl".as_ref()).await?;
for ontology in project.scan().await?.candidates(&import) {
    println!("{}", ontology.path().display());
}
// or let a loader resolve imports with it
let loader = LocalLoader::builder().project(project.clone()).build();
```

**Which folder.** The project is the nearest folder above the file that
holds `.git` (a folder, or a file as in a Git worktree). Without one, it is
the file's own folder and what is below it. Nothing else on the disk is read.

**Which files.** Every file with an extension of a [known
format](formats.md), except:

- what `.gitignore` files exclude, nested ones and `!` patterns included.
  Other ignore settings of Git, such as `.git/info/exclude`, do not count;
- files and folders whose name starts with a dot;
- symbolic links, so a loop of links cannot trap the scan.

A folder you name is always searched, even if a rule from outside excludes
it: people keep downloaded ontologies in ignored folders such as `target/`.
For `ProjectOntologies::within(folder)` and `LocalLoaderBuilder::directory`
only the rules *inside* that folder count. The same holds for the folder of
the file you give to `ProjectOntologies::of`: if the project's rules leave
it out, it is searched as well.

**What is read.** Each file is read as far as its ontology header, which is
at the top in practice. A file without an ontology, such as RDF data, is
read to its end to know that. An RDF header must be in one place: a version
IRI or a second ontology stated further down in the file is not noticed by
the scan.

For scale: the FIBO repository holds 298 ontology documents in 13 MB. On an
Apple Silicon laptop under heavy load from other programs a scan took
between 0.07 and 1.0 seconds and about 4 MiB of memory, and found each under
the name a complete read gives. A complete read of the same documents took
more than 4 seconds.

**When.** At the first `scan()`, once. Clones of a `ProjectOntologies`
share the result, which stays in memory; nothing is written. A program that
runs for long, such as an editor's server, calls `refresh()` when files
changed. Until that is done others get the earlier result, and a result you
hold never changes. A `SessionRegistry` keeps what it resolved, so start a
new one after a refresh.

**What cannot be read** does not stop the scan. `ProjectScan::diagnostics`
lists each file or folder with the reason. If an import is not found and
such files exist, the error is `NotFoundAmongUnreadable` and names them,
because one of them may be the missing ontology.

**Several files with one IRI** are all returned by `candidates`, in the
order of their paths. A caller that needs one fact can accept it when they
agree. An import needs one document, so there it is an error, see below.

## Choosing a version

The loader never silently picks one of several documents. If two documents
in your projects or directories declare the same imported IRI, locating it fails with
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
