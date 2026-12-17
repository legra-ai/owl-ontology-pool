---
title: How the pool manages memory
nav_order: 3
permalink: /memory/
---

# How the pool manages memory

## One copy per content

When a registry admits a document, the pool reads it completely, computes
its digest (BLAKE3-256) and keeps the axioms under that digest. If another
registry admits a document with the same digest, nothing is stored again; the
second registry simply gets a handle to the same copy.

The digest covers what the document *says*: its ontology IRI and version
IRI, its imports in order, and its axioms in order. The library's contract
hands the pool decoded axioms, not file bytes, so the digest is computed over
a canonical encoding of those axioms. Byte-identical copies of a document
therefore share memory. So do copies that differ only in formatting, as long
as they decode to the same statements in the same order.

## The budget

`MemoryBudget` is the amount of axiom memory the pool aims to keep. Sizes
are measured approximately per ontology (the in-memory size of its axioms
plus the size of their encoding), which is good enough to compare ontologies
with each other and with the budget.

The pool never evicts an ontology that is **pinned** or being **read**. If
those alone exceed the budget, the pool goes over it rather than fail; the
`peak` in `PoolStats` shows by how much.

## When eviction happens

Eviction runs inside the pool's own operations: when an ontology is
admitted, when one is reloaded, when a read starts and when a pin is
released. It never runs when something is dropped. Victims are chosen least
recently used first, among ontologies that are resident, unpinned and not
being read, until the next ontology fits.

## Reloading and verification

Reading an evicted ontology reloads it through the same kind of loader that
found it, from the file recorded in its stub. Only one reload of the same
content runs at a time; other readers wait for it. The reloaded content's
digest must equal the stub's, or the read fails with `ContentChanged`.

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
(183 ontologies, about 13 MiB of axioms) through a registry with a 4 MiB
budget and reads it in dependency order. On an Apple Silicon laptop it
resolved in under a second with 89 evictions, read every ontology with 148
reloads (none twice) and no thrashing, and peaked at 4.9 MiB of axioms: one
FIBO ontology alone is larger than the budget.
