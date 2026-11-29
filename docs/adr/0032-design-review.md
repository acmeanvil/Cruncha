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

1. [ ] Finish ADR-0031 items 1–8; commit; name the revision the review reads.
2. [ ] The lead writes the two briefs from §2 and §3 and prepares the scratch copies, then the owner starts the review.
3. [ ] Reviewer A: reports for A1–A5, ADR conformance and docs, in `docs/adr/0032/`.
4. [ ] Reviewer B: reports for B1–B5, ADR conformance, docs and the state-of-the-art section.
5. [ ] The lead: re-run every critical finding; send for second passes where needed; fill in §4 (trust, coverage, findings, patterns, work packages).
6. [ ] The owner accepts the work list; the packages go into `docs/TODO.md`.
