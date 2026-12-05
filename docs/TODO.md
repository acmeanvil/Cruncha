# Open ADR items

Every action item in `docs/adr/` that is not done, and every CLAUDE.md invariant without a test, as of 2026-12-03. **Partial** means some of it is built; the note says what's missing. Tick the item in its ADR (with a note on what delivered it) and remove it here in the same change.

Order of work agreed on 2026-11-22: ADR-0022's second set (done 2026-11-22) → ADR-0024 (copy and paste of cells, then tabs, then agents across documents) → the ADR-0014 pilot → the recent-version time-travel measurement (ADR-0021 item 5) → the GPU investigation → everything else.

## Next up

| ADR | Item | Status | What's left |
| --- | --- | --- | --- |
| 0024 | 5. (rest) Agent-panel conversations listed per tab (the panel shows the running one and notes its tab) | **Partial** | Everything else in item 5 is built; the panel doesn't list conversations per tab |
| 0014 | 2. `cruncha-templates`: the format, validation, preview, the test runner | Partial | Done: format, validation, test runner (calcs and Python). Left: preview, Rust cells in tests, CI |
| 0014 | 7. Convert Lacewing Lab section by section; the gap templates (uncertainty, atmosphere and moist air, chemistry) | Started | Mechanical engineering done (100 of 101: the size tables are table templates, ADR-0027; the GD&T symbol page stays out); Structural engineering done (30 of 30; its four shape databases are table templates). Next: the other sections. Research 02 §5 tracks it |
| 0025 | Engine issues found by the Mechanical templates, each worked around: exact fractions grow without reduction, so loops in functions slow down and turn NaN after ~35 steps (templates round with `roundSig`); exponent notation (`8e4`) and unit-carrying variables aren't accepted in matrix literals; a complex result with zero imaginary part becomes real, so `real`/`imag` refuse it; worked examples can't compare complex outputs (vectors and text since ADR-0032 package 13); `root` can't be a variable name; `∞` can't be part of a name; no `reyn`, `μin` units (`cP`, `cSt` added by ADR-0032 package 4) | Not started | Needs a decision on the fraction growth (ADR) |
| 0025 | Engine issues found by the Structural templates, each worked around: `max`/`min` of a plain number and a quantity (`max(0, D)`) is a unit mismatch, and an accumulator starting at `0` can't add a quantity (templates write `0 D`); `max` of a vector with units fails; a vector of quantities built inside a function fails ("Matrix elements cannot contain a unit"); `end` can't be a name and the error doesn't say it's reserved; a combining macron in a subscript (`I_z̄`) isn't part of the name; `κ = 1 ksi = ?? ksi` gives "Variable ksi not found"; no `∞` literal | Not started | |
| 0032 | Package 2. An open calc and a quit don't lose work (UI-4, 5) | **Partial** | Built and tested (84a993f); the owner's checks in the running app are listed in the ADR's Progress |
| 0035 | The owner tries "Make multiplication explicit" on an existing document | Not started | ADR-0035 accepted 2026-11-30 |
| 0042 | The owner accepts ADR-0042 (function calls need parentheses; Run code and unread code: built, 563ffaa, 8a390ba) and checks the list in ADR-0032's Progress | **Partial** | |
| 0042 | (left over) `log!(n)` can't be written; a primed function name `f′(y)` gives a garbled error; an agent's `run` can wait 120 s when nothing has asked for the document's results since it opened | Not started | |
| 0032 | Package 5 (left over). `[1,5]` without a space after the comma is a parse error; an info banner for the conversion's result | Not started | |
| 0036 | (left over) A live preview is shown in the format at the end of the document, not at the calc being typed | Not started | The page would send the cell's id with the preview |
| 0037 | 7. Confine stage 1 (the prelude's build); a `cruncha-sandbox` crate | Not started | Later hardening |
| 0038 | The owner checks the list in ADR-0032's Progress | Not started | ADR-0038 accepted 2026-11-30; "Run code" and unread code: ADR-0042 |
| 0038 | 8. The Windows run of Stop and trust on CI | Not started | |
| 0032 | Package 10 (left over). SBX-7's remainder: a cell can tell whether a path exists, and read the host name; stored result rows are read whole into memory before they are cut; an idle-CPU kill shows only in the debug log; the app's Python-cell tests skip on Windows CI (they look for the environment only at `default_base()`) | Not started | |
| 0032 | Package 11 (left over). Confirm the reopen-after-close fix on Linux CI; a 1,000-step store model run (`review_a_model.rs` runs 250 steps per seed: change `run(n, 250)`); flush the checkpoint a prune writes through `LogIndexStore`; ask before upgrading an older container | **Partial** | Built and tested (d07b1ed) |
| 0041 | 5. The owner checks the CJK font download and a CJK report in the running app | Not started | Tests never fetch the real file |
| 0041 | 6. A document or house-style language that picks the CJK face | Not started | Later |
| 0032 | Package 12 (left over). An automated test that draws a real Plotly figure into a report | Not started | Needs the app's window; a manual check is in `0032/a5-reports.md` |
| 0014 | (format) The template format gained two optional keys in ADR-0032 package 13 (`basis` on a test case, `no_independent_case` in the front matter): the owner says whether that wants its own ADR | Not started | Additive; format version unchanged |
| 0032 | Package 13 (left over). Re-verify the older template cases against their sources; stronger cases for spherical position and the two chart readings | Not started | |
| 0039 | The owner checks the list in ADR-0032's Progress | Not started | ADR-0039 accepted 2026-11-30 |
| 0039 | 6. Confine adapter agents with the OS sandbox, per platform | Not started | Later |
| 0039 | 7. A grant for the external server's access to other open documents | Not started | |
| 0032 | Package 14 (left over). An "accepted from AI, not yet run" label on a cell; remove a document's agent folder when its trust is forgotten; mark a document private; uncaught page errors log their message and stack | Not started | |
| 0032 | Package 15 (left over). The owner checks the list in the ADR's Progress; a macOS logout is cancelled, not deferred; a prose block's attrs are lost on copy and paste; old-format scratch folders on Windows aren't swept | **Partial** | Built and tested (2a395e3) |
| 0032 | Package 8 (left over). The "Preparing Rust cells…" note flashes for 0.3 s each session | Not started | |
| 0032 | Package 17 (left over). Run on a real Linux desktop and as a packaged app (only CI so far). On Linux a cell can still learn a path's existence, size and dates (`stat`), and a build may start any number of processes | Not started | |
| 0040 | 5. A metadata right, if a Landlock ABI adds one; pathname Unix sockets (ABI 9) as a second line behind the `socket` refusal | Not started | Later |
| 0032 | Package 16 (left over). CLAUDE.md invariants with no test: the store's check that the committed version is the expected one; `mac_quit` and Windows `WM_QUERYENDSESSION` (need a session to end); the app page's CSP (no `unsafe-eval`, only the figure scheme in `frame-src`); `stored::retain_after_prune`; the Windows ACL of `server.json` read back; API keys never in `preferences.json` or the page (`secrets.rs`). A power cut can't be tested | Not started | |
| 0032 | Package 16 (found, not fixed). Evaluator defects the reference audit met: `accumulate(1, 2, 3)` is 0 and `accumulate` of a matrix gives `)`; `factorial(0.5)` is 0 (`0.5!` is an error); `number("abc")` is 0; `dataframe` of inline vectors prints "undefined" headings; `gcd` takes only two arguments | Not started | Each needs a decision (error or value) and a row in `units_of_builtins.rs` |
| 0033 | 1–8, 10. Help documentation: `cruncha-help`, the command table and menus, generated references, the Help panel and F1, context menus, the Help menu, the PDF manual, the first pages, the static site | Not started | Accepted 2026-11-28; written after ADR-0032's packages 1 to 7. Item 9 (licence: GPL-3.0-or-later) done |
| 0021 | 5. Recent-version time travel: tombstone expiry (needs its own ADR) against checkpointing more often, on a quiet machine | Not started | |
| 0044 | The owner accepts or amends ADR-0044 (a fuller formatting toolbar: tiers of formats, each end to end) and decides its tiers; then items 2–6 | Not started | Proposed 2026-12-01. The simple Format row is built and the owner tried it (2026-12-01: "looks good and everything works") |
| 0045 | The owner tries regular expressions in the running app (the `.*` button: a pattern, one that doesn't read, Replace with `$1`) | Not started | Built and tested without a window, 2026-12-03 |
| 0046 | (left over) Assumptions for symbolic results (`assume(L > 0)`); infinite limits for `integral`; a second engine (Giac) | Not started | Symbols are real; integral limits finite |
| 0048 | 3 (rest)–6. An implicit ODE method for stiff equations; a solution's samples for Python cells (`T.t`, `T.values`); u-dependent coefficients in heat; Laplace and Poisson on a disk and an annulus; templates from Lacewing's ODE and PDE calculators | **Partial** | `ode(…)`, `heat(…)`, `wave(…)` and `poisson(…)` on a rectangle built 2026-12-04 |
| 0050 | §8's later stage: Python cells returning chart data; lines through `heat` and `poisson` fields; pan | Accepted | Items 1–7 done 2026-12-05 |
| 0052 | 8. Later, optional: Mathcad's Ctrl+G (§4). Item 6: the help system, when there is one, says how to type symbols | Partial | Items 1–5 and 7 done 2026-12-05 |
| 0051 | From item 7: the stress–strain model inserting the Ramberg–Osgood template (Lacewing's model is ASME VIII-2 Annex 3-D with a Ramberg–Osgood fit through it; needs the owner's decision) | Partial | Items 1–8 done 2026-12-05; exports read |

## Later

| ADR | Item | Status | What's left |
| --- | --- | --- | --- |
| 0001 | 2. Contribution policy (DCO or a CLA) before the first outside pull request | Not started | |
| 0001 | 4. Verify the licence wording of Maxima, Giac, Octave and libqalculate before bundling any | Not started | Only if one is bundled |
| 0002 | 2. Port the unit table (defects fixed) and merge it with Numbat's units | **Partial** | Ported and corrected; the Numbat merge is not done |
| 0002 | 3. Hurmet `.md` importer | Not started | ADR-0007's import rule depends on it |
| 0003 | 3. `results/`, `data/<name>` tables; `assets/` | **Partial** | `results/` done (ADR-0018), `assets/` done (ADR-0031); `data/<name>` not |
| 0003 | 4. Text-mirror export/import; `.crunchaz` zip | **Partial** | The mirror exists for agents; file export, import and the zip don't |
| 0004 | 1. Spike S2: graph over calc and Python cells, rename invalidation, cancellation | **Partial** | Built in the engine; no write-up and no rename-invalidation test |
| 0004 | 2. Section scopes, after user testing | Not started | |
| 0005 | 3. User environments with extra packages; the lockfile stored in the document | Not started | |
| 0005 | 4. Column units for Polars frames; calling Python functions from calcs; SymPy | Not started | |
| 0006 | 3. Calling Rust functions from calcs; crates beyond the prelude; data frames | Not started | |
| 0007 | 1. Always unit-aware in `cruncha-eval`; the import-report rule | **Partial** | The engine is always unit-aware; the import rule waits for the importer |
| 0010 | 4. Python `read_doc` helper and the DuckDB recipe in the docs | Not started | |
| 0011 | 4. `data/*` tables follow the retention policy; pins carry their versions | Not started | Needs `data/*` tables (0003 item 3) |
| 0013 | 3. The `read_doc` helper and DuckDB recipe resolve `source_hash` | Not started | With 0010 item 4 |
| 0013 | 4. Revisit the deletion-vector layout when delta-rs writes them | Not started | Waits on delta-rs |
| 0015 | 4. User report templates (ADR-0014) and a report preview in the app | Not started | |
| 0021 | 4. Remove checkpoints older than the newest few (disk only) | Not started | |
| 0025 | (deferred) ∞ as a number; assigning elements inside a function | Not started | Revisit when a template can't be written without them |
| 0029 | 3. Operation lines: each MCP tool by name, reports, archive, Rust runs, renames | **Partial** | Documents, commits, evaluation, Python runs and proposals log already |
| 0030 | 5. Windows packaging: WebView2 bootstrapper, standalone uv, signing, release workflow | **Partial** | Unsigned test packages only (2026-11-30: `.github/workflows/package.yml` for Windows and Linux, `scripts/build-app.sh` for macOS); nothing installed and run yet |
