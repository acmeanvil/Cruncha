# ADR-0032: A design review of Cruncha to date: one lead agent and two reviewers, findings with reproductions, fixes as work packages

**Status:** Accepted (2026-11-28, by the owner: run it once the major design work is done, after ADR-0031 items 9–13, and before the help documentation of ADR-0033 is written)
**Date:** 2026-11-28
**Deciders:** acmeanvil

## Context

Cruncha has grown quickly: 31 ADRs, 16 crates, a Tauri app, two sandboxed code kernels, a Typst report engine, an agent interface, a template library converted from Lacewing Lab, a Windows port and, now, image blocks. Each piece was tested as it was built. Nothing has yet looked at the whole for:

- defects that sit between pieces;
- promises an ADR makes that the code doesn't keep;
- engineering results that are wrong but plausible;
- the app as a user meets it.

The owner asked (2026-11-28) for a design review modelled on the one done for Puzzle: `~/Developer/Puzzle/docs/adr/0090-design-review.md` and its reports in `docs/adr/0090/`. What that review got right, kept here:

- **A finding is a work item.** Each one has:
  - an ID;
  - a severity;
  - `file:line`;
  - how to reproduce it;
  - a fix;
  - the test that proves the fix.

  A later session can take a finding cold.
- **It says how far to trust it.** Each finding says whether it was reproduced or only read. A "read only" finding is a lead to reproduce, not a fix to make on faith.
- **The summary names patterns, not just bugs.** The same mistake in five places is one decision, not five fixes.
- **The fixes become work packages**, each sized for one session, with "done when" criteria.
- **It lists what it didn't cover**, so silence isn't read as a clean bill.

What changes for Cruncha, by the owner's decision (2026-11-28): **one lead agent and two reviewers**, not eleven. That fits a single-developer project and keeps the cost bounded. It also means the areas must be chosen with care and the reviews must go deep on the parts where a defect would mislead an engineer.

## Decision

### 1. Who does what

**The lead agent** (one Opus session, the one that writes this record):

- splits the areas between the two reviewers (§2), writes their briefs, and prepares the scratch copies;
- **re-runs every critical finding itself** before the summary calls it critical;
- reads each report, and sends a reviewer back for a second pass where whole files were skipped (Puzzle needed four second passes);
- writes the summary (§4) and the work packages, and keeps the coverage list honest;
- doesn't review an area itself, so it stays the check on both.

**Two reviewers**, read-only agents, each with its own scratch copy:

- **Reviewer A: correctness and data.** Is what Cruncha computes, stores and prints right?
- **Reviewer B: the app and its edges.** Does the app behave, and is it safe and usable where it meets the user, other programs and other platforms?

Reviewers never edit the repository. They run things only on copies under the scratchpad: the sample document, the built-in templates, documents they create, the test suites. Scripts they write stay in the scratchpad and are named in their reports.

### 2. The areas

Each reviewer works through its areas in order. The first ones are those where a defect would give a wrong number or lose work.

**Reviewer A: correctness and data**

| # | Area | Scope | IDs |
| --- | --- | --- | --- |
| A1 | Store and history | `cruncha-store`: commit, squash, time travel, restore, prune and archive order, pins, blobs, assets (ADR-0031), proposals, results; the crash test's coverage; the CLAUDE.md store invariants one by one against the code | STORE |
| A2 | Calc engine | `cruncha-lang`, `cruncha-eval`, `cruncha-units`: unit checks, display rounding, the ADR-0022/0025 corrections, errors that should be refusals; spot checks against hand calculations | EVAL, UNIT |
| A3 | Evaluation and staleness | `engine.rs`, `cruncha-graph`: graph order, memo invalidation, Python and Rust input hashes (`RESULT_FORMAT`, base hashes), stored results shown or rerun when they should be | ENG |
| A4 | Templates | the built-in library: each template's equations against its cited source (a sample per section, every one where the reviewer has the reference), units, worked examples that test what they claim, table templates against the standard's table | TPL |
| A5 | Reports | `cruncha-report`: NOT CALCULATED never printed as a pass; `@test` from `Outcome::check`; determinism (same version, same bytes); figures and images; provenance and revisions | REP |

**Reviewer B: the app and its edges**

| # | Area | Scope | IDs |
| --- | --- | --- | --- |
| B1 | Editor and front end | `app/src/lib/editor/`, DocSync, clipboard (ADR-0024), node views, the reference panels, settings: bugs, lost edits, races between saves and runs | UI |
| B2 | Usability | the core tasks, counted in steps and screenshotted, from a fresh install: a new calc package, a template inserted and its inputs bound, Python cell run, a snapshot issued as Rev A, a report exported, an image inserted and cropped, an agent asked to propose a change | UX |
| B3 | Code cells and sandboxes | `cruncha-kernel-py` (macOS profile, Windows AppContainer), `cruncha-kernel-rs` (wasmtime, WASI context), the trust rule, interrupts, worker protocol: an escape test per promise in CLAUDE.md | SBX |
| B4 | Agents | `cruncha-mcp`, `cruncha-acp`, `cruncha-agent`, the agent panel: auth, origins, proposals never written directly, staleness, tokens and keys never logged or sent to the page, the ACP and MCP flows end to end | AGENT |
| B5 | Platforms, packaging, scale | Windows paths, keys and children (ADR-0030); the dmg; a 1,000-cell document and a 300-image document: open, scroll, commit, history and memory numbers | PLAT, PERF |

**Both reviewers, at the end:**

- **ADR conformance.** Each reviewer checks the ADRs its areas implement, action item by action item: every "done" tick, and the decisions themselves. IDs: `ADR-<nnnn>-<n>`.
- **Docs and skills.** Whether CLAUDE.md, `skills/` and the design docs describe what the code does. IDs: `DOC`.

**State of the art** is a short closing section of reviewer B's report, not an area. It compares Cruncha with the tools engineers would otherwise use (Mathcad Prime, SMath Studio, Calcpad, Blockpad, Hurmet, Jupyter with handcalcs) and lists gaps worth an ADR. Each claim about another product says whether it comes from the reviewer's knowledge or from a source it could check.

### 3. A finding

Reports go in `docs/adr/0032/<area>.md`, one per area. Each starts with its scope, its method, the machine, and its counts. Measurements are a table. Each finding has this form:

```markdown
### STORE-3 (high) A prune interrupted after the manifest write leaves an asset unreferenced but kept

- Where: `crates/cruncha-store/src/store.rs:1212-1240`
- What: what the code does, and what it should do (the ADR or invariant it breaks, if any).
- Failure: a concrete case a user meets, and what they see.
- Confidence: reproduced (script `scratchpad/review/a1/t4.rs`, output quoted) | read only.
- Fix: the change, specific enough to start on; alternatives if the choice needs the owner.
- Test: the test that fails now and passes after the fix.
```

**Severities:**

| Severity | Meaning |
| --- | --- |
| **Critical** | A wrong result shown as right, lost or corrupted work, a sandbox or auth escape |
| **High** | A wrong result that is visible as wrong, a crash, a promise of an ADR or invariant broken |
| **Medium** | A bug with a workaround, a slow path users will hit, a confusing behaviour |
| **Low** | Polish, naming, a small inconsistency |

Usability findings (`UX`) and state-of-the-art gaps are listed apart from defects, ranked by how often a user meets them.

### 4. This record, when the review is done

The lead fills in this ADR's remaining sections. It stays Proposed until the owner accepts the work list.

