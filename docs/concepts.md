---
title: Concepts in plain language
nav_order: 1
permalink: /concepts/
---

# Concepts in plain language

You do not need a background in logic or databases to use this library.
These are the few ideas the rest of the documentation relies on.

## Ontology, axiom and import

An **ontology** is a set of statements about a domain, such as "every
*Employee* is a *Person*". Each statement is an **axiom**. An ontology can
also carry notes about itself, such as its title, licence or change history:
its **ontology annotations**. An ontology is
stored in a **document**: a file in one of several [formats](formats.md).

An ontology can **import** another one: "everything said over there counts
here too". Imports are written as the other ontology's name, an IRI such as
`https://spec.edmcouncil.org/fibo/ontology/FND/Agreements/Contracts/`, not as
a file path. Something has to turn that name into a file. That is
**import resolution**.

The ontology you start from plus everything it imports, directly or
indirectly, is its **imports closure**. Imports can loop: *A* imports *B* and
*B* imports *A*. Such a loop is called a **cycle**.

## Versions

An ontology can also carry a **version IRI**, such as
`https://example.org/shop/2.0`. Two documents may declare the same ontology
IRI with different versions. An import may name either the ontology IRI ("the
shop ontology") or a version IRI ("version 2.0 of it").

## Registry and pool

| | Registry | Pool |
| --- | --- | --- |
| Question it answers | Which ontologies and versions are in play? | Where do their annotations and axioms live in memory? |
| How many | One per session, editor tab or validation run | One per program, shared by every registry |
| Knows | Catalogs, chosen versions, the import graph | Ontology annotations and axioms, memory use, what can be evicted |

Two registries may choose different versions of an ontology, yet when they
choose the *same* document they share one copy in the pool.

## Content identity

The pool recognises a document by its **digest**: a fingerprint of the
file's bytes and its format, computed before anything in it is decoded.
Equal digests mean equal content, wherever the file came from. That is how two registries reading copies of the same file
from different folders end up sharing memory.

## Budget, eviction, stub and reload

You give the pool a **memory budget**. When more ontologies are loaded than
fit, the pool **evicts** some: it drops their annotations and axioms and
keeps only a
**stub**, a small record of the ontology's name, digest, file and the
entities it declares. The next
time someone reads that ontology, the pool **reloads** it from the file and
checks the digest again. If the file changed in the meantime, the pool
reports `ContentChanged` instead of handing out different statements under
the old name.

## Pin and stream

A **pin** tells the pool "keep this one in memory until I release it".
Reading an ontology gives you a **stream**: you pull one item at a
time, the ontology's own annotations and its axioms, and while you are
reading, the pool will not evict that ontology. Annotations and axioms come
in the order of the document. Most formats put the annotations first, but an
RDF document may mix them, so do not rely on it.

## Thrashing

If a program keeps asking for ontologies in an order that forces the pool to
evict and reload the same ontology again and again, the pool spends its time
reloading instead of working. That is **thrashing**. The pool detects it and
stops the run with a clear `Thrashing` error, which says how often the
ontology was reloaded, in how much time, and how the ontology's size compares
with the budget, so you can see whether the budget is too small or the order
of reading is wrong. Reading the closure in
**dependency order** (imported ontologies before the ones that import them),
which the registry gives you, avoids it.
