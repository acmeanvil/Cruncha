# Architecture Decision Records

Each significant, hard-to-reverse decision gets one numbered ADR. ADRs are immutable once **Accepted**. To change a decision, write a new ADR that supersedes the old one and update the old one's status line only.

| ADR | Title | Status |
| --- | --- | --- |
| [0001](0001-license-gpl-3.md) | License: GPL-3.0-or-later | Accepted |
| [0002](0002-hurmet-document-model.md) | Hurmet as the basis of the document and calc model (rewritten in Rust) | Accepted |
| [0003](0003-hybrid-delta-lake-storage.md) | Hybrid Delta Lake container as the storage format | Accepted |
| [0004](0004-reactive-graph-unique-names.md) | Reactive dependency graph with one definition per name | Accepted |
| [0005](0005-python-out-of-process-worker.md) | Python cells run in an out-of-process worker | Accepted (trust and Stop: see 0038; Windows sandbox: 0030; Linux: 0040) |
| [0006](0006-rust-cells-wasm.md) | Rust cells compile to WASM and run in wasmtime | Accepted (the build: amended by 0037) |
| [0007](0007-always-unit-aware.md) | Calculations are always unit-aware | Accepted |
| [0008](0008-app-shell-tauri-web.md) | App shell: Tauri with a web UI (not GPUI) | Accepted |
| [0009](0009-agent-interface-acp-mcp.md) | Agent interface: ACP client, Cruncha MCP server, built-in agent from looking_glass | Accepted (adapter agents: see 0039) |
| [0010](0010-doc-table-append-only-log.md) | The `doc` table is an append-only revision log with periodic squash (refines 0003) | Accepted |
| [0011](0011-user-configurable-history-retention.md) | User-configurable history retention: saves, size and activity-relative limits; dormant documents are never pruned | Accepted |
| [0012](0012-ui-framework-svelte.md) | UI framework for the app shell: Svelte 5 with Vite and TypeScript (resolves 0008 item 2) | Accepted |
| [0013](0013-out-of-line-cell-content.md) | Large cell sources are stored out of line in content-addressed blobs (refines 0010, 0011; ground for deletion vectors) | Accepted |
| [0014](0014-calc-templates-and-snippets.md) | Calculation templates and snippets are one system: Markdown files with a manifest, inserted as cells | Accepted |
| [0015](0015-reports-embedded-typst.md) | Reports are typeset by an embedded Typst, from the evaluated document | Accepted (same bytes: for the same Cruncha and preferences, ADR-0032 REP-3) |
| [0016](0016-agent-proposals-table.md) | Agent proposals live in a `proposals/` table, applied by a human's commit (supersedes design 02 D3) | Accepted |
| [0017](0017-interactive-figures.md) | Interactive figures are JSON specs keyed by MIME type, drawn by sandboxed renderers (refines 0005) | Accepted |
| [0018](0018-results-table.md) | Code-cell results are kept in a `results/` table, keyed by what produced them | Accepted (Run always runs, and Python reads: ADR-0032 package 6) |
| [0019](0019-results-from-other-environments.md) | Stored results from another Python environment are found by an environment-free hash (refines 0018) | Accepted |
| [0020](0020-figure-frames-own-scheme.md) | Figure frames are served from their own scheme, with their own CSP; the renderer arrives by `postMessage` (refines 0017) | Accepted |
| [0021](0021-indexed-delta-log-listing.md) | The store lists `_delta_log` from an index it keeps, not from the directory (refines 0010, 0011) | Accepted |
| [0022](0022-fix-hurmet-function-bugs.md) | Fix the built-in function bugs inherited from Hurmet (`median`, `mod`, `rem`, `hypot`, `rms`, inverse trig, statistics, `e`) | Accepted |
| [0023](0023-archive-major-versions.md) | Archive major versions (oldest first) from the History tab: snapshots and a save log kept, intermediate saves removed; agents can read archived snapshots (refines 0011) | Accepted |
| [0024](0024-multiple-documents-and-cell-clipboard.md) | Several open documents in tabs, and cells that survive copy and paste (refines 0008, 0009) | Accepted |
| [0025](0025-calc-engine-gaps-from-templates.md) | Fix the calc engine gaps found while converting templates: `sqrt(0)`, compound `@test`s, one-entry vectors, functions calling functions, √ units, lints (refines 0022) | Accepted |
| [0026](0026-help-engine-and-documentation.md) | One help system: bundled Markdown pages, a help engine, inline help in the app (F1, "Why?" on errors, setting popovers), generated references, and a static site | Superseded by 0033 |
| [0027](0027-table-templates.md) | Table templates: standard size tables (screws, nuts, washers, bolt grades, disc springs, pipe) browsed in the Templates tab, a row inserted as calcs (refines 0014 §6) | Accepted (EN radii of gyration computed, not as printed: ADR-0032 package 13) |
| [0028](0028-page-breaks.md) | Page breaks: a `page_break` prose block (Markdown `\pagebreak`) that starts a new page in reports; inserted from the toolbar or ⌘⇧↵ | Accepted |
| [0029](0029-debug-log-and-viewer.md) | A debug log of interface actions and backend operations (one file, a ring buffer), a session-lock watchdog and a page stall watch, and a Log viewer in the bottom panel | Accepted |
| [0030](0030-windows-port.md) | Windows: interrupts by message, no Python runs until an AppContainer + Job Object sandbox, packaging | Accepted (the sandbox is built; Python runs on Windows) |
| [0031](0031-image-blocks.md) | Image blocks: originals stored once in `assets/` (format 7), edited by attributes (crop, rotation, width, dpi), previewed and printed from cached renditions; crop dialog on Cropper.js; agents view them | Accepted (done 2026-11-28; the fonts SVG text uses: see 0041) |
| [0032](0032-design-review.md) | A design review of Cruncha to date (after Puzzle's ADR-0090): one lead agent and two reviewers, findings with reproductions and tests, fixes as work packages | Accepted (runs after the major design work, before ADR-0033's help) |
| [0033](0033-help-documentation.md) | Full help documentation: one Markdown source, a searchable tagged PDF manual in the Help menu, contextual help from the standard OS keys (F1, ⌃⌘?, Shift+F1) and native right-click menus ending in "Help on …"; one command table (supersedes 0026) | Accepted (after the ADR-0032 review) |
| [0034](0034-number-display.md) | How results show numbers: decimal places (Automatic or a fixed 0–8) and separators (1,234.56, 1.234,56, …), app-wide and per document (the document wins); always typed with a dot | Accepted (§2's `format` sentence: see 0036) |
| [0035](0035-how-numbers-are-read.md) | How a calc is read: no implied multiplication (a product is written `×`; `2h`, `w L`, `3 1/2` are errors that show the calc written out), `-2^2` is −4, two numbers in a row, a power after a quoted unit and a comma between digits are errors; a rewriter and "Make multiplication explicit" keep old values; `atan2` keeps (x, y) | Accepted (function calls: amended by 0042, Proposed) |
| [0036](0036-format-statements.md) | A `format = "…"` calc applies from where it stands to the next one; several are allowed; Python values and unpacked names follow the format in force (supersedes a sentence of 0034 §2) | Accepted |
| [0037](0037-rust-cell-build-confined.md) | A Rust cell's build is confined: one sandboxed `rustc` per cell against a prelude built from Cruncha's own sources; no precompiled code loaded from disk (amends 0006) | Accepted |
| [0038](0038-trust-and-stop.md) | Trust is bound to the code it was given for (per-cell code hashes on this computer); ■ Stop kills a cell that ignores it after 3 s, and Restart, Close and Quit never wait on a running cell | Accepted (▶ Run code: amended by 0042, Proposed) |
| [0039](0039-adapter-agents.md) | What the agents in the panel may do: the built-in agent reaches only Cruncha's tools; adapter agents are programs on this computer, refused file, command and web actions by default, started without other keys (refines 0009, 0024) | Accepted |
| [0040](0040-linux-sandbox.md) | The Linux sandbox: Landlock for files and a seccomp filter for the network, processes and the kernel's riskier calls, applied between fork and exec with everything prepared before; a kernel without them is an error that says how to turn Landlock on, never an unconfined run | Accepted |
| [0041](0041-report-fonts-for-more-scripts.md) | Report fonts for scripts the built-in fonts lack: Noto Sans Thai and Noto Emoji bundled, Noto Sans CJK downloaded on first need (pinned, asked); new fonts only for characters the old ones lack; SVG text with the same fonts; fonts under the SIL OFL 1.1 | Accepted |
| [0042](0042-function-calls-and-run-code.md) | A function call needs parentheses straight after the name (`sin(x)`, never `sin x`; the rewriter and "Make multiplication and function calls explicit" add them); ▶ Run code runs only code this computer has approved and lists new or changed code, unless a setting (off, warned as insecure) says otherwise (amends 0035, 0038) | Accepted |
| [0043](0043-constants-library.md) | A constants library: the CODATA 2022 values (355) in a library file, looked up in a Constants tab and inserted as calcs with their source and uncertainty; no new built-in names | Accepted |
| [0044](0044-formatting-toolbar.md) | A fuller formatting toolbar: formats added in tiers, each end to end (underline, strikethrough, highlight; check-box lists; prose tables), no per-run fonts or colours, and the bar drawn from ADR-0033's command table (the simple Format row is built) | Proposed |
| [0045](0045-find-replace-and-rename.md) | Find, replace and rename: find looks at everything in the document; replace changes prose, descriptions and captions, or only the code cell the cursor is in; a variable is renamed in the variable browser, with the insert's checks, across calcs, Python and Rust | Accepted |
| [0046](0046-calculus-and-symbolic-math.md) | Calculus and symbolic math in calcs: numeric `integral` and `derivative` in the engine (bound variable, units, error estimates); symbolic results (`= ?sym`) from SymPy through an allowlisted bridge, returned as calc expressions, stored in `results/` and checked numerically | Accepted (§2's forms: amended by 0047) |
| [0047](0047-symbolic-wrapper-one-line-functions-sums.md) | Symbolic results are asked for with `symbolic(…)` (not `= ?sym`, which is a unit); one-line function definitions (`f(x) = 3 × x^2`); a sum's index is its own, not a dependency (amends 0046 §2) | Accepted |
| [0048](0048-differential-equations.md) | Differential equations: ODEs, then the engineering PDEs (1-D heat and wave, 2-D Laplace and Poisson), solved by the calc engine with units and an accuracy estimate; a solution is a sampled function | Proposed |
| [0049](0049-template-figures.md) | Template figures: a labelled sketch per template and table, written as a short spec in the template (Lacewing's shapes), drawn by Cruncha, labels checked against the variables, highlighted on hover before insert, inserted as an image | Accepted (done 2026-12-05) |
| [0050](0050-charts-from-calcs.md) | Charts from calcs: `plot(…)` is a calc whose value is a chart, sampled by the engine with its jumps kept, drawn by Cruncha (Rust SVG for reports, a live chart in the editor), probed by evaluating its series, slope and secant tools, ranges exported as `samples(…)` calcs | Accepted |
| [0051](0051-materials-library.md) | Materials library: a searchable library whose properties and curves insert as calcs (curves as `lerp` functions with charts, the whole record for an appendix); licensed data built into a local library on this computer, never committed | Accepted |
| [0052](0052-symbol-input.md) | Typing symbols: `\alpha` then Tab (Julia and Jupyter), ASCII unit names (`degC`, `um`, `kohm`) shown as their symbols, and a Symbols palette | Accepted |
| [0053](0053-material-stress-strain-models.md) | Material stress–strain models: an ASME VIII-2 Annex 3-D template (live calcs, validity checked), Ramberg–Osgood fitted beside it; materials carry their model (completes 0051 §4) | Accepted (done 2026-12-05) |

**Status values:** Proposed → Accepted | Rejected; Accepted → Deprecated | Superseded by NNNN.

Background reading: [landscape survey](../research/01-landscape-survey.md), [design 02: document, execution and storage model](../design/02-document-model.md).

## Template

```markdown
# ADR-NNNN: Title

**Status:** Proposed
**Date:** YYYY-MM-DD
**Deciders:** …

## Context
## Decision
## Options Considered
### Option A: …
| Dimension | Assessment |
| --- | --- |
| Complexity | |
| Cost | |
| Scalability | |
| Team familiarity | |

**Pros:** … **Cons:** …
## Trade-off Analysis
## Consequences
## Action Items
```