- **How it was done:** the agents and models, the second passes, what was run.
- **How far to trust it:**
  - which critical findings the lead re-ran;
  - which rest on a reviewer's run;
  - which were read only.
- **Not covered:** files, platforms and features no one reached.
- **Findings:** counts by area and severity; the critical findings in a table; what held. What held is as useful as what didn't: it says where not to spend time.
- **The patterns behind the findings:** one decision each.
- **Decision:** what is fixed first, and what needs its own ADR.
- **Work packages:**
  - each sized for one session;
  - with its findings, the report to read, and "done when";
  - one commit per package, tests green before each;
  - a package that needs a format or semantics decision stops and asks, per the workflow (ADRs are accepted before format changes).
- **Progress:** each package's result, added as it lands, as Puzzle's record does.

### 5. When it runs, and what it costs

- **When:** after ADR-0031's items 1–8 (images) are built, so the review sees the app as it will ship. ADR-0033's help work starts after the review's critical and high findings are fixed, so the manual describes fixed behaviour.
- **Freeze:** no new ADRs while the review runs (a few hours). Work in progress is committed first, so the reviewers read one revision, named in every report.
- **Cost:** three agent sessions: two long review runs and the lead's. That is far below Puzzle's eleven reviewers plus four second passes. The owner starts it explicitly. It is a multi-agent run, so it is never started on an agent's own judgment.
- **Second passes:** at most one per reviewer, for files its report lists as not reached.

## The review, as done (2026-11-28 to 29)

Revision reviewed: **828c1cc** (main). Reports, briefs and reproductions: [`0032/`](0032/README.md).

### How it was done

- **Lead:** one Claude Code session (Claude Opus 5.5 for the set-up, Claude Fable 5.2 from the start of the review). It wrote the briefs, made a clone of 828c1cc for each reviewer under the scratchpad, re-ran findings, and wrote this section. It reviewed no area.
- **Reviewers:** two general-purpose agents on Claude Fable 5.2, read-only on the code, each with its own clone and build directory. Reviewer A handed area A4 (templates) to a sub-agent of its own, with the reference library mounted, and re-ran that sub-agent's main finding.
- **Interruption:** both reviewers were stopped once by the account's spend limit, about two-thirds of the way through, and resumed the next morning from their saved state.
- **Second passes:** none. What that leaves is under "Not covered".
- **What was run:**
  - A: a model-based store test (4 seeds × 250 random steps, read back after every prune, archive and reopen); eight store cases; 78 calc lines through `cruncha-eval`; all 377 templates' 991 worked examples, 60 results recomputed by hand, and 163 table rows against the standards.
  - B: 9 new vitest files mounting the real `App.svelte` and editor; 28 sandbox probes against the real macOS worker; 20 raw-request cases against the MCP guard; a Rust-cell build probe; a 1,011-cell document timed; licences of 1,008 Rust and 175 npm packages.

### How far to trust it

