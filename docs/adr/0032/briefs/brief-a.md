# Reviewer A: correctness and data

Read `<review scratch>/brief-common.md` first: it has the rules, the finding format and what's known.

- Your copy: `<copy A>`. Your work folder: `docs/adr/0032/repro/a` (scripts, scratch documents, your
  cargo target directory `docs/adr/0032/repro/a/target`).
- Your reports (in `docs/adr/0032/`): `a1-store.md`, `a2-calc-engine.md`, `a3-evaluation.md`,
  `a4-templates.md`, `a5-reports.md`, `a-adr-conformance.md`, `a-docs.md`.

**The question for you: is what Cruncha computes, stores and prints right?**

## A1 Store and history (IDs STORE-n). Highest priority: lost work.

`crates/cruncha-store`: commit and squash, time travel, restore, prune and archive order, pins,
blobs, assets (ADR-0031, format 7), proposals, results, the log index (ADR-0021).
- Take CLAUDE.md's "Store invariants" one by one and test each against the code: write small
  tests or example programs against tempdir containers that try to break it (history rewritten,
  a prune with no new edits, an asset or blob deleted while a kept version or pin lists it, a
  crash between prune steps, a commit listing an asset that isn't stored, a gap in history).
- What does `tests/crash.rs` actually cover, and which crash points does it not?
- Format migration on open (older containers): is anything rewritten, can a newer format be
  opened by an older reader's rules, what happens to a container with a future format number?
- The asset rules added by ADR-0031: "stored since the last commit" survives prune; bytes counted
  once in `cruncha.blobBytes`; `Store::accept` interrupted between commit and row.

## A2 Calc engine (IDs EVAL-n, UNIT-n). A wrong number shown as right is critical.

`cruncha-lang`, `cruncha-eval`, `cruncha-units` (ports of Hurmet, with deliberate differences
in `docs/design/03-hurmet-differences.md`, ADR-0022, ADR-0025).
- Spot-check results against hand calculations you do yourself: unit conversions (including
  temperature, gauges, compound units, currencies refused without rates), dimension checks that
  should refuse, exact rationals vs floats, rounding and display (`h15`, `f2`, `r3`, `e3`),
  the new number display (ADR-0034: `fN` and the separator styles; a value that rounds to zero,
  negatives, very large and very small numbers, numbers inside matrices and data frames).
- Errors that should be refusals but give a number; cases where a unit is dropped or assumed.
- `@test` and `Outcome::check`: comparisons with units, compound tests, tolerance.
- The function reference (`reference/functions.json`): examples are tested, but are the
  *documented* behaviours right?

## A3 Evaluation and staleness (IDs ENG-n). A stale result shown as current is critical.

`app/src-tauri/src/engine.rs`, `stored.rs`, `cruncha-graph`.
- Memo invalidation: when is a calc re-evaluated, and can an input change without it (the
  `format` variable, the new `NumberFormat` from the meta cell, a redefined name, a deleted
  cell, a cycle that appears and disappears)?
- Python and Rust input hashes (`py_input_hash`, `py_base_hash`, `RESULT_FORMAT`): can two
  different inputs hash the same, or a stored result be shown for inputs it wasn't computed
  from? What is shown for past versions, untrusted documents, another environment?
- Graph rules: order, duplicates, cycles, use-above-definition; `what_if` leaving the memo as it
  was.

## A4 Templates (IDs TPL-n). A wrong equation in a built-in template is critical.

`templates/` (the built-in library; `docs/research/02-lacewing-lab-inventory.md`).
- Sample at least three templates per section and check each equation against its cited source
  where you can (your own knowledge of the standard formula counts; say which it was), the
  units, and whether each worked example tests what it claims (an example that can't fail is a
  finding).
- Table templates (ADR-0027): spot-check rows against the standard's values you know; check the
  generator's units.
- Run `cargo run -p cruncha-templates --example check -- <file>` on what you sample.

## A5 Reports (IDs REP-n).

`crates/cruncha-report`, `app/src-tauri/src/report.rs`.
- A cell without a usable result must print NOT CALCULATED, never a pass; `@test` pass/fail
  from `Outcome::check`; determinism (same version, same bytes) including images, annotations
  (`overlay.rs`), image rows and SVG; the TeX → Typst converter's failure mode (unknown command:
  an error, not a silent drop); provenance and revisions; what a past version or snapshot prints.

## At the end

ADR conformance for the ADRs behind your areas (at least 0003, 0007, 0010, 0011, 0013, 0014,
0015, 0018, 0019, 0021, 0022, 0023, 0025, 0027, 0028, 0034, and the store and report parts of
0031), and docs (CLAUDE.md's store and engine sections, `docs/design/02`, `03`,
`skills/cruncha-calc-authoring`, `cruncha-templates`, `cruncha-history`).
