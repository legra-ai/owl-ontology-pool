# FIBO imports closure through the registry

Loads the imports closure of the
[Financial Industry Business Ontology](https://github.com/edmcouncil/fibo)
through `owl-ontology-pool`'s `SessionRegistry` and `InProcessPool`, with a
memory budget smaller than FIBO, then reads every ontology in dependency
order. It asserts that the budget forced eviction, that every content was
stored once and reloaded at most once, and that no thrash occurred (the
harness builds its pool with `PoolSettings::for_tests`, so a thrash would
panic). It prints the
pool's counters, the time of each phase, the peak resident set size and one
row per ontology (loads, reloads, approximate size).

The crate is a standalone Cargo workspace. The published crate, its package
contents and its CI test job do not build it.

## Run

```sh
cd integration-tests/fibo
cargo test --release -- --ignored --nocapture
```

The first run downloads the pinned FIBO commit (about 65 MB) into Cargo's
integration-test scratch directory (`CARGO_TARGET_TMPDIR`). Set `FIBO_DIR`
to use an existing FIBO tree, `FIBO_ROOT` to start from another document of
that tree (default `AboutFIBOProd.rdf`) and `FIBO_BUDGET_MIB` to change the
budget (default 4 MiB; the closure is about 51 MiB by the pool's measure).

`tests/project_scan.rs` scans the same tree for its ontologies without the
catalog, prints the time and the peak memory, and checks every name it found
against a complete read of the document. Run only that with
`--test project_scan`.

## Pipeline

1. **Acquire** FIBO `master_2026Q3`
   (`2d73435a4419b66b7c9f44cb9763e35fe8ac7890`) with `curl` and `tar`.
2. **Resolve** from the root document's `file:` IRI. Imports are located
   through FIBO's `catalog-v001.xml`. Each document is admitted to the pool,
   which hashes its bytes and records a stub with its header (read by the
   mapper's document reader) and declared entities. No annotation or axiom
   is kept.
3. **Read** every component in dependency order. The pool decodes each
   ontology with `rdf-xml-codec` and the `owl-rdf-mapping` document reader
   over a per-document quad index, typed by the
   declarations of its imports closure taken from the stubs, and evicts
   least recently used ontologies to stay within the budget.

## Stand-ins for missing imports

FIBO imports the OMG Commons, LCC and MVF ontologies. They are neither in
the FIBO repository nor in its catalog, and their publisher refuses
automated downloads. A missing import is a fatal `ImportNotFound` for the
registry, so the harness wraps the `LocalLoader` in a `StubbingLoader` that
answers each import the catalog cannot locate with an empty document
declaring only that ontology IRI. The report lists how many were stubbed.

## Known gaps

- `owl-rdf-mapping` still refuses axioms whose typing is declared nowhere in
  the closure: in the stubbed OMG Commons, LCC and MVF imports, or in
  vocabularies used without declarations. The harness counts those refusals
  by kind (`MappingRefusals::Skip`) instead of failing. Reloads decode again,
  so refusals are counted once per decode. With `owl-rdf-mapping` 0.0.26 the
  default run counts 36,648 refusals beside 70,315 axioms and 315 ontology
  annotations. It was 36,697 with 0.0.23: since 0.0.24 the mapper translates
  a complete blank restriction that no axiom uses instead of reporting its
  triples as left over (339 left-over triples became 290).
- `FBC/FunctionalEntities/MarketsIndividuals/` alone decodes to about
  24 MiB, more than the default budget. It is never resident: each read
  streams it from the file.
