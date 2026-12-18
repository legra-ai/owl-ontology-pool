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
are items of the same stream, ahead of the axioms. Byte-identical copies of a document
therefore share memory wherever they are; copies that differ only in
formatting do not.

An RDF document (RDF/XML, Turtle, N-Triples, JSON-LD) decodes differently
depending on the declarations of its imports, so its decoded copy is kept
under its digest *and* the identity of that declaration context
(`ContextIdentity`, a digest over the digests of the imports closure). Two
registries that chose different versions of an import each get their own
copy, and neither evicts the other's. Functional-Style and OWL/XML documents
decode the same under any context and keep one copy per digest.

## The budget

`MemoryBudget` is the amount of memory for ontology annotations and axioms
the pool aims to keep. Sizes are measured approximately per ontology (the
in-memory size of its annotations and axioms plus the size of their
encoding, nested annotations included), which is good enough to compare ontologies
with each other and with the budget.

The pool never evicts an ontology that is **pinned** or being **read**.
Instead of going over the budget, a new copy that does not fit is streamed
to its reader without being kept.

An ontology larger than the whole budget is never held whole: every read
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

## Stub facts

A stub keeps the entities its ontology declares, with their kinds. It never
keeps ontology annotations: their number and size have no bound, so they are
evicted with the axioms. The declared entities
survive eviction and form the declaration context an RDF document of the
same closure is decoded under, so typing a property declared in an evicted
import never reloads that import.

## Pins

`pool.pin(&handle)` keeps an ontology resident. Release it with `release()`
(or `unpin()`), which also lets the pool evict down to its budget. If a pin
is dropped without being released, the pool only decrements a counter and
counts a *dropped pin* (`PoolStats::dropped_pins`). In test builds (this
crate's unit tests, or the `test-assertions` feature) a dropped pin fails an
assertion, because a forgotten pin is a bug.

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
it: do not retry. Test builds panic at the detection point instead, with the
same details, so a test cannot hide a thrash.

## Measured on FIBO

The repository's `integration-tests/fibo` harness loads FIBO `master_2026Q3`
(183 ontologies, about 51 MiB by the pool's measure) through a registry
with a 4 MiB budget and reads it in dependency order. On an Apple Silicon
laptop it resolved in about 0.25 s and read all 315 ontology annotations and
70,315 axioms in about 0.51 s with 156 evictions, no reloads and no
thrashing; the pool peaked at the 4 MiB
budget and the process at 39 MiB resident: one FIBO ontology alone is
larger than the budget and was streamed without being kept.
