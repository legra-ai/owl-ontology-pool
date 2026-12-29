---
title: How the pool manages memory
nav_order: 3
permalink: /memory/
---

# How the pool manages memory

## One copy per content

When a registry admits a document, the loader hashes the file's bytes
(BLAKE3-256) and the pool derives the document's digest from that hash and
the file format. If the pool already knows that digest, nothing more is
read: the second registry simply gets a handle to the same stub. Otherwise
the pool reads the document's header and the entities it declares, and
records them in a stub. No annotation or axiom is kept during resolution.

An ontology's own annotations and its axioms are decoded on the first read,
straight from the file to the reader, and kept afterwards if they fit.
Annotations are held, counted, evicted and reloaded exactly like axioms: they
are items of the same stream, kept in the order the document gave them. Byte-identical copies of a document
therefore share memory wherever they are; copies that differ only in
formatting do not.

An RDF document (RDF/XML, Turtle, N-Triples, JSON-LD, Notation3, RDFa), a
Manchester or an OBO document decodes differently
depending on the declarations of its imports, so its decoded copy is kept
under its digest *and* the identity of that declaration context
(`ContextIdentity`: the pool numbers each distinct set of imported contents
it is asked about, so two different sets never share a copy. The number
means something only to the pool that issued it). Two
registries that chose different versions of an import each get their own
copy, and neither evicts the other's. Functional-Style, OWL/XML and OWL/JSON documents
decode the same under any context and keep one copy per digest.

This costs memory only when the versions differ. Measured with FIBO in Manchester
syntax and its imports (186 ontologies):

| Sessions in one pool | Axioms and annotations in memory |
| --- | ---: |
| One | 111 MiB |
| Two, with the same versions | 111 MiB |
| Two, with different versions of an ontology that 155 others import directly | 208 MiB |

## The budget

