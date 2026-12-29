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
4. **A further place of your own**, if you plug one in
   ([below](#adding-another-place-to-look)).

The file's format is told from its extension, and for `.rdf`, `.owl` and
`.xml` from its first bytes. One of the [formats that you gave](formats.md) reads
it.

## Finding the ontologies of a project

Most of the time you do not have to say where the ontologies are. Give the
file you work on, and its project is searched:

```rust,ignore
let project = ProjectOntologies::of("shop/orders.ttl".as_ref(), formats).await?;
for ontology in project.scan().await?.candidates(&import) {
    println!("{}", ontology.path().display());
}
// or let a loader resolve imports with it
let loader = LocalLoader::reading(formats).project(project.clone()).build();
```

**Which folder.** The project is the nearest folder above the file that
holds `.git` (a folder, or a file as in a Git worktree). Without one, it is
the file's own folder and what is below it. Nothing else on the disk is read.

**Which files.** Every file with an extension of a [known
syntax](formats.md#how-a-syntax-is-told). A file that none of your formats reads
is listed among those that could not be read. Not searched are:

- HTML pages (`.html`, `.htm`, `.xhtml`), also when you gave a format for RDFa:
  most of them are documentation. A page that a catalog or a `file:` IRI names
  is read;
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
at the top in practice. A file without an ontology, such as RDF data, would
have to be read to its end to know that, so at most 16 MiB of each file is
read. That is several hundred times the largest header in FIBO (33 KB). A
file that reaches the limit is named among those that could not be read; set
another limit with `ProjectOntologies::with_header_limit`. An RDF header must be in one place: a version
IRI or a second ontology stated further down in the file is not noticed by
the scan.

For scale: the FIBO repository holds 298 ontology documents in 13 MB. On an
Apple Silicon laptop under heavy load from other programs a scan took
between 0.05 and 1.0 seconds and about 5 MiB of memory, and found each under
the name a complete read gives. A complete read of the same documents took
1.5 to 5 seconds.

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

### Which ontology defines this term?

Often a file uses a term and leaves out the import on purpose, for instance
to avoid a circular dependency. The term's own IRI then helps:

```rust,ignore
let scan = project.scan().await?;
// https://example.org/shop#isPlayedBy: is it an object or a data property?
for ontology in scan.candidates_for_term(&term) {
    println!("{}: {:?}", ontology.path().display(), ontology.declared_kinds(&formats, &term).await?);
}
```

| Step | Finds | Costs |
| --- | --- | --- |
| `ProjectScan::candidates_for_term` | Ontologies whose IRI, version IRI or name in a catalog is the term's namespace | No file is read: two lookups in memory |
| `RegisteredOntology::declared_kinds` | What one ontology declares the term as | One document is read to its end |
| `ProjectScan::declaring_term` | Every ontology that declares the term, whatever its name | A stream: documents are read one after another as you pull, all of them if you read it to the end |

The **namespace** is the term's IRI up to the `#`, or without one up to the
last `/`. An ontology matches if its IRI is the namespace with or without
that last character: `https://example.org/shop#`, then
`https://example.org/shop`.

The first step does *not* find an ontology:

- that is named differently from its terms. The OBO ontologies are the best
  known case: `.../obo/BFO_0000001` is defined in `.../obo/bfo.owl`;
- that adds terms to the namespace of another ontology;
- whose terms have no `#` or `/`, such as `urn:example:Order`.

You notice this in one of two ways: there is no candidate, or
`declared_kinds` of each candidate is empty. Then use `declaring_term`. It
starts with the likely ontologies, so you can stop at the first answer.

The FIBO repository shows how often that happens. Its 298 documents hold
16,729 declarations. For 16,285 the first step gives the document that holds
the declaration. For the other 444:

| Declarations | The first step gives |
| --- | --- |
| 241 | another document, which declares the term as well |
| 201 | nothing |
| 2 | a document that does not declare the term |

Searching all 298 documents for one term took about 2 seconds on a heavily
loaded laptop.

Neither step says that the ontology a term belongs to declares it: an
ontology may use a term without a declaration.

### Protégé catalogs in the project

You need no catalog. If the scan meets files called `catalog-v001.xml`, it
reads them too (one that `.gitignore` excludes is not met). They serve two
purposes:

- **Files elsewhere.** An IRI that no file of the project declares is looked
  up in the catalogs. They may name a file outside the project or in an
  ignored folder.
- **Choosing between copies.** If several files declare the IRI, a catalog
  can decide, but only one whose folder holds *all* of these files. If there
  are several such catalogs, the one in the deepest folder wins.

Why not every catalog? Protégé writes one into each folder it opens a file
from. Say someone once opened an old copy in `archive/`:

```text
project/
  shop.ttl                    declares https://example.org/shop/
  archive/
    shop.ttl                  declares https://example.org/shop/ as well
    catalog-v001.xml          names archive/shop.ttl
```

The catalog in `archive/` knows only the copy next to it. If it could
decide, the whole project would silently use the archived shop ontology. So
it does not count here, and the import is `AmbiguousImport`. A catalog in
`project/` does count, because both files are below it.

A catalog that cannot be read or is larger than 16 MiB is a diagnostic. So is
an entry whose file does not exist or is no regular file, such as a named
pipe: it is passed over, and the search goes on.

`ProjectScan::choice` gives the one document these rules lead to;
`candidates` still gives all of them.

## Adding another place to look

Are some of your ontologies kept elsewhere, for instance in a shared folder
with its own index? Implement `OntologyLocator`, which has one method, and
give it to the loader:

```rust,ignore
impl OntologyLocator for TeamLibrary {
    type Error = LibraryError;

    async fn candidates(&self, ontology: &ImportIri) -> Result<Vec<OntologyCandidate>, LibraryError> {
        let copies = self.copies_of(ontology).await?;
        Ok(copies.into_iter().map(OntologyCandidate::new).collect())
    }
}

let substitutions = Substitutions::default();
let loader = LocalLoader::reading(formats)
    .project(project)
    .locator(library, substitutions.clone())
    .build();
```

- **Local places come first.** The loader asks your locator only for an IRI
  that no catalog and no project knows, and never for a `file:` IRI.
- **It says where, it does not read.** `LocalLoader` reads files, so name the
  `file:` location of a copy. If your documents are no files, write an
  `OntologyLoader` of your own instead ([Reusing the pool](reuse.md)).
- **A failure is an error, never an empty list.** An import that could not be
  searched for is `LoaderError::Locator`, not a missing import.
- **Return the documents of the one IRI you are asked about.** If you keep
  many versions, decide which of them you offer for the ontology IRI; more
  than one is `AmbiguousImport`.

**What if a local file is broken?** The loader cannot know which ontology is
in a file it cannot read. If your locator knows the import, the import
succeeds. One broken file would otherwise stop every import that is only
known elsewhere, although it most likely has nothing to do with them. But the
file may hold that very ontology, perhaps in a newer version, so the loader
tells you:

```rust,ignore
for substitution in substitutions.made() {
    let files: Vec<_> = substitution.unreadable().collect();
    eprintln!("{} was taken from elsewhere; it may be in {files:?}", substitution.import());
}
```

`locator` asks for the `Substitutions` so that you cannot overlook them. If
your locator does not know the import either, it fails with
`NotFoundAmongUnreadable`, as without a locator.

`ProjectOntologies` and `XmlCatalog` are locators too, so your own code can
treat all places alike. The trait itself needs none of the Cargo features.

## Choosing a version

The loader never silently picks one of several documents. If two documents
in your projects or directories declare the same imported IRI, locating it fails with
`AmbiguousImport`, listing both files. Choose one with a `VersionPin`, or
with a [catalog](#protégé-catalogs-in-the-project) above them:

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

## Documents that were not read completely

An RDF document can have named graphs beside its default graph, and a web page can
have JSON-LD beside its RDFa. Only the default graph is the ontology. A format
that leaves such statements out counts them, and the resolution carries a
`PassedOver` diagnostic for each ontology with such a document. It names the
ontology and says for example "3 statements in named graphs were not read". The
pool keeps the count with the stub, so a session that finds the document already
in the pool hears of it as well.

## Divergent ontologies

If one closure ends up with two versions or two different contents of the
same ontology IRI, for example because one ontology imports version 1 of the
shop ontology and another imports version 2, the resolution carries a
`DivergentOntology` diagnostic naming the IRI and each variant. It is not an
error: the run continues, and you decide whether to pin differently and
resolve again.
