# ADR conformance, Reviewer A's areas (ADR-0032 design review)

- Revision: 828c1cc.
- Scope: the ADRs behind areas A1 to A5: 0003, 0007, 0010, 0011, 0013, 0014, 0015, 0018, 0019, 0021, 0022, 0023, 0025, 0027, 0028, 0034, and the store and report parts of 0031.
- Method: each ADR's action items were read (every tick), and each decision was compared with what the area reports found. An item is "true" here when the code that delivers it was read or a test of it was run in this review; "not checked" says so. Evidence is in the area reports named.
- Counts: 0 critical, 4 high, 5 medium, 3 low. Every finding here restates one from an area report as a broken promise of an ADR; the reproduction is there.

| ADR | Ticks | Decision kept? |
| --- | --- | --- |
| 0003 hybrid Delta storage | 1, 2, 2b, 5 true; 3, 4 open as marked | Kept (A1 model test). |
| 0007 always unit-aware | 1 partial as marked | Kept in the app (`UnitAware::Always`); but see ADR-0007-1. |
| 0010 append-only log | 1, 2, 3 true; 4 open | Kept (squash leaves every version identical: A1). |
| 0011 retention | 1, 2, 3, 5, 6 true; 4 open | Kept, with ADR-0011-1. |
| 0013 out-of-line content | 1, 2 true; 3, 4 open | Kept (blobs readable at every version after prune: A1). |
| 0014 templates | 1, 3, 4, 5, 6, 8 not re-checked beyond A4; 2, 7 open as marked | See ADR-0014-1. |
| 0015 reports | 1, 2, 3, 5 read; 4 open | See ADR-0015-1. |
| 0018 results table | 1 to 5 ticked | See ADR-0018-1, ADR-0018-2. |
| 0019 other environments | 1 to 4 ticked; read | Kept (read). |
| 0021 log index | 1, 2, 3 true (read; store tests green); 4, 5 open | Kept. |
| 0022 function fixes | 1 to 15 ticked | See ADR-0022-1, ADR-0022-2. |
| 0023 archive | 1 to 4 ticked; store part tested in the model run | Kept. |
| 0025 engine gaps | 1 to 7 ticked | See ADR-0025-1. |
| 0027 table templates | 1 to 5 ticked | See ADR-0027-1. |
| 0028 page breaks | 1 to 4 ticked | Not checked (no report was rendered). |
| 0031 images, store and report parts | store items tested | See ADR-0031-1. |
| 0034 number display | 1 to 3 ticked | See ADR-0034-1, ADR-0034-2. |

## Findings

### ADR-0031-1 (high) "Only prune deletes assets, and only those nothing left needs" does not cover an open proposal

- Where: `crates/cruncha-store/src/store.rs:1782-1796`; ADR-0031's store rules as restated in CLAUDE.md.
- What, Failure, Confidence, Fix, Test: STORE-1 in `a1-store.md` (reproduced). STORE-2 (an image imported again) is the same rule's "stored since the last commit" clause.

### ADR-0018-1 (high) "On a hit … its later reads then see those values" is not true for Python cells that read Python values

- Where: `docs/adr/0018-results-table.md:46`; `python/cruncha_worker/main.py:86-89`; `app/src-tauri/src/engine.rs:1188-1203`.
- What: a stored hit puts values into the engine, not into the worker, and a downstream Python cell reads the worker. ENG-1 and ENG-2 in `a3-evaluation.md`.
- Confidence: the worker half reproduced, the app half read only.
- Fix, Test: as ENG-1.

### ADR-0018-2 (high) Item 3, "look up before queuing a Python job", also overrides an explicit Run

- Where: `app/src-tauri/src/session.rs:1473-1491`, `app/src-tauri/src/stored.rs:50-77`.
- What: ENG-3 in `a3-evaluation.md`: Run finds the stored run and does not run. The ADR says a cell "whose inputs nobody changed doesn't re-run on reopen"; it does not say Run stops working.
- Confidence: read only.

### ADR-0034-1 (high) §2 "a `format` calc applies from where it stands" is not what the engine does

- Where: `docs/adr/0034-number-display.md:36`; `app/src-tauri/src/engine.rs:899-908`.
- What: ENG-4 in `a3-evaluation.md`: one `format` calc applies to the whole document, two break it.
- Confidence: read only (two tests written).

### ADR-0034-2 (medium) §3 "numbers are always typed with a dot" has no error behind it