`MemoryBudget` is the amount of memory for what the pool aims to keep: the
declarations of every admitted ontology ([below](#what-a-stub-keeps)), and in the
rest of it ontology annotations and axioms. Sizes are measured approximately per ontology (the
in-memory size of its annotations and axioms plus the size of their
encoding, nested annotations included), which is good enough to compare ontologies
with each other and with the budget.

The pool never evicts an ontology that is **pinned** or being **read**.
Instead of going over the budget, a new copy that does not fit is streamed
to its reader without being kept.

An ontology larger than what the declarations leave of the budget is never held whole: every read
streams its annotations and axioms from the file to the reader, one at a
time as the reader pulls, and only its stub stays. Such reads count as reloads for thrash
detection, judged against the time a full read took.

## One copy at a time

An ontology occupies memory at most once. Concurrent readers of the same
decoding (the same digest and, for RDF, the same declaration context) share
one load: the first reader decodes from the file and fills the copy, later
readers read that copy as it grows and wait for items not yet decoded.
Nothing is buffered per reader, so readers at different speeds never cause
a second copy.

The copy counts as resident from its first item: each item's bytes are
reserved in the budget, evicting least recently used ontologies if needed,
before the item is kept. When a reservation does not fit, the copy is
dropped at once and its reservation returned; the loading reader carries on
streaming from the file, and every other reader reopens the file, skips what
it has read and streams the rest without keeping anything (counted as a
reload). A completed copy becomes the resident one without being copied.

## When eviction happens

Eviction runs inside the pool's own operations: when an ontology is
admitted, when one is reloaded, when a read starts and when a pin is
released. It never runs when something is dropped. Victims are chosen least
recently used first, among ontologies that are resident, unpinned and not
being read, until the next ontology fits.

## Reloading and verification

Reading an evicted ontology reloads it through the same kind of loader that
found it, from the file recorded in its stub. The file is verified before
anything is decoded: its digest must equal the stub's, or the read fails
with `ContentChanged`.

`LocalLoader` re-hashes the bytes only when the file may have changed. It
remembers each file's digest with the file's stamp: size, modification
time and, on Unix, device, inode and status-change time. While the stamp is
unchanged, the remembered digest stands for the bytes. A digest taken
within two seconds of the file's last change is never remembered, so a write
in the same timestamp tick as the hash cannot hide behind an unchanged stamp.
A loader whose fingerprint is a `SourceValidator` is compared by that
validator alone; one without a trustworthy cheap check returns a digest of
the bytes every time.

## What a stub keeps

A stub keeps the ontology's name, its content identity, where to reload it
from, its header (the imports) and its **declarations**: which entities the
ontology declares, with their kinds. It never keeps ontology annotations:
their number and size have no bound, so they are evicted with the axioms.

The declarations survive eviction and form the declaration context an RDF
document of the same closure is decoded under, so typing a property declared
in an evicted import never reloads that import.

For `InProcessPool` the declarations are `DeclarationFacts`: a table in
memory with one entry per declared entity, and one per property that the
document uses without declaring it if the format reads
[such properties](formats.md#when-the-rdf-mapping-refuses-a-statement). That memory **is
part of the budget**: admitting an ontology evicts others when its table needs the
room. `PoolStats::declarations()` tells it, beside `resident()` for the annotations
and axioms.

It grows with the number of declarations, not with the axioms, and is small beside
them: 1.9 MiB for FIBO's 51 MiB, and about 15 MiB for ChEBI, a terminology with a
file of 262 MB.

**The tables themselves are never evicted.** A document can only be read with the
tables of all its imports in memory at once, and the root of a closure imports
everything, so the pool needs all of them at that moment anyway. And to get a table
back, the whole document has to be read again.

So a budget can be too small for the declarations alone. The pool then goes on: every
read still works, but no ontology is kept, each read decodes its document again, and
the memory in use is above the budget by what the tables have too much.
`PoolStats::declarations_exceed_budget()` says so. Ask it after you have admitted
your ontologies, and tell your user to raise the budget.

A pool for ontologies kept in a database does not have to hold these tables: see
[Reusing the pool for your own storage](reuse.md).

## Pins

`pool.pin(&handle)` keeps an ontology resident. Release it with `release()`
(or `unpin()`), which also lets the pool evict down to its budget. If a pin
is dropped without being released, the pool only decrements a counter and
counts a *dropped pin* (`PoolStats::dropped_pins`). A pool built for tests
(`PoolSettings::for_tests`, which sets `FaultResponse::Panic`) panics there
instead, because a forgotten pin is a bug and a test should not pass with
one.

The registry releases its own pins right after reading each document's
header, so anything it resolved may be evicted.

## Thrash detection

The pool keeps, for each content, the reloads that ended in a recent window
and how long they took. The rule has no settings:

| Constant | Value | Meaning |
| --- | --- | --- |
| `SHARE_PERCENT` | 10 | Reloads may take up to this share of wall time |
| `WINDOW_LOAD_MULTIPLE` | 50 | The window is 50 times the ontology's latest load time… |
| `MIN_WINDOW` | 1 s | …but never shorter than one second |
| `MIN_RELOADS` | 4 | Fewer reloads in a window never count |

Because the window grows with the load time, a 2 ms vocabulary and a 40 s
upper ontology are judged on their own scale. A thousand reloads of a 5 ms
ontology within five seconds is thrashing; reading a closure in dependency
order, which reloads each ontology at most once, never is.

On detection the read fails with `Thrashing`, which ends the run that saw
it: do not retry. The error names the ontology and carries a `ThrashReport`:

| In the report | Meaning |
| --- | --- |
| `reloads()`, `window()` | How many reloads, in how much time |
| `load_time()` | How long one load of this ontology takes |
| `budget()` | The pool's memory budget |
| `size()` | The measured size of this ontology, once one read reached its end |
| `resident()` | The memory of the annotations and axioms resident when the thrash was detected |
| `declarations()` | The memory of the declarations of all ontologies, which an ontology cannot have |
| `cause()` | `OntologyExceedsBudget`: the ontology alone is larger than the budget, or than what the declarations leave of it, so no reading order helps. `EvictedBetweenReads`: it fits, but other reads pushed it out each time |

The message says the same in words, for example: *"thrashing on
https://example.org/upper: 6 reloads in 1s (load time 40ms); budget 4.0 MiB,
3.0 MiB resident; the ontology (12.0 MiB) is larger than the budget, so it is
decoded on every read: raise the budget or read it once"*.

Thrashing is this typed, fatal error in every build. A pool built for tests
(`PoolSettings::for_tests`) also panics at the detection point, with the
same message, so a test cannot hide a thrash by handling the error. The
choice is a value given when the pool is built. It is not a Cargo feature:
a feature switched on by one crate's tests would, through Cargo's feature
unification, also be on in every other crate of the same build.

## What the counters mean

`pool.stats()` answers "how often did the pool go to the source, and what
came of it?". Every read that goes to the source ends in exactly one of
four counters:

| Counter | The read... |
| --- | --- |
| `loads()` | decoded a body to its end, for the first time |
| `reloads()` | decoded a body to its end again: it had been evicted, or is too large to keep |
| `refused_loads()` | was refused before anything was decoded: the content had changed (`ContentChanged`), the loader could not fingerprint or open it, or the pool was thrashing on it |
| `abandoned_loads()` | began decoding and stopped early: the reader dropped the stream, or the source failed part-way |

A read served from the copy in memory touches none of them, and a read
still in progress is not counted yet. So `loads()` never counts a document
the pool refused: before this was fixed, a read refused with
`ContentChanged` still showed as one load. `deduplicated()` counts
admissions of content the pool already knew, and `evictions()` the bodies
dropped to stubs. `pool.contents()` gives `loads()` and `reloads()` per
content, with the same meaning.

## Measured on FIBO

The repository's `integration-tests/fibo` harness loads FIBO `master_2026Q3`
(183 ontologies, about 51 MiB by the pool's measure) through a registry
with a 4 MiB budget and reads it in dependency order. On an Apple Silicon
laptop it resolved in about 0.25 s and read all 315 ontology annotations and
70,315 axioms in about 0.54 s with 166 evictions, no reloads and no
thrashing; the declarations took 1.9 MiB of the budget and the annotations and
axioms at most the other 2.1 MiB, and the process peaked at 39 MiB resident: one FIBO ontology alone is
larger than the budget and was streamed without being kept.
