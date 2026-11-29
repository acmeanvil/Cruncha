# Docs and skills, Reviewer A's areas (ADR-0032 design review)

- Revision: 828c1cc.
- Scope: CLAUDE.md (store and engine sections), `docs/design/02-document-model.md` (§3, §5 read; the rest skimmed), `docs/design/03-hurmet-differences.md`, `skills/cruncha-calc-authoring/SKILL.md` (read in full), `crates/cruncha-eval/reference/functions.json` (55 of 113 entries read). `skills/cruncha-templates` was read by the A4 sub-agent; `skills/cruncha-history` was not read.
- Method: each statement was compared with what the area reports found by running or reading. "Reproduced" points to the area report's command.
- Counts: 0 critical, 2 high, 5 medium, 6 low.

## Findings

### DOC-1 (high) The differences list omits behaviours that give wrong numbers

- Where: `docs/design/03-hurmet-differences.md`; `skills/cruncha-calc-authoring/SKILL.md`.
- What: neither says that `-2^2` is 4 (EVAL-3), that `2h` is two hours (EVAL-4), that `12 500` multiplies (EVAL-5), that `3 'm'^2` is 9 m² (EVAL-9), that rounding functions act on the SI value (EVAL-2), or that `lerp` ignores units (EVAL-6). An agent writing calcs from the skill has no warning. Whether these are Hurmet's behaviour or the port's was not established; either way they are not documented.
- Confidence: reproduced (A2 command).
- Fix: fix the engine (A2); until then, a "Traps" section in the skill.
- Test: a skill example file evaluated in CI (each documented statement with its result).

### DOC-2 (high) The skill and ADR-0034 say a `format` calc applies to the calcs after it

- Where: `skills/cruncha-calc-authoring/SKILL.md:37`; `docs/adr/0034-number-display.md:36`.
- What: the engine applies it to the whole document and breaks on a second one (ENG-4). The skill tells agents to "propose a `format` calc only for a section that needs different precision".
- Confidence: read only (tests written, see A3).
- Fix: after ENG-4 is decided, make the three agree.

### DOC-3 (medium) The skill gives `3 ft 6 in` as a way to write a quantity

- Where: `skills/cruncha-calc-authoring/SKILL.md` ("Write units after the number: `100 lbf/ft`, `25 MPa`, `3 ft 6 in`").
- What: `L = 3 ft 6 in` is "Unrecognized unit name: ft 6 in".
- Confidence: reproduced (`review/a/work/calc/c5.txt` through the A2 probe).
- Fix: remove it, or implement it.

### DOC-4 (medium) The function reference says `roundn` "Keeps the unit" and `lerp`'s "xs must increase"

- Where: `crates/cruncha-eval/reference/functions.json` (`roundn`, `lerp`).
- What: `roundn(2.54 'cm', "f0")` is 0 in (EVAL-2); `lerp` neither checks that xs increase (EVAL-11) nor says anything about units, which it ignores (EVAL-6). The examples (`roundn(3.14159, "f2")`, a unitless `lerp`) cannot show either.
- Confidence: reproduced (A2).
- Fix: with EVAL-2, EVAL-6, EVAL-11; give each an example with a non-SI unit.

### DOC-5 (medium) The skill calls `Hz` an angular rate

- Where: `skills/cruncha-calc-authoring/SKILL.md` ("`rpm`, `rev/s` and `Hz` are angular rates").
- What: in the table `Hz` is 1 s⁻¹ and `rpm` is 2π/60 s⁻¹. The next sentences are right (a rad/s result shown in Hz is not divided by 2π). The text does not say that `300 'rpm' = ?? Hz` shows 31.4 (UNIT-3).
- Confidence: reproduced.
- Fix: "rpm and rev/s are angular rates; Hz is a plain rate; converting between them is off by 2π".

### DOC-6 (medium) CLAUDE.md's report promise is wider than the code

- Where: CLAUDE.md, "Same version → byte-identical PDF"; "cells without a usable result print as NOT CALCULATED".
- What: REP-3 (same computer, same preferences) and REP-1 (a calc that computed nothing prints as an ordinary calc); REP-2 (Rust inputs print ERROR).
- Confidence: read only.
- Fix: narrow the sentences or fix the code.

### DOC-7 (medium) ADR-0018's "its later reads then see those values"

- Where: `docs/adr/0018-results-table.md:46`; CLAUDE.md's stored-results paragraph says nothing about Python cells reading Python values.
- What: ENG-1. The invariant to add: a Python cell runs only against upstream Python values of the runs the document shows.
- Confidence: worker half reproduced.

### DOC-8 (low) `store.rs`'s container diagram has no `assets/`

- Where: `crates/cruncha-store/src/store.rs:4-19`; the `doc/` paragraph below it still says "format 2".
- Fix: add `assets/`, and the `assets` column.

### DOC-9 (low) Design 02 §5.2 omits `proposals/` and the `assets` column; §5.3 describes writes that don't exist

- Where: `docs/design/02-document-model.md:166-198`.
- What: the layout lists `data/`, `env/` and `README.md`, which are not built, without marking them; it lacks `proposals/` and the `assets` column of `doc/`. §5.3 speaks of a background `OPTIMIZE` and of a CLI writing "directly using Delta's optimistic concurrency", against the single-writer invariant. §3.3 says frames travel as Arrow IPC through shared memory; values travel as `Plain` JSON.
- Fix: mark what is design and what is built, as §3.3's "Today:" note does.

### DOC-10 (low) `tests/crash.rs` describes kills landing in "merge"

- Where: `crates/cruncha-store/tests/crash.rs:171` ("merge, log write, checkpoint at v%100").
- What: commits have been appends since ADR-0010.

### DOC-11 (low) The engine's header says Rust cells don't run

- Where: `app/src-tauri/src/engine.rs:15`. ENG-8.

### DOC-12 (low) The reference's `atan2` example cannot show the argument order

- Where: `crates/cruncha-eval/reference/functions.json` (`atan2(1 'm', 1 'm')`). EVAL-12.

### DOC-13 (low) CLAUDE.md says a crash "loses at most the changes not yet handed to `commit`" (through `store.rs`'s header)

- Where: `crates/cruncha-store/src/store.rs:21-22`.
- What: true for a killed process; not established for a power cut (STORE-3).

## What held

- CLAUDE.md's store invariants, as far as tested in A1: append-only log with `rev`, squash every 50, sources of 1 KiB and more out of line, assets before the commit and refused when missing, pruning order, single writer, no change to Delta's retention properties, prune only after edits.
- The differences list's rows that were run in A2 behave as written (`mod`, `rem`, `hypot`, `median`, `stddev`, `|A|`, `×`, fixed-format signs, `e`, chained comparisons, compound `@test`, half-integer unit powers, `Δ°C`, `kpsi`).
- The skill's statements on selectors, the display unit having to be compatible, quoted units inside expressions, `@test` forms, data-frame access, descriptions, and "always type a dot" (as a rule; see EVAL-5 for what happens otherwise).
- The 55 reference entries read describe what the function does, except DOC-4 and DOC-12.

## Not reached

- `skills/cruncha-history`, `skills/cruncha-core`, `skills/cruncha-code-cells`, `skills/cruncha-calc-review`.
- The other 58 reference entries.
- CLAUDE.md's layout table and command list (test counts such as "371 strings" were not verified).
- `docs/design/02` §1, §2, §4, §6 to §8; `docs/research/`; the spike write-ups' numbers.