- Where: `docs/adr/0034-number-display.md:38-44`.
- What: the two space-separated styles display `12 500`; typed back, that multiplies (EVAL-5), and `1,5` becomes a table row (EVAL-14). The ADR chose display-only separators; it did not consider what a number typed the displayed way does.
- Confidence: reproduced (A2).
- Fix: as EVAL-5 and EVAL-14.

### ADR-0022-1 (medium) Items 11 and 13 fixed reducers over one matrix and unit checks; two vector arguments are still wrong

- Where: `docs/adr/0022-fix-hurmet-function-bugs.md` items 11 and 13; `crates/cruncha-eval/src/eval.rs:1363-1395`.
- What: EVAL-1 in `a2-calc-engine.md` (reproduced): `max(v, w)` returns `v`. The ticks are true for what they name; the same functions still return wrong numbers one case further.

### ADR-0022-2 (medium) Item 9 corrected unit rows; `mmHg`, `inHg` and `barg` were not among them

- Where: item 9; `crates/cruncha-units/src/table.rs:164`, `:307`, `:387`.
- What: UNIT-2 in `a2-calc-engine.md` (reproduced).

### ADR-0025-1 (medium) The reciprocal unit form added by item 1 (row "`1/in`, `1/Δ°F`") keeps the offset of `°C` and `°F`

- Where: `crates/cruncha-units/src/units.rs:408-416`.
- What: UNIT-1 in `a2-calc-engine.md` (reproduced): `12e-6 1/°C` is 273.150012 1/K. The row's test uses `1/in` and `1/Δ°F`, where there is no offset.

### ADR-0007-1 (medium) Always unit-aware, but `lerp`, the rounding functions and matrix literals step outside the units

- Where: ADR-0007's decision; `crates/cruncha-eval/src/functions.rs:550-573`, `:268-269`, `:316`.
- What: EVAL-6 (`lerp` returns a bare SI number), EVAL-2 (rounding acts on the SI value), EVAL-7 (quoted units in a matrix literal are dropped), all reproduced. Each breaks "every calculation is unit-aware; the selector only controls the display".

### ADR-0015-1 (low) "Same version, same bytes" is true per computer and per preferences

- Where: ADR-0015 and CLAUDE.md's report invariant.
- What: REP-3 in `a5-reports.md` (read only).

### ADR-0014-1 (low) "A converted template carries at least one case from a cited source": 33 templates have hand checks only

- Where: `docs/adr/0014-calc-templates-and-snippets.md:139`.
- What: TPL-2 in `a4-templates.md` (reproduced by script).

### ADR-0027-1 (low) "Values are stored as the table prints them": the EN shapes' radii of gyration have one decimal

- Where: `docs/adr/0027-table-templates.md:49`; `templates/structural/shapes/en/`.
- What: TPL-1 in `a4-templates.md` (the inconsistency with √(I/A) is reproduced; what the catalogue prints was not checked). Rated high there for its effect; as a matter of this ADR it depends on what the source prints.

## What held

- ADR-0003, 0010, 0011, 0013, 0021, 0023: the invariants they set were tested by the model run and the single cases in `a1-store.md` and held (history never rewritten, squash and prune leave kept versions identical, a dormant document never prunes, snapshots survive through pins, blobs and assets of kept versions survive, a future format is refused).
- ADR-0011 item 2's crash test and ADR-0018 item 1's crash-between-blob-and-row test exist and pass (`cargo test -p cruncha-store`, run).
- ADR-0019: the base hash is used only while a cell can't run here, and is labelled (read).
- ADR-0034: places and separators behave as §1 and §4 say for results, vectors, matrices and converted quantities; negatives that round to zero show no sign (A2, run).
- ADR-0022 and ADR-0025 rows checked by run in A2: `mod`, `rem`, `hypot` of scalars, `median`, sample `stddev` and `variance` with units, the determinant, the cross product, `e` and `j` shadowing, half-integer unit powers, `Δ°C`/`Δ°F`, the unit-after-power error text, chained comparisons and compound `@test`.

## Not checked

- ADR-0014 items 1, 3, 4, 5 (editor, insert flow, library, MCP): Reviewer B's side.
- ADR-0015 item 3 (the bundled font) and ADR-0028 item 3 (page breaks in the report): no report was rendered.
- ADR-0023 items 2 and 3 (app and MCP), ADR-0027 items 3 and 4.
- ADR-0031's report part (§6, annotations, image rows) beyond reading `report.rs`.
- `docs/TODO.md` against the open items (45 lines; not compared).
