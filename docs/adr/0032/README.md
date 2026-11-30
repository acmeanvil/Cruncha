# ADR-0032 design review: the reports

Revision reviewed: **828c1cc** (main, 2026-11-28). The record, with the summary, the patterns and
the work packages, is [`../0032-design-review.md`](../0032-design-review.md).

## Reports

| Report | Area | Findings (critical / high / medium / low) |
| --- | --- | --- |
| [a1-store.md](a1-store.md) | Store and history (`STORE`) | 0 / 1 / 3 / 5 |
| [a2-calc-engine.md](a2-calc-engine.md) | Calc engine (`EVAL`, `UNIT`) | 8 / 3 / 6 / 5 |
| [a3-evaluation.md](a3-evaluation.md) | Evaluation and staleness (`ENG`) | 1 / 3 / 3 / 2 |
| [a4-templates.md](a4-templates.md) | Templates (`TPL`) | 0 / 1 / 2 / 2 |
| [a5-reports.md](a5-reports.md) | Reports (`REP`) | 0 / 0 / 3 / 4 |
| [b1-editor.md](b1-editor.md) | Editor and front end (`UI`) | 2 / 3 / 4 / 5 |
| [b2-usability.md](b2-usability.md) | Usability (`UX`), from reading | 14, ranked |
| [b3-sandboxes.md](b3-sandboxes.md) | Code cells and sandboxes (`SBX`) | 1 / 2 / 4 / 3 |
| [b4-agents.md](b4-agents.md) | Agents (`AGENT`) | 0 / 1 / 4 / 5 |
| [b5-platforms-scale.md](b5-platforms-scale.md) | Platforms, packaging, scale (`PLAT`, `PERF`) | 0 / 0 / 2 / 5 |
| [a-adr-conformance.md](a-adr-conformance.md), [b-adr-conformance.md](b-adr-conformance.md) | ADRs against the code (`ADR-<nnnn>-<n>`) | they point back to the findings above |
| [a-docs.md](a-docs.md), [b-docs.md](b-docs.md) | CLAUDE.md, skills, design docs (`DOC`; each report numbers its own from 1) | 0 / 2 / 10 / 12 |
| [b-state-of-the-art.md](b-state-of-the-art.md) | Against other tools (`SOTA`), from the reviewer's knowledge | 9 gaps |

Severities are the reviewers'. The record re-rates one (STORE-1, to medium) and says why.

## Reproductions

The reviewers' scripts and tests are kept in [`repro/`](repro/), because a finding's test is the
start of its fix. They were written against scratch copies of the repository, so:

- `repro/a/in-tree/` and `repro/b/in-tree/` hold files that go **inside a checkout of 828c1cc** at
  the same paths (tests that need the app crate's private session, vitest files under
  `app/src/reviewb/`), each with a one-line patch to `app/src-tauri/src/lib.rs` that declares the
  test module. They assert what should hold, so **a failing test is the reproduction**.
- `repro/a/calc/findings.txt` with `repro/a/probe-calc/` (a small crate over `cruncha-eval`) prints
  every calc-engine finding: `cargo run --bin calc -- ../calc/findings.txt`.
- `repro/a/eng/worker_store.py` is the worker half of ENG-1; `repro/a/a4/en_radii.py` is TPL-1.
- `repro/b/probes/` (sandbox escapes, the MCP guard, the Rust-cell build) and `repro/b/proseprobe/`
  are standalone crates. Their `Cargo.toml` path dependencies say `<copy B>`: point them at a
  checkout.
- Paths in the reports that start `<copy A>`, `<copy B>` or `<review scratch>` were the reviewers'
  scratch folders; `docs/adr/0032/repro/a` and `…/b` are where their work folders' sources are now.

### Which reproductions became tests

The fix packages turned most reproductions into the crates' and the app's own tests, which now
assert the fixed behaviour; run those, not the files here. `repro/` is the record of what the
reviewers ran against 828c1cc, where these scripts and tests fail as reported.

| Reproduction | Now kept by |
| --- | --- |
| `a/in-tree/crates/cruncha-store/tests/review_a_cases.rs`, `review_a_model.rs` | the same files in `crates/cruncha-store/tests/` (package 11) |
| `a/in-tree/app/src-tauri/src/review_a.rs` (ENG-1 to ENG-3) | `app/src-tauri/src/code_cell_tests.rs` (package 6) |
| `a/calc/findings.txt` through `a/probe-calc` (EVAL, UNIT) | `crates/cruncha-eval/tests/numbers.rs`, `functions.rs`, `units_of_builtins.rs`, `reference.rs`; `crates/cruncha-units/tests/conversions.rs` (packages 3 to 5) |
| `a/a4/en_radii.py` (TPL-1) | `crates/cruncha-templates/tests/table.rs` `the_en_tables_compute_their_radii_of_gyration` (package 13) |
| `b/in-tree/app/src/reviewb/tabswitch`, `closetab`, `asyncinsert` | `app/src/App.saving.test.ts` (package 1) |
| `b/in-tree/app/src/reviewb/calcopen` | `app/src/App.leaving.test.ts` (package 2) |
| `b/in-tree/app/src/reviewb/roundtrip`, `scale`, `figures` | `app/src/lib/editor/roundtrip.test.ts`, `scale.test.ts`, `figures.test.ts` (packages 15, 10) |
| `b/in-tree/app/src-tauri/src/reviewb_tests.rs` | `trust_tests.rs`, `stop_tests.rs` (package 9), `agent_tests.rs` (package 14), `session.rs`'s commit tests (package 1) |
| `b/probes/sbx` | `crates/cruncha-kernel-py/tests/escape.rs`, `limits.rs` (package 10) |
| `b/probes/rustcell` | `crates/cruncha-kernel-rs/tests/build_sandbox.rs` (package 8) |
| `b/probes/guard` | `crates/cruncha-mcp/tests/http.rs` (package 14) |

Not carried over: `b/in-tree/app/src/reviewb/imagemath.test.ts` (property tests of the image maths, which held), `b/proseprobe` and `a/eng/worker_store.py` (the worker half of ENG-1, covered by the worker's own tests in `python/tests/test_worker.py`).

[`briefs/`](briefs/) has what each reviewer was asked; `briefs/brief-fix.md` is what each fix agent was asked.