| Trust | Findings |
| --- | --- |
| **Re-run by the lead** (the reviewer's command, on the reviewer's copy; output matched) | All 12 criticals: EVAL-1 to EVAL-6, UNIT-1, UNIT-2, ENG-1, UI-1, UI-2, SBX-3. Also ENG-2, ENG-3, ENG-4 and REP-1 (reviewer A's app tests had never been compiled; the lead built and ran them: 6 of 6 fail as the findings say), and EVAL-7 to EVAL-10 and UNIT-3 (same run as the criticals). For UI-1 the lead also read the code path (`App.svelte` `load` sets the new document before the editor's content changes; `sync.ts` reads the document id when the commit is sent). |
| **Reproduced by a reviewer, not re-run by the lead** | STORE-1, STORE-2, STORE-5; TPL-1; UI-3, UI-4, UI-6 to UI-9; SBX-1, SBX-2, SBX-4 to SBX-8; AGENT-2, AGENT-6; the "what held" lists. |
| **Read only** (leads to reproduce, not fixes to make on faith) | UI-5 (quit), AGENT-1, AGENT-3 to AGENT-5, AGENT-7 to AGENT-10; PLAT-1, PLAT-2, PLAT-4, PLAT-5; SBX-9, SBX-10; STORE-3; **every A5 report finding except REP-1**; every UX finding; every state-of-the-art claim (the reviewer's knowledge, no source checked). |

Two notes on severity:

- **STORE-1 is re-rated from high to medium.** A prune does delete an open proposal's image after a reopen, at the store. But no route lets an agent propose a new image today (reviewer B tested 24), so no open proposal can hold an image the document doesn't already list. It must be fixed before agents may add images.
- **The eight calc-engine criticals are all real results of this engine.** Which of them Hurmet shares was not checked (no Hurmet source was at hand). EVAL-3, EVAL-4 and EVAL-5 are probably Hurmet's own parsing rules. That changes how they're fixed (a deliberate difference, recorded), not whether an engineer is misled.

### Not covered

- **The running app.** Nobody drove the window: WKWebView focus and blur, quit (UI-5), drag and drop, IME, screenshots. All of B2 (usability) is from reading the code.
- **Reports (A5).** No PDF was rendered, `cargo test -p cruncha-report` was not run, and `tex.rs` and `overlay.rs` were not read. A5 is the thinnest area; a second pass could take it.
- **Rust cells end to end** in the engine (A3); the intermittent test `agents_read_archived_snapshots_and_the_save_log` (112 of 112 runs passed; the one lead is the millisecond VACUUM threshold in `Store::archive_before`, STORE-9).
- **Store:** kills between individual prune steps; migration of real format 2–6 containers; a power cut (STORE-3 is read only).
- **Calc engine:** loops, modules, dates, most of data frames, 58 of the 113 function-reference entries; the golden suites were not re-run.
- **Templates:** fits, GD&T, most of brakes, drives, vibrations, stress and fastening.
- **Windows and Linux on a real machine; the dmg; a third-party agent end to end;** `cruncha-agent`'s provider clients; the crop, annotate, adjust and reduce dialogs beyond their maths; Settings, History and Library components.
- **Docs:** `skills/cruncha-history`, `cruncha-calc-review`; `docs/TODO.md`.

### Findings

Defects by area (the reviewers' severities, STORE-1 re-rated):

| Area | Critical | High | Medium | Low |
| --- | --- | --- | --- | --- |
| A1 Store and history | 0 | 0 | 4 | 5 |
| A2 Calc engine | 8 | 3 | 6 | 5 |
| A3 Evaluation and staleness | 1 | 3 | 3 | 2 |
| A4 Templates | 0 | 1 | 2 | 2 |
| A5 Reports | 0 | 0 | 3 | 4 |
| B1 Editor and front end | 2 | 3 | 4 | 5 |
| B3 Code cells and sandboxes | 1 | 2 | 4 | 3 |
| B4 Agents | 0 | 1 | 4 | 5 |
| B5 Platforms, packaging, scale | 0 | 0 | 2 | 5 |
| **Total: 93** | **12** | **13** | **32** | **36** |

Apart from these: 24 documentation findings (2 high), 14 usability findings, 9 state-of-the-art gaps, and 24 ADR-conformance entries that point back to the findings above.

**The criticals** (each re-run by the lead):

| ID | What happens | Where |
| --- | --- | --- |
| EVAL-1 | `min`, `max`, `sum`, `mean`, `hypot` of two vectors are wrong: `max([1;2;3],[4;0;6])` is `[1;2;3]` | `cruncha-eval` functions |
| EVAL-2 | `round`, `ceil`, `floor`, `roundn` round the SI value: `round(250 'cm')` is 300 cm, `round(5.3 'in')` is 0 in | `cruncha-eval` functions |
| EVAL-3 | `-2^2` is 4, `10^-2^2` is 10,000 (while `-a^2` is −a²) | lexer: signed number literals |
| EVAL-4 | A number directly followed by a name is a unit even when the document defines the name: with `h = 3 m`, `2h` is 7,200 s | lexer: unit after a number |
| EVAL-5 | Digits separated by a space multiply: `12 500 × 2` is 12,000, `3 000` is 0. ADR-0034's space styles show numbers this way | lexer: implicit multiplication |
| EVAL-6 | `lerp` ignores the units of all three arguments | `cruncha-eval` functions |
| UNIT-1 | `1/°C` and `1/°F` keep the temperature offset: `12e-6 1/°C` is 273.150012 1/K | `cruncha-units/src/units.rs:408-416` |
| UNIT-2 | `mmHg` is 133 Pa, `inHg` 3,378 Pa, and `barg` has no gauge offset | `cruncha-units/src/table.rs` |
| ENG-1 | A Python cell reading another Python cell's value gets whatever the worker last held under that name: the document shows `a = 2` beside `b = a + 10 = 14`, and the wrong run is stored | `engine.rs`, `python/cruncha_worker/main.py` |
| UI-1 | A keystroke between a tab switch and the other document appearing is saved into the other document | `App.svelte` `load`, `sync.ts` |
| UI-2 | After a failed save, leaving the tab and coming back shows the unsaved edit as "Saved"; closing loses it | `sync.ts` `load`, `App.svelte` `leaveTab` |
| SBX-3 | A Rust cell reads any file the user can, and the app's environment, when it is compiled (`include_str!`, `option_env!`); the value comes back as its result | `cruncha-kernel-rs` build |

**What held** (where not to spend time):

- **The store's core.** Every version, snapshot and asset read back as committed through 1,000 random commits, prunes, archives and reopens; a dormant document never prunes; a future format is refused untouched; a gap in the log fails loudly; the crash test passes.
- **The calc engine's arithmetic and unit algebra.** 60 of 62 conversions exact, dimension checks refuse, exact rationals hold, ADR-0034's display is as documented, `@test` never passes on an error.
- **The templates' equations.** 991 worked examples pass, 60 key results agree with hand calculation, 163 table rows agree with the standards; the one numeric defect is TPL-1.
- **The Python sandbox on macOS.** 28 file, network and process probes refused as promised (the gaps are SBX-4, SBX-5, SBX-7).
- **The MCP guard** (19 of 20 raw-request cases), **agents and images** (no route adds one), **proposals** (an accepted Python cell waits for Run).
- **The page.** No document or agent text reaches the DOM as markup; links are checked twice; the CSP has no eval and no remote sources.
- **The image maths** (crop, turn, mirror, free rotation, annotations: property tests pass), **cell identity** under split, join, paste and rows, and the `isEmpty` pattern (no sibling found).
- **Scale.** 1,011 cells: open 113 ms, a mid-document edit 196 ms, evaluate all 631 ms, typeset 1.9 s (debug build). Nothing needed a finding.
- **Licences.** Nothing GPL-incompatible in 1,183 packages.

### The patterns behind the findings

One decision each, not one fix per finding.

1. **Hurmet's reading of numbers was ported, not audited for engineering use.** A sign, a unit or a second number next to a number literal is decided by the lexer, before the document's names or the usual precedence get a say (EVAL-3, 4, 5, 9, 14; and the unit table's values, UNIT-2 to 5). *Decision needed:* Cruncha reads numbers as an engineer writes them, each change recorded in `docs/design/03-hurmet-differences.md` and checked against the template library, which is the regression test.
2. **Some built-ins work on the SI magnitude and forget the unit** (EVAL-2, 6, 7, 8, 10, 11; UNIT-1). *Decision:* every built-in states what it does with units (keeps, requires equal, requires none, converts), and one table-driven test checks each function against a quantity in a non-SI unit.
3. **A save belongs to "whatever is on screen when it is sent", and a save cannot fail out loud** (UI-1, 2, 3, 4, 5, 9, 12). *Decision:* a save is bound to its document when the edit is made; `flush` reports failure; nothing leaves a document (switch, close, quit, accept, export) without asking it.
4. **Identity is trusted where content should be checked.** Trust follows the document's id (SBX-1); worker values are found by name (ENG-1, 2); a stored result is found again instead of run (ENG-3); "not run on this computer" is a host name (AGENT-3); a cell id is accepted into any document (UI-1's backend half). *Decision:* whatever stands for content carries a hash of it, and the check happens at the point of use.
5. **The sandbox is drawn around the run, not around everything a document's code touches** (SBX-3: the build; SBX-4: the environment; SBX-2 and PLAT-2: a cell that won't stop; SBX-6: limits enforced by the process they limit; PLAT-1: Linux has none). *Decision:* the boundary is the life of the code (compile, run, stop, output), on every platform Cruncha ships for, or the platform says it has none.
6. **Documents promise more than the code keeps** (the two docs reports; ADR-0034 §2 on `format`, written by the lead and wrong: ENG-4). *Decision:* a promise in CLAUDE.md or a skill names the test that keeps it.
7. **Tests that cannot fail** (EVAL-13: the reference test passes on a substring; TPL-2: 33 templates checked only against their own formula; STORE-4: the crash test's reach). *Decision:* an example's expected value comes from outside the thing tested.

### Decision

- **Fixed first:** the 12 criticals and 13 highs, in the order of the packages below (lost work, then wrong numbers, then stale numbers, then the sandbox).
- **ADR-0033's help work starts after packages 1 to 7**, so the manual describes fixed behaviour (§5).
- **These need the owner's decision, and an ADR, before code:**
  - how numbers are read (pattern 1: EVAL-3, 4, 5, 14), a semantics change to the calc language;
  - what trust follows (SBX-1) and what "Stop" guarantees (SBX-2);
  - how a Rust cell's build is confined (SBX-3), which may change ADR-0006;
  - what `format = "…"` means (ENG-4): make the code do what ADR-0034 says, or correct ADR-0034;
  - what the adapter agents may do (AGENT-1) and whether Linux ships without a sandbox (PLAT-1).
- **Not defects:** the 14 usability findings feed ADR-0033 and the interface work; the 9 state-of-the-art gaps are candidates for later ADRs (equation solving, calc plots, typed-in tables and review comments are the ones engineers would miss first).

### Work packages

Each is one session: read the report, fix, add the finding's test, tests green, one commit. A package marked **decide first** stops for the owner before code, per the workflow.

| # | Package | Findings | Report | Done when |
| --- | --- | --- | --- | --- |
| 1 | **Saves can't land in the wrong document or fail silently** | UI-1, UI-2, UI-3, UI-9, UI-12 | b1 | `tabswitch`, `closetab` and `asyncinsert` tests pass; `flush` reports failure and every leave path asks it; the backend refuses a commit for a version the page didn't see |
| 2 | **An open calc and a quit don't lose work** | UI-4, UI-5 | b1 | `calcopen` passes; ⌘Q checked in the running app with an edit inside the idle window |
| 3 | **Built-ins respect units** | EVAL-1, EVAL-2, EVAL-6, EVAL-7, EVAL-8, EVAL-10, EVAL-11, EVAL-13, UNIT-1 | a2 | each line of `repro/a/calc/findings.txt` for these gives its expected value or an error; the table-driven unit test of pattern 2 exists; the reference test compares whole results |
| 4 | **The unit table** | UNIT-2, UNIT-3, UNIT-4, UNIT-5, ADR-0022-2 | a2 | the corrected rows are in `gen_table.py`'s CORRECTIONS with their sources; conversions test to 6 figures |
| 5 | **How numbers are read** (decide first: an ADR) | EVAL-3, EVAL-4, EVAL-5, EVAL-9, EVAL-12, EVAL-14, ADR-0034-2 | a2 | the ADR is accepted; the lexer follows it; every built-in template still passes; the differences doc lists each change |
| 6 | **A Python cell computes from what the document shows** | ENG-1, ENG-2, ENG-3, ENG-7, AGENT-3 | a3, b4 | reviewer A's four `review_a` Python tests pass; `RESULT_FORMAT` bumped if the hash changes; a stored result never suppresses an explicit Run |
| 7 | **`format` and the number display** (decide first: fix the code or ADR-0034) | ENG-4, ENG-5, ENG-6, DOC-2 (A) | a3 | the two `format` tests pass or ADR-0034 is corrected by a superseding note; Python values and unpacked names follow the display |
| 8 | **A Rust cell's build is confined** (decide first: amends ADR-0006) | SBX-3, SBX-9 | b3 | the `reviewb-rustcell` probe passes: no host file or environment variable reaches a cell's value |
| 9 | **Trust and Stop** (decide first) | SBX-1, SBX-2, PLAT-2, UX-4, UX-5 | b3 | a changed copy of a trusted document asks before running; a cell that ignores Stop is killed after a grace period and nothing waits on it under the session lock |
| 10 | **The worker's surroundings** | SBX-4, SBX-5, SBX-6, SBX-7, SBX-8, SBX-10, ADR-0017-1, ADR-0017-2 | b3 | the escape probe's remaining cases pass; stored figure specs are checked like fresh ones |
| 11 | **Store hardening** | STORE-1 to STORE-9 | a1 | `review_a_cases` passes; writes are flushed; the crash test covers proposals, results and deletions |
| 12 | **Reports** (with a second pass on A5: render and read) | REP-1 to REP-7 | a5 | REP-1's test passes; a report of a document with every block kind is rendered and read |
| 13 | **Templates** | TPL-1 to TPL-5 | a4 | EN radii of gyration regenerated to the catalogue's figures; each of the 33 templates has a case from its source or says why not |
| 14 | **Agents** (AGENT-1: decide first) | AGENT-1, AGENT-2, AGENT-4 to AGENT-10, UI-13 | b4 | the log holds no calc source; a proposal's card shows links and code diffs; the guard refuses two Host headers |
| 15 | **Editor, medium and low** | UI-6, UI-7, UI-8, UI-10, UI-11, UI-14, PLAT-3, PLAT-4, PLAT-5, PERF-1, PERF-2 | b1, b5 | `roundtrip` passes; a moved block re-keys only itself |
| 16 | **Docs follow the code** (last) | every DOC finding; the stale ticks in the two conformance reports | a-docs, b-docs | each named sentence is true or gone |

Not packaged: PLAT-1 (Linux sandbox: its own ADR if Linux is to ship), ENG-8, ENG-9 and the remaining lows, which ride with the package that touches their file.

### The owner's decisions (2026-11-29)

- **The work list is accepted** as above, with one addition (package 17).
- **The solutions the reports propose are accepted**, including for the packages marked "decide first": each of those writes its ADR from the report's proposal (0035 how numbers are read, 0036 `format`, 0037 a Rust cell's build, 0038 trust and Stop, 0039 adapter agents, 0040 the Linux sandbox) and then builds it. An ADR that departs from its report's proposal stays Proposed and goes back to the owner.
- **Every Python and Rust sandbox finding is solved in a way that works, on every platform.** Not running Python or Rust cells on a platform is not a solution. So PLAT-1 is no longer "its own ADR if Linux is to ship":

| # | Package | Findings | Report | Done when |
| --- | --- | --- | --- | --- |
| 17 | **The Linux sandbox** (ADR-0040) | PLAT-1, and packages 8 to 10 on Linux | b3, b5 | on Linux a Python cell and a Rust cell (build and run) are confined to the same rules as on macOS and Windows; CI's Linux job runs the escape probes; a sandbox that can't be set up is an error, never an unsandboxed run |

- **Who does the work:** Opus 5.5 agents, one package at a time in separate worktrees, directed by the lead (`0032/briefs/brief-fix.md`). The lead reads each diff, re-runs its tests and merges it; a package is done when the lead says so here.

### Progress

*(Each package's result is added here as it lands.)*

| # | Landed | Result |
| --- | --- | --- |
| 1 | 2026-11-29, `0cdfb6b` | Done. A save carries the document and version its edits were made in (`DocSync.load(cells, {doc, version})`); the `commit` command requires both and `Session::commit_seen` refuses a version the document never had or one older than its last change to shown cells (a window, not the report's strict equality: settings commits, snapshots and prunes don't make the page stale). `flush()` says whether it saved; every way out of the editor goes through `leaveEditor` (freeze, flush, ask on failure). Async inserts check the editor's load generation (UI-9, and three siblings). Tests: `App.saving.test.ts` (7, each failing on the old code), two in `editor.test.ts` for UI-12, one in `session.rs`. Lead re-ran: 131 page tests, 97 backend tests. Not checked in the running app. Left: an image import that finishes while the "unsaved" dialog is open is dropped without a message (to package 15) |
| 2 | 2026-11-29, `84a993f` | Done in code; **not yet checked in the running app** (the checks are listed below the table). What is typed in an open calc (and an image's caption or alt: a sibling) goes into the document on every save and every way out (`commitPending`, called by `freeze()` and `flush()`); the idle save deliberately doesn't take a half-typed calc. Quit is Cruncha's own menu item and goes through the page (`leaveApp`), as closing the window does; on macOS the Dock's Quit, logout and Apple-event quits are routed the same way by adding `applicationShouldTerminate:` to the app delegate (`mac_quit`, new direct dependency `objc2`, MIT, already in the tree). Tests: `App.leaving.test.ts` (13; 11 fail without the fix), two menu tests. Lead re-ran after merging with package 6: 144 page tests, 110 backend tests (4 of 5 full runs; see package 11's note on reopening). Left: Windows logoff (`WM_QUERYENDSESSION`), ⌘S in an image caption, a logout is cancelled rather than deferred, and ⌘Q waits for the page with no fallback if the page is hung (all to package 15) |
| 3 | 2026-11-29, `7957211` | Done. A quantity now carries the unit it was stated in (`value::Stated`), so built-ins that depend on the unit use it: rounding rounds in that unit; reducers of two vectors work element by element; `lerp` checks x against the table and gives the y unit; a unit inside a matrix literal is refused; an unknown display unit is an error; `1/°C` has no offset. Offset scales (°C, °F, psig, barg) can't be added or scaled by a number, their difference is Δ°C, and `mean`/`min`/`max` accept them: so `(T_1 + T_2)/2` is now an error that points to `mean(T_1, T_2)`. rpm shown in Hz (or the reverse) is an error naming the 2π (UNIT-3; the reviewer noted an engineer expects 5 Hz). `tests/units_of_builtins.rs`: a hand-worked row for every built-in, and a built-in without a row fails. The reference test compares whole results (23 examples had passed on a substring). Lead re-ran the reviewers' probe on `findings.txt`: every line of these findings gives its expected value or an error, except `roundn(2.54 'cm', "f0") = ?? in`, which rounds in cm (3 cm = 1.18 in) as the report's own fix says. Left: `Stated` isn't carried into user-function parameters, so fixed-decimal rounding of a dimensioned argument inside a function is an error (to package 5) |
| 4 | 2026-11-29, `d8af31e` | Done. Corrections go through `gen_table.py`'s CORRECTIONS with sources (NIST SP 811, the SI Brochure, ISO 80000-4): mmHg, inHg, the water columns, `barg` as a gauge unit, psig's offset; and rows the review hadn't found: the dalton (1000× too large), Mscfd without a time dimension, the smoot as a mass, the poundal, the footlambert, the arcsecond (evaluated to 0). π to 50 digits, so `cos(60 'deg')` is 0.5. Added atm, torr, cP, St, cSt, nmi, ozf, kcf, arcmin, arcsec. `tests/conversions.rs` checks factors to 6 figures. One template changed (gear centre distance: a check on a knife edge at zero backlash). Left: the Units palette doesn't list the added units (to package 15) |
| 6 | 2026-11-29, `3606815` | Done. The worker keeps each Python value with the input hash of the run that made it; a run names each Python input by the hash the document shows and the worker refuses any other (a failed request, never stored). A cell whose input the worker doesn't hold makes the upstream cell run first (`Engine::evaluate_refilling`). Run always runs (`must_run`: neither memo nor stored result stands in). The environment label now covers the worker's own sources (ENG-7). "Not run on this computer" rests on digests this installation wrote (`ran_here.rs`), not a host name (AGENT-3). `RESULT_FORMAT` 2, worker protocol 2. Tests: `code_cell_tests.rs` (7, on the real worker and toolchain), engine, worker and kernel tests. Lead re-ran after merging with package 1: 108 backend tests. Left: a "Run all here" button (to package 15); the report's "Computed on ‹host›" still prints the row's own field (to package 12); a cell that mutates an array it read changes the held value under the same key (to package 7); a prelude change still needs `CELL_FORMAT` bumped by hand (to package 10) |
| 7 | 2026-11-29, `26ec3c6` | Done. ADR-0036 (the report's proposal: the code does what ADR-0034 promised): a `format = "…"` calc is positional, not a graph name; it applies from where it stands to the next one, and several are allowed (`Engine::formats_in_force`). Python and Rust values and names unpacked from one calc follow the display (ENG-5, ENG-6); nothing runs again for a display change. And package 6's leftover: Python cells no longer share values: the worker keeps a copy from the end of the defining run and each reader gets its own (a 1e6-element array: about 4 ms; a list of 1e6 floats: about 80 ms). Tests: four in `engine.rs` with hand-worked displays, three in the worker's tests. Lead re-ran after merging with packages 2 to 4: 115 backend tests, 30 worker tests. Left: a live preview uses the format at the end of the document, not at the calc being typed (to package 15's successor: the page would have to send the cell's id) |
| 8 | 2026-11-29, `f53578d` | Done on macOS; **Windows written but never run; Linux is an error until package 17**. ADR-0037 (accepted by the owner as written; it departs from the report in two places, both stricter): a cell is built by one `rustc` in a sandbox (empty environment; reads only the toolchain, the prelude's artifacts and the cell's folder; writes only its `out/` and `tmp/`; no network), against a prelude that cargo builds separately from Cruncha's own embedded, locked sources; a sandboxed `cargo` would have needed write access to every document's artifacts. No machine code is loaded from disk any more (SBX-9): the cache is `cell.wasm`, compiled in memory (about 75 ms per cell per session). A lexical check (`scan::refused`) refuses compile-time I/O, escapes from the function body and macros or attributes outside its allowlists, at the cell's line, before the build. `CELL_FORMAT` 3. Tests: `tests/build_sandbox.rs` (the review's probe; the sandbox without the lexical check; the cache). Lead re-ran after merging with packages 1 to 7: 115 backend tests, 20 Rust-cell tests, 11 Python-kernel tests; one test fixture fixed by the lead (a cache folder left from before the prelude changed). Left: the first Rust run after the prelude changes rebuilds it (77 to 140 s here), which two tests showed as timeouts: the app should show that as setup, not as a slow cell (to package 10); stage 1 is not OS-sandboxed (ADR-0037 item 7) |
| 15 | 2026-11-29, `2a395e3` | Done in code; not checked in the running app; the Windows parts never built. A prose cell the editor can't show exactly is a read-only block that keeps its source, and nothing is saved that the user didn't change (UI-6); prose cells keep their `attrs` (UI-8); a moved block re-keys only itself (UI-7); a selection move at 5,000 cells went from 1.4 ms to 0.006 ms and a save from 40 ms to 5 ms (PERF-1); the agent panel sends patches (PERF-2); one scratch folder per document, removed on close and swept at start (PLAT-5, SBX-5); shortcut labels through `keys()` with a scan test (PLAT-3); an owner-only ACL on the connection file on Windows (PLAT-4, unbuilt). The leftovers: an image import during the "unsaved" dialog is inserted on Stay or reported; "Run all here"; ⌘S in a caption; the page acknowledges a quit and the backend exits after 5 s without one; Windows logoff blocks until the page has saved (unbuilt); the Units palette lists every unit, with a test. **Departs from the report (UI-10); confirmed by the owner 2026-11-29:** an imported or agent-accepted cell whose source the user changes is saved as `human`; the report's other option was a fourth state that keeps the origin. Tests: `roundtrip.test.ts` (9; 7 fail on the old code), `scale.test.ts`, `App.editing.test.ts`, `keyLabels.test.ts`, `panelPatch.test.ts`, and Rust tests. Lead re-ran after merging with packages 7 and 8: 164 page tests, 124 backend tests. Left: a macOS logout is still cancelled, not deferred; a prose block's attrs are lost on copy and paste; old-format scratch folders on Windows aren't swept |
| 12 | 2026-11-29, `af3652d` | Done, with the second pass. REP-1 to REP-7 fixed with tests in `report_tests.rs`: a calc that computed nothing, or whose input comes from a code cell that hasn't run, carries `CellResult.not_calculated` and prints NOT CALCULATED (the report no longer matches message text); a calc the report can't typeset prints as text with a note; the content hash covers attributes and parent; only PNG and JPEG renditions are placed; a `@test` without a comparison is an error; a foreign stored result prints its host as the record's claim. **Rendered and read:** an every-block document as four reports (latest, a snapshot, a past version, another computer), text layer checked, bytes identical on a second render. Found by rendering and fixed: the space separator styles printed no thousands separator (REP-8); a long calc ran past the margin (REP-9); an errored calc printed the engine's markup (REP-10); a version edited since its snapshot printed as that revision, now "Draft" (REP-13). A report now uses only its built-in fonts and the families its house style names; a character none has is a warning in the export result (boxes for Chinese, Japanese, Korean, Thai, emoji: ADR-0041 follows). Lead re-ran after merging with packages 8 and 15 (135 backend tests, 11 report tests) and read pages 5 to 9 of the latest report. Left: REP-11 (contents spill), REP-12 (annotation text clipped at the picture's edge: seen by the lead on Figure 6), REP-14 (`1,23 e 4`), REP-15 (vaguer reasons for a past version); the page doesn't show the export's `mathAsText` and `warnings` yet; SVG image text uses system fonts; the test's Plotly figure is a stand-in drawing, so the real figure-to-report path isn't covered |
| 8, follow-up | 2026-11-29, `1fe12f7` to `16b3370` | **The Windows build sandbox works:** CI run 46309134272 on `windows-build-sandbox`, every job green, with every build-sandbox and Rust-cell test. Its first run failed three ways: error 203 (Windows needs `USERPROFILE` and `LOCALAPPDATA` in a process's environment to start it in an AppContainer; the build now gets only `windows::BUILD_ENVIRONMENT`, ten variables), "rust-lld: permission denied" (LLVM's tools list each folder above themselves at start; the build's container gets list and traverse on those folders only: names, not contents), and a clash creating the AppContainer profile in parallel (serialised, with retries). Also: each build has its own folder and renames its module into place (two sessions building one cell used to delete each other's output; test with three sessions); tests use their own Rust cache and a prelude built once, never the app's data folder; the prelude's rebuild is setup, outside any cell's timeout, shown as "Preparing Rust cells…"; the guest no longer embeds the units palette catalog. Lead re-ran after merging with package 12: 135 backend, 21 Rust-cell and 11 Python-kernel tests, clippy clean. Left: the "Preparing…" note flashes for 0.3 s each session; Linux (package 17) |
| 11 | 2026-11-29, `d07b1ed`, `854aea0` | Done; the reopen fix is **not yet confirmed on Linux** (CI after this push). STORE-1: an open proposal's images are listed inside the proposal's own data and kept by a prune (no new column, so no format change: a departure from the report's proposal); `Store::propose` refuses an asset that isn't stored. STORE-2: a re-imported image is protected before its commit. STORE-3: every write is flushed (the manifest fully; blobs, assets and every file delta-rs writes, through `LogIndexStore`, with a barrier flush on macOS): commit p50 22 ms before, 25 ms after. STORE-4: the crash test also covers proposals, results and deletions, with a printed seed. STORE-5: unknown manifest fields survive a rewrite. STORE-6: an older container is upgraded on its first write, never on open. STORE-7: the saves limit and floor count saves, not maintenance versions (two tests that asserted the old arithmetic now derive the cutoff from their own commits). STORE-8: a failed squash doesn't fail its commit. STORE-9: VACUUM's threshold comes from the removes' own deletion times, not a clock. The reopen race: a lock belongs to the open file, and a child process forked at that moment kept a copy of its descriptor; `Store` now unlocks before closing (`tests/lock.rs` reproduces it every time without the fix). Lead re-ran after merging with the package 8 follow-up: store 88 tests including crash and the model test, 136 backend tests, clippy clean. Left: the 1,000-step model run wasn't done; the checkpoint a prune writes isn't flushed through `LogIndexStore` (covered on macOS by the manifest's full flush, by reasoning); no "ask before upgrading" prompt for an older container |
| 12, follow-up (fonts) | 2026-11-29, `3aa4f00`, `c22da77` | Done. ADR-0041 (accepted by the owner as written): the SIL Open Font License 1.1 is allowed for fonts; Noto Sans Thai and monochrome Noto Emoji are bundled (about 2 MB, pinned by hash, licences beside them, checked by CI's `licenses` job); Noto Sans CJK 2.004 (39.5 MB, pinned) is downloaded on first need after asking, Simplified Chinese the default face; a new font covers only characters the old ones lack, so existing reports are byte-identical (pinned by a test); SVG images and annotations draw with the same fonts, never the system's. Leftovers: an annotation label is kept inside the picture, identically in the editor and the report (REP-12); the contents stay whole (REP-11); `1,23e4` (REP-14); a past version's reasons match the latest's (REP-15); the page shows the export's warnings. **CI fix:** the every-block test failed on Linux and Windows CI (no Python there): its code cells didn't carry the names they define, as a stored document does; it now holds with and without Python and Rust (`CRUNCHA_TEST_NO_PYTHON`, `CRUNCHA_TEST_NO_RUST`). Lead re-ran after merging with package 11: 167 page tests, 143 backend tests, 19 report tests, the report tests again without Python or Rust (11 of 11), clippy clean. Left: no automated test draws a real Plotly figure into a report (a manual check is in `0032/a5-reports.md`, "Third pass"); the owner checks the real CJK download |
| 9 | 2026-11-29, `4170075`, `ce3f7d9` | Done on macOS; the Windows path never run (CI after this push). ADR-0038 (**Proposed**: it follows the report except that it rejects comparing paths and commit actors, which can be forged). **Trust** is bound to each code cell's code (`trusted_code::code_hash` of kind and source, kept in `trusted-code.json` beside the preferences, never in a document): code not approved for the document at open, restore or accepting a proposal waits for Run and is listed; the user's own edit and Run doesn't ask again; old trust entries approve no code, so each trusted document lists its code once after the upgrade. A sibling: a stored result used to count as approval, so a planted row could make new code run. **Stop** interrupts, then kills the worker after 3 s; Restart, Close and Quit kill a busy worker at once and wait at most 2 s (measured 0.01 to 0.04 s with a stuck cell); the worker restores SIGINT after every cell. Rust: Stop wakes a sleeping cell (it ran on for 19.5 s) and is checked at the start, after the build and once the deadline is armed (a Stop during "Preparing Rust cells…" was lost and the cell ran for its hour: found when combined with the package 8 follow-up). The code bar shows one thing at a time: setup, untrusted, new or changed code ("Run it"), then results not computed here ("Run all here"). Every stop test has a hard deadline. Lead re-ran after merging with package 11 and fonts: 172 page tests, 156 backend, 22 Rust-cell, 12 Python-kernel, 88 store, 31 worker tests, clippy clean. Left: the toolbar's "Run code" runs and so approves every code cell, unread new code too (for the owner); a "starting Python" state; `sessions_build_the_same_cell_at_once` failed once on a cold prelude (to package 10) |
| 14 | 2026-11-29, `b51c769`, `aeaa797` | Done in code; not checked in the running app; no Windows path run. ADR-0039 (**Proposed**; stricter than the report in three places: fetch requests are refused too, "always" is never offered for outside actions, error text in the log is replaced by a length and fingerprint). AGENT-1: `cruncha-acp` refuses every `fs/*` and `terminal/*` request with an explicit handler, and by default every edit, delete, move, execute or fetch permission request of an adapter agent (a setting allows them, asked once each); agents start without other providers' key variables; the panel says what each agent reaches. AGENT-2: commits are logged by count and kind, an agent's stderr is never logged, the page logs failures by length and fingerprint; a test drives a real agent session and scans every log record for planted markers. AGENT-4: a panel conversation acts on another open document only after a grant. AGENT-5, UI-13: a proposal card shows a line diff for code and a word diff for prose, and a link's address. AGENT-6: the HTTP guard requires exactly one `Host` header (the old one returned 200). AGENT-7: clients of the external server act as `ai:external:<name>`. AGENT-8: the Claude command reads the token from the connection file, never holds it. AGENT-9: the agent folder is 0700, conversations 0600, with Delete. AGENT-10: the connection file's temporary file is created new. Lead re-ran after merging with fonts and package 9: 177 page tests, 163 backend, 6 MCP, 5 ACP, 17 agent tests, clippy clean. Left: confining adapter agents with the OS sandbox (ADR-0039 item 6); a grant for the external server (item 7); an "accepted from AI, not yet run" label; removing a document's agent folder when its trust is forgotten; marking a document private; uncaught page errors still log their message and stack |
| 5 | 2026-11-29, `4f4795c`, `91f88d1`, `0c204d3` | Done. ADR-0035 (**Proposed**; its rules are the owner's decisions of 2026-11-29: "avoid implicit multiplication altogether", and a mixed fraction written explicitly as `3 + (1/2)`). **Cruncha has no implied multiplication**: a product is written `×` (`*` for matrix products); two factors side by side (`w L`, `2 (a + 1)`, `2h`, `2π`), two numbers in a row (`12 500`, `1’234`), a mixed fraction (`3 1/2`) and a unit after a name (`L 'mm'`) are errors that say what to write, with the calc written out with its operators on a line of its own (`CellResult.writtenOut`). `-2^2` is −4; a comma between digits and a power right after a quoted unit are errors; `atan2` stays x first; the stated unit is kept inside user functions. A unit after a number in a literal (`L = 3 m`) and a quoted unit (`3 'kN'`) are quantities, as before; `sin x` (the function of one factor) stays. A rewriter (`cruncha_eval::explicit_products`) inserts the operators keeping each calc's value; with it 1,894 calcs in 254 template files, the skills, the function reference and the tests were converted, **no template's value changed** (every template evaluated before and after), and "Make multiplication explicit" in the File menu rewrites a whole document as one commit. Hurmet's parser goldens run in Hurmet's reading (65/66, 217/217); its evaluator goldens run through the rewriter (238/250; the 12 differences are listed). Lead re-ran the reviewers' probe (EVAL-3, 4, 5 fixed) and, after merging with packages 9 and 14: 179 page tests, 164 backend tests, the calc, template, report, MCP, agent and kernel suites, the report tests without Python or Rust, clippy clean. Left: a release note for existing documents; `[1,5]` without a space after the comma is a parse error; the conversion's result shows in the error banner; "Make multiplication explicit" not tried in the running app |
| 13 | 2026-11-30, `4f1e73f`, `9a30326` | Done; **no template's formula was found wrong.** TPL-1: the digits were not lost in Cruncha: the ArcelorMittal V2026-1 catalogue prints i_y and i_z to one decimal, mostly cut. The 19 EN I, H and channel tables now compute `i = sqrt(I / A)` from the row's own I and A (the report's fallback): 1,324 radius values changed, the largest IPE 80 i_z 1.0 → 1.057 cm (+5.7 %), some printed values on the unsafe side (UPN 65 i_z 1.3 against 1.252). A test checks all 7,036 tabulated radii against √(I/A); all 11,769 AISC values match the AISC Shapes Database. TPL-2: 46 templates flagged (the 33 and 13 more); 44 have a case from outside their own formula (`basis`: published, table, closed-form or other-method, each cited), 2 state why not (`no_independent_case`: flange bolts, ISO 1940 balancing); the library test fails a template with neither. TPL-3: every output is expected by a case (430 in 133 templates weren't); `expect` compares vectors and text. TPL-4: the ADM taper-flange tables' thickness labels. TPL-5: dry air is 28.966 g/mol. Lead re-ran after merging: the library (3 tests, every template's cases), 164 backend tests, the conversion-table check, clippy clean. Left: weak cases that say so (spherical position: closed form only; two chart readings at 3 to 5 %); older cases the check already recognised were not re-verified; the template format gained two optional keys (`basis`, `no_independent_case`) without an ADR: additive, format version unchanged (in `docs/TODO.md` for the owner) |
| 5 and 9, amended | 2026-11-30, `563ffaa`, `8a390ba` | ADR-0042 (Accepted 2026-11-30), two decisions the owner made after accepting ADR-0035 and ADR-0038. (1) **A function call needs parentheses** straight after the name: `sin x`, `sqrt 2`, `sin (x)` are errors that say what to write, with the calc written out; `√x` stays (an operator); `sin^2(x)`, `sin²(x)` and `sin(x)^2` are all (sin x)². No calc in the repository needed converting; the rewriter adds the parentheses, and the File command is now "Make multiplication and function calls explicit". (2) **"▶ Run code" runs only code this computer approved** for the document and lists the new or changed cells it left, unless `Prefs.run_code_runs_new_code` (Settings → Trusted documents, off by default, warned as insecure, confirmed when turned on; never from a document or an agent). "Run all here" follows the same rule; the MCP `run` tool never runs or approves code. Lead re-ran after merging with package 13: 181 page tests, 32 Rust test binaries (calc, templates, report, app, MCP), clippy clean. Left: `log!(n)` can't be written; `f′(y)` gives a garbled error; an agent's `run` can wait 120 s when nothing has asked for the document's results since it opened |
| 10 | 2026-11-30, `ea7979e` to `7b1ec99` | Done on macOS and Windows (CI run 46433240254 on `windows-worker-limits`, every job green); Linux has the limits but not the confinement (package 17). SBX-4: the worker gets six variables, not the app's sixty (the review's probe read a planted API key); the Rust prelude's build gets an allowlist too. SBX-5: a scratch folder of its own for every worker start. SBX-6: limits enforced from outside the worker (`cruncha_kernel_py::limits`): a watchdog kills a worker over its memory (half the machine's, at least 2 GB), scratch space or idle-CPU limit, with a message naming it; `RLIMIT_FSIZE` and no core dumps before exec; the Windows Job Object caps memory; every answer is read under per-kind caps with a deadline, and outputs are cut to fixed sizes with a note (52 MB of printing arrives as 200 kB); starting a program is refused with a message; Rust cells get 2 GB. ADR-0017-1: stored outputs are checked like fresh ones. SBX-8, SBX-10: the figure sanitizer repeats until nothing changes; report SVGs keep no outside references. Also: the app's Rust-cell tests had been **silently skipping on CI** in two files and now run on Windows with a launcher that fails loudly; `login_path` is tested with stub shells, its timeout 10 s and its fallback logged; a stored Rust result made with an older prelude no longer counts as current (`Cells::env_label` covers the prelude and the generated code); a cell queued behind a running cell in a newer version never ran (found by the new tests); a "starting Python…" state. Lead re-ran after merging with packages 13, 14 and ADR-0042: 183 page tests, 172 backend, 35 Rust test binaries (kernels, store, calc, MCP), 31 worker tests, clippy clean. **Not fully solved (SBX-7):** a cell can still tell whether a path exists (not its size or dates), and read the host name (NumPy needs the call at import). Left: stored rows are read whole before they are cut; an idle-CPU kill is only in the log; the app's Python-cell tests skip on Windows CI; the cold-prelude failure was not reproduced (its likely cause, concurrent stage-1 builds, is fixed) |
| 16 | 2026-11-30, `cff36bb` to `c134dfd` | Done. CLAUDE.md rewritten: each invariant names the test that keeps it or says "no test". The skills' calc examples are evaluated by tests (`crates/cruncha-eval/tests/skills.rs`, `crates/cruncha-templates/tests/skill_example.rs`); the function reference corrected; design docs 02 and 03, the store's header, ADR index notes and stale ticks follow the code; `docs/CHANGES.md` is the release note ADR-0035 and ADR-0042 asked for; a store test that no retention table property is ever set. Lead's re-run: eval, lang, units, templates, the store's retention tests, workspace clippy, `npm test` 183/183. **Found, not fixed (in `docs/TODO.md`):** a Rust cell can read the wall clock and random numbers (the documents now say so; the owner decided on 2026-11-30 to leave them for now); `@test` on a non-boolean is an error only in the app's engine; evaluator defects (`accumulate`, `factorial(0.5)`, `number("abc")`, `gcd`); invariants with no test. |
| 17 | 2026-11-30, `479c4e0` to `7e024e0` | Done on CI; ADR-0040 (Accepted 2026-11-30). On Linux the Python worker and a Rust cell's build run under Landlock (files) and a seccomp filter (no sockets, no new processes for the worker, nothing done to other processes), applied between fork and exec, with no new dependency and no launcher. The runner (ubuntu-24.04, kernel 7.0, Landlock ABI 8) refuses unprivileged user namespaces, which rules bubblewrap out. A computer that can't sandbox says why and runs no code cells; a Mac without `sandbox-exec` used to start the worker unconfined and is now an error too. CI's Linux job sets up Python and Rust and fails on any skipped cell test (`CRUNCHA_TEST_REQUIRE_CELLS`): escape probes, limits, the Rust build sandbox and the app's code-cell, stop and limits tests ran confined (run 46507037559). Found on the way: rustc couldn't start its linker inside the sandbox (Linux builds name it by path); and on Windows, launchers started together raced creating the AppContainer profile (run 46524209734), so the launcher now only derives its SID. The lead's review of the filter closed one gap (a build could `clone` into a new user namespace) and added a test that runs the filter (green on Linux, run 46529891278). **Left:** a cell can learn a path's existence, size and dates on Linux; nothing has run on a Linux desktop or as a package. |

**To check in the running app (package 2):** (1) type and press ⌘Q within a second; reopen: the text is there. (2) Change an open calc's source without Enter, ⌘Q; reopen: stored. (3) The same with ⌘W, ⌘⇧] and back, ⌘T, and the window's close button. (4) ⌘S inside a calc's textarea: Saved, editor stays open. (5) Two tabs, an edit in each, ⌘Q within a second: both kept. (6) Make a save fail (a read-only document), ⌘Q: asked; "Stay here" keeps the app and the edit. (7) Dock icon → Quit with an edit pending: as ⌘Q; the debug log shows "quit handler installed" at start. (8) Log out with an edit pending: Cruncha interrupts the logout, saves and quits. (9) On Windows: File → Exit and Alt+F4.

**To check in the running app (package 15):** (1) a document with a stored result from another computer, trusted: the code bar offers "Run all here". (2) Make a save fail, paste a large screenshot, switch tab, "Stay here": the image appears; lose the edits instead: a message says it wasn't inserted. (3) ⌘S in an image caption: Saved, focus kept. (4) Drag an image to the top of a long document: the history says "edit image", not "edit N cells". (5) ⌘Q: the debug log shows "quit: the page acknowledged the request". (6) After quitting, `ls $TMPDIR | grep cruncha-worker` shows none from this session. (7) Units palette (⌘⇧U) lists atm, torr, cP, cSt, kpsi, Δ°C, Ω. (8) On Windows: log off with an edit pending; `icacls` on `agents\server.json` shows only the owner and SYSTEM.

**To check in the running app (package 9):** (1) a copy of a trusted document with a cell added elsewhere: the banner lists that cell and nothing runs until "Run it". (2) Edit your own Python cell, Run, close and reopen: no banner. (3) A document from elsewhere: the banner has the sandbox sentence and the cell list; "Run this time" asks again next time, "Always trust" doesn't. (4) Run a cell with `import signal; signal.signal(signal.SIGINT, signal.SIG_IGN)` and then `while True: pass`, press ■ Stop: "Stopping…", and about 3 s later "Stopped: the cell didn't respond…". (5) The same cell, then ↻ Restart, ⌘W or ⌘Q: each returns at once. (6) A Rust cell sleeping 60 s, Stop: stops at once. (7) Settings → Trusted documents → Forget: the next open asks again.

**To check in the running app (package 14):** (1) the Agent panel's picker preselects Cruncha agent; choosing Claude Code shows "A program on this computer…". (2) Ask Claude Code to create a file: the transcript shows "Refused: …" and no prompt; with Settings → Agents → "Let adapter agents act outside the document" on (and a new agent start), the prompt has no "Always allow". (3) Ask the agent to read another open tab: the panel asks; Allow, and the read works. (4) A proposal changing one line of a Python cell shows one red and one green line; a proposed link shows its address. (5) Settings → Agents outside Cruncha: the Claude command has no token in it and works in zsh. (6) After a session, the Log tab has no calc text in its "commit" lines. (7) The `agents` folder under the app's data shows `drwx------`. (8) Earlier conversations → Delete removes one.

**To check in the running app (ADR-0042):** (1) `y = sin x = ?` shows "A function call needs parentheses: write sin(x)." with "Written out: y = sin(x) = ?". (2) File → "Make multiplication and function calls explicit" on a copy of a document with `sin x y` and `w L`: one commit, values unchanged. (3) A changed copy of a trusted document, ▶ Run code: the new cells stay unrun and are listed; "Run them" runs and approves them. (4) Settings → Trusted documents: the warning is visible, ticking the box asks first, and the Log shows the setting line.

## Options Considered

### Option A: One lead and two reviewers, by concern (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Low: three briefs, one merge |
| Cost | Three sessions |
| Coverage | Wide but thinner per area than Puzzle's: each reviewer has five areas, so depth goes first to the areas where a defect misleads |
| Independence | The lead re-runs the criticals and reviews nothing itself |

**Pros:**
- bounded cost;
- each reviewer sees connections inside its half (store ↔ engine ↔ reports; editor ↔ sandbox ↔ agents);
- the format makes every finding a ready work item.

**Cons:**
- less depth per area;
- a reviewer's blind spot covers five areas, not one. The lead's second passes and re-runs are the guard.

### Option B: One reviewer per area, as Puzzle did (eleven or more)

**Pros:** depth per area; independent eyes on each.
**Cons:** many times the cost, and many reports to merge. The owner chose against it for Cruncha's size.

### Option C: A single agent reviewing everything

**Pros:** cheapest; one consistent view.
**Cons:**
- no independent check on its own findings;
- the context is too small to hold the whole codebase;
- the review would end up shallow everywhere.

Rejected.

### Option D: No review; fix as found

**Pros:** no cost now.
**Cons:**
- defects between pieces, and broken ADR promises, are found by users;
- engineering errors in templates are found late, perhaps in an issued calculation.

Rejected.

## Consequences

- **A work list:** a single list of known defects, each with its reproduction and test, to work through before the first release.
- **A verdict on the ADRs:** each one is checked against the code. Stale ticks are corrected, and ADRs whose decisions the code has outgrown get a note or a superseding ADR.
- **A pause:** new feature ADRs wait a few hours during the review. Its fix packages come before ADR-0033's writing work.
- **Coverage:** some areas will be reviewed thinly. The record says which, and a later focused review can take one.

## Action Items

1. [x] Finish ADR-0031 items 1–8; commit; name the revision the review reads. *(2026-11-28: all of ADR-0031 was finished first; the review read 828c1cc.)*
2. [x] The lead writes the two briefs from §2 and §3 and prepares the scratch copies, then the owner starts the review. *(2026-11-28: `0032/briefs/`; started by the owner.)*
3. [x] Reviewer A: reports for A1–A5, ADR conformance and docs, in `docs/adr/0032/`. *(2026-11-29: seven reports; A5 from reading only.)*
4. [x] Reviewer B: reports for B1–B5, ADR conformance, docs and the state-of-the-art section. *(2026-11-29: eight reports; B2 from reading only.)*
5. [x] The lead: re-run every critical finding; send for second passes where needed; fill in §4 (trust, coverage, findings, patterns, work packages). *(2026-11-29: all 12 criticals re-run; no second pass was sent: A5 is the candidate, in package 12.)*
6. [x] The owner accepts the work list; the packages go into `docs/TODO.md`. *(2026-11-29: accepted, with the reports' proposed solutions and package 17; see "The owner's decisions".)*
