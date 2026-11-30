# Cruncha

An AI-forward engineering calculation and report tool. It combines Mathcad-style live, unit-aware, reviewable math with Jupyter-style Python (NumPy, SciPy, Polars) and Rust code blocks in one reactive document. Licensed GPL-3.0-or-later.

Status: early, not released. Built: the document container (`cruncha-store`: Delta tables, retention, archive, out-of-line sources, images); the calc language (Hurmet's lexer, parser, units and evaluator ported, with deliberate differences: no implied multiplication, units kept by built-ins); the dependency graph; the Tauri app (a ProseMirror editor that commits as you work, tabs, history, snapshots, settings, the debug log); Python cells (a sandboxed worker) and Rust cells (a confined build, run in wasmtime), with stored results; interactive figures; images; PDF reports (embedded Typst); templates and table templates; agents (an MCP server, the in-app agent panel, proposals). Linux has no code-cell sandbox yet (ADR-0040, ADR-0032 package 17, in progress): there the Python worker runs unconfined and Rust cells don't build. Everything else (data cells, solvers, the CLI, the help system, packaging) is design. `docs/CHANGES.md` says what changed for users.

## Read first

- `docs/adr/`: accepted and proposed decisions. **Check these before proposing an architectural change.** The index (`docs/adr/README.md`) notes where a later ADR changed an earlier one.
- `docs/design/02-document-model.md`: the document, execution and storage model; "As built" notes say where the code differs. Planned crates are in §7, spikes in §8.
- `docs/design/03-hurmet-differences.md`: every place the calc language deliberately differs from Hurmet.
- `docs/adr/0032-design-review.md`: the design review (93 findings) and its fix packages; `docs/TODO.md`: every open ADR item.
- `docs/research/01-landscape-survey.md`: why we use which open-source pieces.

## Layout

```text
Cargo.toml                 workspace (edition 2024, resolver 3); deny.toml (licences, cargo-deny in CI)
crates/cruncha-store/      Delta Lake document container (ADR-0003); container format 7
  src/cell.rs              Cell, CellKind, Change, Provenance, CellDiff
  src/schema.rs            Arrow schemas + row <-> struct conversion (doc log, refs, pins)
  src/store.rs             Store: create/open/lock, commit (append + squash), time travel, history, diff, tag, restore (to a version or a snapshot), compact, prune, archive_before
  src/retention.rs         retention policy, `_delta_log` commit reader, cutoff computation (ADR-0011)
  src/logindex.rs          LogIndexStore (ADR-0021): every table's _delta_log listed from an index kept by this (single) writer; call forget() after any write that bypasses it
  src/durable.rs           flushed writes (temp file, flush, rename, flush the directory; a barrier flush on macOS): every write of a commit
  src/blobs.rs             content-addressed, zstd-compressed `blobs/` for large cell sources (ADR-0013)
  src/assets.rs            binary assets (ADR-0031): `assets/ab/cdef…`, raw bytes named by SHA-256 (images, stored once)
  src/proposals.rs         agents' proposals (ADR-0016): `proposals/` schema, ProposedChange, Proposal folding
  src/archive.rs           the save log (ADR-0023): `archive/` schema, ArchivedSave (one row per save a prune or archive removed)
  src/results.rs           stored code-cell runs (ADR-0018): `results/` schema, RunRecord, long strings ↔ blob references (`$blob`/`$json`)
  examples/                store_bench (S3), store_variants (S3b), history_scale and history_variants (S3c)
  tests/                   integration tests (tempdir containers): store, retention, blobs, assets, proposals, results, archive, lock, crash,
                           review_a_cases and review_a_model (the design review's store cases and a random-operation model, ADR-0032 package 11)
crates/cruncha-lang/       Hurmet lexer + parser port (spike S1; MIT notice in LICENSE-HURMET): parse_tex, parse_calc; no implied multiplication (ADR-0035, ADR-0042)
  tests/golden.rs          Hurmet's golden TeX/RPN tests (tests/fixtures/*.json), run in Hurmet's reading (`hurmet::with_implied`)
  src/lib.rs `hurmet`      helpers shared with cruncha-eval (doc-hidden, not a stable API)
crates/cruncha-prose/      prose cells: the stored ProseMirror JSON (one block) as a tree, written back exactly as the editor writes it
                           (tests/fixtures/canonical.json, also checked by app's markdown.test.ts), Markdown in (pulldown-cmark; fenced calc/python/rust/tex become cells) and out
crates/cruncha-templates/  templates and snippets (ADR-0014): the `<id>.cruncha.md` format (TOML front matter + Markdown cells; images as `[[asset]]` tables, ADR-0031), validate,
                           library_problems (an independent worked example or `no_independent_case`, every output expected), run_tests / run_tests_with (code cells through a CodeRunner),
                           write, load_dir; src/table.rs table templates (ADR-0027); examples/check.rs (one template), examples/explicit.rs (ADR-0035's rewriter over Markdown files;
                           `--spans` for inline calcs); tests/library.rs (every built-in template), table.rs, format.rs, skill_example.rs (the cruncha-templates skill's example)
templates/                 the built-in library: templates/<section>/…/<id>.cruncha.md (bundled with the app); `from = "lacewing:<id>"` names a calculator in research 02
crates/cruncha-graph/      reactive dependency graph (design 02 §3.1): evaluation order, duplicate names, cycles, use-above-definition lint, affected cells
crates/cruncha-units/      units and numbers (spike S2b; MIT notice in LICENSE-HURMET)
  src/units.rs             unit_from_name (`kip·ft`, `in²`, prefixes, plurals, gauges, currencies), Dims
  src/table.rs             Hurmet's unit table, generated by tools/gen_table.py (do not edit by hand; corrections in its CORRECTIONS, with sources)
  src/catalog.rs           the Units palette's catalog; tests/catalog.rs reads every name
  src/rational.rs          Rational: Hurmet's Rnl (big-integer fractions, deliberately not auto-reduced)
  src/jsnum.rs  jsmath.rs  JavaScript number formatting and Math functions bit for bit (fdlibm)
  tests/                   v8_math.rs (12,880 vectors printed by Node.js), conversions.rs (factors against published values), catalog.rs
crates/cruncha-eval/       Hurmet's evaluator over cruncha-lang's RPN (spike S2b; MIT notice in LICENSE-HURMET)
  src/lib.rs               API: prepare, evaluate, calculate, Statement, Display, Vars, Value, Outcome, Options, UnitAware
  src/explicit.rs          explicit_products: the rewriter that writes × and call parentheses, keeping each calc's value (ADR-0035 §8, ADR-0042)
  src/compile.rs           statement preparation (Hurmet compile.js); eval.rs evalRpn + user functions
  src/operations.rs        operator tables by shape; functions.rs built-ins; result.rs unit checks + display
  src/value.rs             operand model (Hurmet's dtype flags), `Stated` (the unit a quantity was stated in), public Value/Kind
  src/exchange.rs          Value <-> Plain (serde) for code cells: exact numbers, UnitView, arrays, frames, SI fallback
  src/dataframe.rs  matrix.rs  complex.rs  format.rs  literal.rs  module.rs  echo.rs  error.rs  attrs.rs
  reference/functions.json the function reference the app shows: every built-in, operator and constant with an example
  tests/                   golden.rs (Hurmet's evaluator goldens through the rewriter), numbers.rs (ADR-0035/0042 reading), functions.rs (ADR-0022), adr0025.rs,
                           units_of_builtins.rs (a hand-worked row per built-in), reference.rs (each example's whole result), skills.rs (the skills' calc examples),
                           robustness.rs, api.rs, exchange.rs
  examples/                eval_bench (S2b), eval_demo
crates/cruncha-kernel-py/  the Python worker from Rust (ADR-0005): Kernel (start, scan, run with timeout, interrupt/kill; InterruptMode: SIGINT or a message, ADR-0030), protocol.rs framing,
                           limits.rs (memory, scratch and idle-CPU watchdog; per-kind answer caps; FIGURE_MIMES; ADR-0032 package 10),
                           sandbox.rs (macOS profile; `Rules`, also used for Rust builds; sandbox/windows.rs: AppContainer + Job Object launcher, ACL grants; src/bin/cruncha-sandbox.rs),
                           env.rs (uv + python-build-standalone environment per lockfile; app_data_dir/default_base per platform, no_window); examples setup_env, py_bench (S4);
                           tests/kernel.rs, escape.rs (the sandbox probes), limits.rs
python/                    the worker (stdlib-only protocol; numeric packages only when cells import them)
  cruncha_worker/          main.py loop (fresh namespace per cell; STORE of Python values keyed by input hash, a private copy per reader), scan.py (ast/symtable), rename.py (tokenize),
                           values.py (Plain <-> pint/NumPy/Polars), outputs.py (PNG figures, tables, text; never HTML), figures.py (ADR-0017: Plotly adapter, allowlisted specs), protocol.py, bench.py
  cruncha/                 what cells import: `ureg`, `Q_` (the shared pint registry), `show` (figures)
  requirements.in/.lock    the packages Python cells get (lock compiled by uv with hashes; a new lock means a new environment)
  tests/test_worker.py     unittest; tools/scan_check.py (S4), tools/check_licenses.py (CI)
crates/cruncha-kernel-rs/  Rust cells (ADR-0006, ADR-0037): scan.rs (syn: top-level lets define, free names read; `refused`: the lexical check), rename.rs (proc_macro2),
                           build.rs (stage 1: the prelude by cargo; stage 2: one sandboxed rustc per cell), cells.rs (generated crate per source, `cell.wasm` cache, env_label, cell-line errors),
                           env.rs (setup: rustup-init, checksum, warm build), wit/cell.wit, guest/cruncha-prelude (Quantity on cruncha-units, Plain in/out; wasm32-wasip2 only; not a workspace
                           member; embedded in the binary and written to `<work>/guest-<hash>/`), src/lib.rs (Toolchain; Runtime/Cell: wasmtime, empty WASI context, epoch deadlines,
                           a monotonic clock Stop can end), src/bin/cruncha-build-sandbox.rs; examples rs_bench (S5), setup_rust; tests/cell.rs, build_sandbox.rs, stop.rs, rust_cells.rs
crates/cruncha-report/     reports (spike S6, ADR-0015): model.rs (Report, blocks, statuses), world.rs (in-memory Typst World: no files, network or packages; bundled fonts only, plus the house
                           style's families), tex.rs (the engine's TeX -> Typst math), lib.rs (render, text_layer), templates/calc-package.typ, fonts/ (Inter, Noto Sans Thai, Noto Emoji; pinned
                           in SHA256SUMS with their OFL licences, ADR-0041); tests/tex_corpus.rs, figures.rs, fonts.rs, contents.rs, prose.rs; examples/report_demo.rs
crates/cruncha-mcp/        the MCP server agents use (ADR-0009): lib.rs (Backend trait + view types; no cruncha-store dependency), mirror.rs (text mirror, image lines),
                           tools.rs (read_doc, view_image, run, explain, check, history, propose_edit, proposals, withdraw, documents, propose_copy, templates, propose_template; rmcp),
                           http.rs (Streamable HTTP on 127.0.0.1, bearer token, Host/Origin checks); tests/http.rs
crates/cruncha-agent/      the built-in agent, ported from looking_glass's lg-agent (MIT notice in LICENSE-LOOKING-GLASS): providers (anthropic.rs, llm.rs), mcp.rs (Streamable-HTTP MCP client),
                           skills.rs (system prompt, AGENTS.md, skills index, load_skill), demo.rs; the app runs it as `cruncha-app --acp-agent`; tests/ drive it through cruncha-acp against a real cruncha-mcp
crates/cruncha-acp/        ACP client for the agent panel, ported from looking_glass's lg-acp (MIT notice): refuses fs/* and terminal/*, an outside-action policy (ADR-0039), sessions get MCP servers;
                           src/bin/cruncha-acp-fake-agent.rs; tests/refusals.rs, demo_agent.rs (looking_glass's lg-agent demo when built: CRUNCHA_TEST_ACP_AGENT)
app/                       desktop app (ADR-0008, ADR-0012): Svelte 5 + Vite + TypeScript web UI
  src/App.svelte           shell: toolbar, tabs, panels, dialogs, banners; leaveEditor/leaveApp (every way out saves first)
  src/App.*.test.ts        the real App over src/test/appHarness.ts (a fake backend with two documents): saving, leaving, editing, trust
  src/test/                appHarness.ts; views.ts (`editorView()`: editor views destroyed after each test)
  src/lib/api.ts           typed wrappers for the backend's Tauri commands (keep in sync with lib.rs)
  src/lib/Editor.svelte    the document editor; src/lib/editor/: schema (one top-level block per cell), cells <-> blocks, sync.ts (DocSync: commit on submit/idle, bound to its
                           document and version), plugins.ts (Markdown input rules, list keys), paste.ts, clipboard.ts (ADR-0024), ids.ts (ULIDs, fractional keys, re-keying), calcView.ts
                           (Temml), codeView.ts, results.ts, figures.ts (ADR-0017/0020: sanitizer, sandboxed FigureFrame), images: imageView.ts, imageEdit.ts, cropper.ts (Cropper.js 2),
                           imageRow.ts, overlay.ts (annotations); outline.ts, variables.ts (sidebar models)
  src/lib/*.svelte         Sidebar (Outline, History), HistoryPanel (history.ts), SnapshotDialog, ArchiveDialog, PruneConfirm, BottomPanel (⌘J: Variables, Proposals, Log (ADR-0029:
                           LogViewer, log.ts, logView.ts, logFeed.svelte.ts)), ProposalsPanel (diff.ts: line and word diffs), AgentPanel (panelPatch.ts), ExternalAgents, FunctionReference
                           (⌘⇧F; Units ⌘⇧U, Templates ⌘⇧T, Tables ⌘⇧L tabs), CropDialog, ReduceDialog, AdjustDialog, AnnotateDialog, PasteClashDialog, SnippetDialog, LibraryDialog,
                           TablePicker, RetentionControl, SettingsPage (⌘,), DocumentSettings; keys.ts (shortcut labels per platform), numbers.ts, format.ts
  src-tauri/               Rust backend (crate `cruncha-app`); src/main.rs also runs `--acp-agent`, `--mcp-stdio`, `--py-sandbox`, `--build-sandbox`
    src/lib.rs             Tauri commands, the menu, mac_quit (applicationShouldTerminate:)
    src/session.rs         Session (one OpenDoc per tab), commits (commit_seen), proposals, reports, trust; most backend tests
    src/engine.rs          evaluation (graph order, memoized, unit-aware; code cells as jobs; formats_in_force; py_input_hash, py_base_hash, RESULT_FORMAT)
    src/python.rs          the document's workers and the background run loop (`results` events), Stop and kill
    src/stored.rs  ran_here.rs   stored results (ADR-0018): look up, flush, retain_after_prune; digests of runs this installation stored (`results-here.txt`)
    src/trusted_code.rs    approved code hashes per document (`trusted-code.json`, ADR-0038)
    src/scratch.rs  quit.rs   per-document worker scratch folders; the quit acknowledgement and Windows WM_QUERYENDSESSION
    src/report.rs  report_fonts.rs   a version as a Report; the pinned CJK font download (ADR-0041) and SVG font database
    src/images.rs  image_sources.rs  overlay.rs  figures.rs   images (ADR-0031), where imported images came from, annotations as SVG, figures' SVG cache and the `cruncha-figure` scheme
    src/library.rs  rename.rs  proposals.rs   template libraries; renames in pasted cells; agents' edits → proposals
    src/agents.rs  agent_panel.rs  connection.rs  secrets.rs  login_path.rs   the session as cruncha-mcp's Backend (grants); the in-app agent; the external server's file; API keys
                           in the Keychain; the login shell's PATH
    src/applog.rs          the debug log (ADR-0029); src/bench.rs ADR-0031's ignored benchmarks
    src/*_tests.rs         code_cell_tests (real worker and toolchain), trust_tests, stop_tests, limits_tests, agent_tests, report_tests
docs/spikes/               spike write-ups with measured numbers (s7/, s8/: WKWebView harnesses)
docs/adr/  docs/design/  docs/research/  docs/TODO.md  docs/CHANGES.md
skills/                    Agent Skills (SKILL.md) for AI agents working inside Cruncha documents; the agent-facing spec
scripts/run-app.sh         launch the app for review (deps check, npm ci if needed, tauri dev)
scripts/lacewing-status.py the Lacewing Lab conversion table in docs/research/02 §5 (--check fails if stale)
scripts/gen-table-templates.py  the table templates (ADR-0027) from a JSON dump of Lacewing's tables (scripts/lacewing-tables/dump.dart; see its docstring)
scripts/check-npm-licenses.mjs  the npm licence check (CI)
```

## Commands

**Use Homebrew's Rust** (`/usr/local/bin/cargo`, 1.99, built against by this tree's `target/`). A rustup install in `~/.rustup` (1.98) is first on PATH in shells that source `~/.profile` (`. "$HOME/.cargo/env"`); its `cargo` rebuilds everything from scratch (about 10 minutes). Check `cargo --version` says Homebrew, or call `/usr/local/bin/cargo`. MacPorts' rustc in `/opt/local/bin` is unused. Rust cells use Cruncha's own toolchain instead: a rustup home with `wasm32-wasip2` under `~/Library/Application Support/io.github.acmeanvil.cruncha/rust`. Don't `brew install uv` (no bottle for this macOS: Homebrew rebuilds Rust); the app and `setup_env` install uv into their own venv.

```sh
cargo clippy --all-targets -- -D warnings      # the whole workspace (CI runs the same)
cargo clippy -p cruncha-units -p cruncha-eval -p cruncha-lang --all-targets -- -D warnings   # fast: no DataFusion
cargo test  -p cruncha-store                   # includes the crash test (SIGKILLs a writer mid-commit and mid-prune; CRUNCHA_CRASH_SEED repeats a run) and the model test
cargo test  -p cruncha-lang                    # Hurmet goldens: TeX 65/66 (1 known gap), RPN 217/217
cargo test  -p cruncha-units -p cruncha-eval   # evaluator goldens 238/250 (12 listed differences), V8 Math vectors, conversions, units of every built-in, the skills' examples
cargo test  -p cruncha-graph -p cruncha-prose  # fast
cargo test  -p cruncha-templates               # the format, every built-in template's cases (Python ones need the environment), the skill's example
cargo run   -p cruncha-templates --example check -- templates/…/<id>.cruncha.md   # one template's validation and cases
cargo run   -p cruncha-templates --example explicit -- [--write] [--spans] <files>   # implied products and calls in Markdown (ADR-0035 §8)
cargo test  -p cruncha-report                  # TeX -> Typst corpus (336 strings), fonts (CRUNCHA_REAL_CJK=<dir> also draws with the real CJK font), figures
cargo test  -p cruncha-mcp -p cruncha-acp -p cruncha-agent   # MCP over real HTTP and its guard; ACP refusals; the built-in agent end to end (mock model APIs)
cargo run   -p cruncha-kernel-py --example setup_env   # set up the Python environment where the app looks; prints its python
cargo test  -p cruncha-kernel-py               # the real worker and its sandbox (skips without the environment; CRUNCHA_TEST_PYTHON=<python> points elsewhere)
cargo run   -p cruncha-kernel-rs --example setup_rust -- [<base>]   # Cruncha's Rust toolchain for cells
cargo test  -p cruncha-kernel-rs               # Rust cells, the build sandbox, Stop (skip without the toolchain; CRUNCHA_TEST_RUST_BASE=<base>)
cargo test  -p cruncha-app                     # backend session logic, no window; the code-cell, trust, stop and report tests use the real worker and toolchain
                                               # (CRUNCHA_TEST_NO_PYTHON / CRUNCHA_TEST_NO_RUST: run as without them; CRUNCHA_REPORT_OUT=<dir> keeps the report tests' PDFs)
<env>/bin/python python/tests/test_worker.py   # worker unit tests; <env> = ~/Library/Application Support/io.github.acmeanvil.cruncha/python/env-<first 12 hex digits of the
                                               # lockfile's SHA-256> (setup_env prints it); other env-* folders are older locks
python3 scripts/lacewing-status.py --check     # research 02 §5 is current

# benchmarks and spikes (measurements; their numbers are in docs/spikes/)
cargo run -p cruncha-store --release --example store_bench -- <commits>
cargo run -p cruncha-store --release --example store_variants -- <store|append|bucketed|all> [commits] [cells] [squash_every]
cargo run -p cruncha-store --release --example history_scale -- <dir> 10000
cargo run -p cruncha-lang --release --example parse_bench
cargo run -p cruncha-eval --release --example eval_bench -- 300
cargo run -p cruncha-report --release --example report_demo -- <out dir> 5
cargo run -p cruncha-kernel-py --release --example py_bench -- 1000000
cargo run -p cruncha-kernel-rs --release --example rs_bench -- <work dir>

cd app && npm install                          # once
npm run check                                  # svelte-check (TypeScript)
npm test                                       # vitest (jsdom): editor model, node views, the App harness tests
npm run build                                  # front end to app/dist (the app crate embeds it)
npm run tauri dev                              # run the app (Vite on :5173 + the Rust backend); or scripts/run-app.sh [--check] [--reset-prefs] from the root
```

Other switches: `CRUNCHA_LOG` (log level), `CRUNCHA_SLOW_MS` (slow-command threshold), `CRUNCHA_IDLE_WORKERS_SECS` (idle worker sleep, for review), `CRUNCHA_TEST_BUILD_LAUNCHER` (the Windows build launcher for app tests).

The first build compiles DataFusion and takes about 10 minutes. Dependencies are built at `opt-level = 2`, even in dev builds.

## Conventions

- Every new source file starts with `// SPDX-License-Identifier: GPL-3.0-or-later` (or `#` for Python).
- **Dependency licences must be GPL-3 compatible:** MIT, BSD, Apache-2.0, ISC, MPL-2.0, LGPL, GPL "v2-or-later" or v3, and the SIL OFL 1.1 for fonts (ADR-0041). **Never** GPL-2.0-only, proprietary, or non-commercial/source-available licences (for example, Symbolica). Check before adding a crate or package (`npm view <pkg> license`). CI's `licenses` job checks crates (`deny.toml`), npm packages, the Python lock and the pinned fonts.
- Ported Hurmet code or data (MIT) keeps Hurmet's copyright notice; code ported from looking_glass keeps its MIT notice (ADR-0009).
- **Calc language changes** are checked against the whole template library (`cargo test -p cruncha-templates`) and Hurmet's goldens; a deliberate difference from Hurmet goes in `docs/design/03-hurmet-differences.md` and, for a golden, in the test's known-differences list with the ADR that decided it.
- A quantity carries the unit it was stated in (`cruncha-eval` `value::Stated`); built-ins that depend on the unit (rounding; `abs`, `sign` and sums on an offset scale) use it. Values on an offset scale (°C, °F, psig, barg) can't be added or scaled by a plain number, and a difference of two is shown in Δ°C or K. Every built-in has a hand-worked row in `crates/cruncha-eval/tests/units_of_builtins.rs`; a new built-in without one fails. Unit factors are checked against published values in `crates/cruncha-units/tests/conversions.rs`; corrections to the table go in `gen_table.py`'s CORRECTIONS with their source.
- Transcendental functions in the calc engine go through `cruncha_units::jsmath`, never `f64::sin` and friends: Hurmet's results depend on V8's fdlibm, and the platform libm differs in the last bit. `jsmath` is also deterministic across platforms (`tests/v8_math.rs`).
- `deltalake` is used with `default-features = false, features = ["datafusion", "native-tls"]` (`native-tls` avoids building aws-lc). Use its re-exports (`deltalake::arrow`, `deltalake::datafusion`) instead of separate `arrow` or `datafusion` dependencies.
- Use async APIs on tokio.
- The app process is the single writer of each document it has open: its `Session` holds one `OpenDoc` (with its `Store`) per tab (ADR-0024). Document commands take an optional `doc` and call `Session::select` first (`None`: the active tab); `api.ts` adds the active tab's ID, and the editor's own saves and runs pass theirs. Anything that acts later on a document (background results, an agent) selects its document by ID. Tauri commands are thin wrappers over `Session` methods, so logic is tested without a window (`session.rs` `several_documents_stay_separate`).
- Windows (ADR-0030): paths come from Tauri's `app_data_dir()` (tools and tests: `cruncha_kernel_py::env::default_base`), never `~/Library`; console children start with `no_window`; shortcut labels go through `keys()` (`app/src/lib/keys.ts`; `keyLabels.test.ts` scans for others); `.gitattributes` keeps LF checkouts. CI's `windows` job builds and tests the workspace there.
- The debug log (ADR-0029, `applog.rs`): a new Tauri command takes the session with `s.lock("<command>")`, so its time and the lock watchdog name it; a new operation logs one line (`applog::Op`, or `applog::info/warn/error` with a category), and the page logs user actions with `logAction` (`app/src/lib/log.ts`). Use `applog`, not `eprintln!`. The log never holds document contents (sources, values, prose, error text from a page: a length and fingerprint instead), keys or tokens: names, ids, counts and kinds (`agent_tests.rs` `an_agent_session_leaves_no_document_text_in_the_log` scans every record of a real agent session; `applog.rs` `secrets_are_masked`).

## Invariants

Each names the test that keeps it; "no test" means none does, and is in `docs/TODO.md`.

### Store

- **History is never rewritten.** Rollback is a new commit (`Store::restore`); never Delta `RESTORE`. Only `Store::prune` (ADR-0011) may `VACUUM` or expire logs, with explicit parameters from the document's policy, after pinning refs. A document with no new edits never loses history: `prune` acts only after edit commits since its last marker, and the activity window counts back from the last edit (`cruncha.at`), never from today. Tests: `store.rs` `restore_is_a_new_version_and_can_be_undone`; `retention.rs` `dormant_document_never_prunes`, `prune_waits_for_new_edits`, `activity_window_counts_back_from_the_last_edit`; `review_a_cases.rs` `a_dormant_document_keeps_everything_across_prunes_and_reopens`.
- **Never change Delta's retention table properties**: they act on wall-clock time during unrelated commits. Tables are created with expired-log cleanup disabled (Delta's 30-day default would destroy time travel) and statistics on `id` only (`delta.dataSkippingNumIndexedCols = 1`, spike S3b). Test: `retention.rs` `every_table_keeps_its_retention_properties_through_a_prune`.
- `doc/` is an **append-only revision log** (ADR-0010): a commit appends the changed rows with `rev = version + 1`, and the store fails loudly if the committed version differs. Reads reduce to the highest `rev` per id. Every 50 commits the log is squashed (overwritten with current rows); old files stay, so time travel still works, and a failed squash doesn't fail its commit. Tests: `store.rs` `squash_leaves_every_earlier_version_identical`, `automatic_squash_keeps_live_files_bounded`; `review_a_model.rs`; `review_a_cases.rs` `a_failed_squash_does_not_fail_its_commit`. The version check itself: no test.
- **Formats:** container format 7. A newer format is refused untouched; an older container is upgraded (nullable columns added, no data rewritten) on its first write, never on open (`review_a_cases.rs` `a_future_format_is_refused_untouched`, `opening_an_older_container_leaves_its_format`; `store.rs` `format_1_container_migrates_with_history`). Unknown manifest fields survive a rewrite (`unknown_manifest_fields_survive_a_rewrite`).
- `Store::history` reads `doc/_delta_log/NNN.json` directly, from `manifest.earliest_version` to the latest, and fails loudly on a gap (`review_a_cases.rs` `a_gap_in_the_log_fails_loudly`).
- **Every write is flushed** (`durable.rs`; its unit tests): a killed process loses at most the changes not yet handed to `commit` (`crash.rs` `survives_sigkill_mid_commit`, `survives_sigkill_mid_prune`; these cover proposals, results and deletions too). A power cut may lose the last commits on macOS (a barrier flush), never a commit's files: no test (none cuts the power).
- Sources of at least 1 KiB live out of line (ADR-0013): the row has `source_hash` and a null `source`; the text is in `blobs/ab/cdef….zst`. Blobs are immutable and written **before** the commit that references them; only `Store::prune` deletes blobs, and only those no data file left in `doc/` or `pins/` references. Keep the layout seam (`commit_with` appends, `maintain` squashes) so a deletion-vector layout can replace those two steps. Tests: `blobs.rs` (all).
- Images are assets (ADR-0031): `Store::put_asset` writes the bytes as they are to `assets/ab/cdef…` (SHA-256, immutable) **before** the commit; a cell lists its hashes in `Cell::assets`, and a commit (or a proposal) refuses a hash that isn't stored. The backend recomputes a cell's `assets` from its content on every commit, including accepted proposals; the store never parses content. Edits (crop, rotation, width, dpi, annotations) are block attributes, never new pixels. Only `Store::prune` deletes assets: those no data file left in `doc/` or `pins/` and no open proposal lists, except ones stored since the last commit. New asset bytes count in `cruncha.blobBytes` once. Renditions are caches outside the container. Tests: `assets.rs` (all); `review_a_cases.rs` `an_open_proposals_image_survives_a_prune_after_reopen`, `a_reimported_asset_survives_a_prune_before_its_commit`, `a_proposal_listing_a_missing_asset_is_refused`; `session.rs` `an_image_cell_lists_the_assets_its_content_uses`.
- **Pruning order** (each step crash-safe): pin refs older than the cutoff into `pins/` → append a save-log row to `archive/` for every removed save not logged yet (ADR-0023) → checkpoint at the cutoff → write `earliest_version` to the manifest (point of no return) → VACUUM (Lite, explicit retention, the removes' own deletion times) → `cleanup_expired_logs_for(cutoff, …)` → delete unreferenced blobs, then assets → marker squash carrying `cruncha.prunedBefore`. An interrupted prune is finished by the next call. The saves limit and floor count saves, not maintenance versions. Tests: `crash.rs` `survives_sigkill_mid_prune`; `retention.rs` (all); `review_a_cases.rs` `a_clock_set_back_at_a_squash_loses_no_kept_version`.
- **Archiving** (ADR-0023) is `Store::archive_before(cutoff)`: the same steps with a cutoff that must be a snapshot's version (the oldest groups only, never the newest), no wait for new edits and no floor. The save log in `archive/` is append-only and never pruned. The History tab hides archived groups (`history.ts` `splitArchived`); agents read them with `read_doc(snapshot)` and `history(archived)`. Tests: `archive.rs` (all); `history.test.ts`; `agents.rs` `agents_read_archived_snapshots_and_the_save_log`.
- **A single writer per container**, enforced by the `.lock` file through `File::try_lock`; a `Store` unlocks before closing, so a forked child can't keep the lock. Tables are opened through the `Store`'s `LogIndexStore` (ADR-0021): anything that writes a table through other storage must be followed by `storage.forget()`. Other writers (UI, agents) go through the process that holds the `Store`. Tests: `store.rs` `persists_across_reopen_and_lock_is_exclusive`; `lock.rs`; `logindex.rs` `listings_follow_writes_without_rereading`.
- One `Store::commit` is one atomic Delta version (a squash, when due, adds a maintenance version). Batch changes (on cell submit or idle), never per keystroke (`session.rs` `editor_changes_commit_as_one_version_each`; the editor's batching: `editor.test.ts`).
- Commit metadata keys: `cruncha.actor`, `cruncha.message`, `cruncha.kind`, `cruncha.at` (µs; Cruncha's clock), `cruncha.restoredFrom`, `cruncha.prunedBefore`, `cruncha.proposal` (the accepted proposal's id), `cruncha.blobBytes` (new blob and asset bytes, counted by the size limit) (`store.rs`; `blobs.rs` `blob_bytes_count_toward_history_size`, `assets.rs` `new_asset_bytes_are_counted_once_by_the_commit_that_first_lists_them`).
- "Snapshots" in the UI are store tags (refs): unique names, kept through pruning, restorable from their pin (`Store::restore_ref`; `retention.rs` `named_versions_survive_pruning`, `session.rs` `snapshots_and_restoring_them`).

### Editor, saving and quitting

- **A save is bound to the document and version it was made in** (ADR-0032 package 1): `DocSync.load(cells, {doc, version})`, never the active tab. The `commit` command requires `doc` and `base`, and `Session::commit_seen` refuses a base the document never had or one older than its last change to shown cells (`OpenDoc::content_version`; meta-only commits, snapshots and prunes don't count). `flush()` resolves to whether everything is committed. Every way of leaving the editor (tab, version, close, window, open/new, accept) goes through App's `leaveEditor`: freeze synchronously, flush, and on failure ask (Stay here / lose them). Async editor work checks the editor's load `generation` before inserting. Tests: `App.saving.test.ts`; `session.rs` `a_save_from_another_document_or_an_unseen_version_is_refused`.
- **Quitting never skips the page** (package 2): Quit is Cruncha's own menu item (⌘Q; File → Exit on Windows and Linux). It emits `menu: quit`; the page acknowledges at once (`quit_ack`) and saves as closing the window does (`leaveApp`) before the window is destroyed; with no acknowledgement within 5 s the backend exits after a logged warning. On macOS, `applicationShouldTerminate:` (`lib.rs` `mac_quit`) routes the Dock, logout and Apple-event quits the same way (a logout is cancelled, not deferred); on Windows `quit.rs` handles `WM_QUERYENDSESSION`. Inputs that write only on Enter or blur (an open calc's source and description, an image's caption and alt) are taken in by `Editor.freeze()` and `flush()` (`commitPending`); a new input of that kind gets one. Tests: `App.leaving.test.ts`; `lib.rs` `quit_and_the_tab_items_go_through_the_page`, `every_menu_item_has_an_action_and_quit_is_ours`; `quit.rs` (both). `mac_quit` and the Windows end-session path: no test (they need a session to end; the owner's checks are in ADR-0032's Progress).
- **A prose cell is one top-level block** (paragraph, heading, list, quote, rule, page break (ADR-0028), image (ADR-0031) or image row) stored as ProseMirror JSON. Rust code that writes prose uses `cruncha_prose::to_json`, which writes exactly what the editor writes, so the cell doesn't look edited when it opens. A new prose node or mark goes in the editor's schema, `cruncha-prose` (JSON, Markdown both ways), the report template and the canonical fixture together. Links are http, https or mailto only, never followed by the app's page (⌘-click opens the browser). Tests: `cruncha-prose/tests/prose.rs` and `app/src/lib/editor/markdown.test.ts` against `canonical.json`; `markdown.test.ts` (a `javascript:` link stays text).
- **Nothing is saved that the user didn't change** (ADR-0032 UI-6 to UI-8): a prose cell's `attrs` travel in the block's hidden `cellAttrs`; a prose cell the editor can't show exactly is a read-only `raw` block that keeps its source; `DocSync` takes signatures from the shown block; the identity plugin re-keys only blocks outside the longest increasing run of keys. An `imported` or `ai:accepted` cell whose source the user changes is committed as `human` (`Session::edited_by_hand`). Tests: `editor/roundtrip.test.ts`; `session.rs` `a_template_or_accepted_cell_changed_by_hand_is_the_users`.
- **Nothing of the editor runs after it is destroyed**: `Editor.svelte`'s `onDestroy` clears its timers and calls `DocSync.stop()` (`editor/teardown.test.ts`). Editor tests make views with `editorView()` (`app/src/test/views.ts`), never a bare `new EditorView`.
- A calc's description is `attrs.description` on its cell, not part of its source; the UI shows it beside the result and in the variable browser.

### Calcs and numbers

- A calc cell's `defines` and `reads` are recomputed by the backend (`cruncha_eval::prepare`) on every commit; the editor's values are ignored. A Python cell's come from the worker's scan when Python is set up. Other kinds keep what they were given. Test: `session.rs` `editor_changes_commit_as_one_version_each`.
- **No implied multiplication, and calls need parentheses** (ADR-0035, ADR-0042, Proposed): a product is written with an operator; two factors side by side, `2h`, two numbers in a row, a mixed fraction and `sin x` are errors that show the calc written out; `-2^2` is −4. The rewriter (`explicit_products`) keeps every value, and File → "Make multiplication and function calls explicit" applies it to a document in one commit. Tests: `cruncha-eval/tests/numbers.rs`; `golden.rs`; `session.rs` `make_products_explicit_rewrites_a_document_in_one_commit`; every template (`library.rs`).
- **Numbers** (ADR-0034): the engine reads the evaluated version's meta cell over the app's setting (`engine::NumberFormat::with_document`); separators are display only, sources always use a dot. `format = "…"` calcs (ADR-0036) are positional, not graph names: `Engine::formats_in_force` gives each cell the nearest one above it, else the document's `attrs.numbers.format`, else the app's. Tests: `session.rs` `numbers_show_as_the_document_says_else_as_the_app_says`; `engine.rs` `a_format_statement_applies_from_where_it_stands`, `two_format_statements_do_not_break_the_document`, `format_statements_start_from_the_document_setting`, `names_unpacked_from_one_calc_follow_the_format`, `python_values_follow_the_number_display`.
- A document's own settings (type sizes `attrs.textSizes`, report `attrs.report`, numbers `attrs.numbers`) live in its meta cell and are versioned; app-wide settings live in `preferences.json` (`session.rs` `document_settings_live_in_the_meta_cell`, `prefs_persist_and_apply_as_the_default`).
- The skills' calc examples are evaluated (`cruncha-eval/tests/skills.rs`), and the function reference's examples give their whole results (`reference.rs`).

### Code cells

- **Code runs only where this computer approved it** (ADR-0038): trust is bound to each code cell's code (`trusted_code::code_hash` of kind and source, in `trusted-code.json` beside the preferences, never in a document), not to the document's id. Code not approved for the document (at open, restore, or accepting a proposal) waits for Run and is listed; the user's own edit and Run approve it; an edited cell waits for Run, and after that re-runs when its inputs change. Never run a document's code at open without approval. ▶ Run code and "Run all here" run only approved code unless `Prefs.run_code_runs_new_code` (off by default; never from a document or an agent; ADR-0042, Proposed). An agent's `run` never runs or approves code. A stored result never counts as approval. Tests: `trust_tests.rs` (all); `engine.rs` `a_stored_result_does_not_approve_its_code`, `unvetted_code_says_so_until_approved`; `App.trust.test.ts`.
- **Stop always stops** (ADR-0038): ■ Stop interrupts (SIGINT on Unix, an `interrupt` message on Windows: `InterruptMode`), then kills the worker after 3 s; Restart, Close and Quit kill a busy worker at once and wait at most 2 s; a Rust cell's sleep ends at Stop. Tests: `stop_tests.rs` (all, macOS; on Windows CI they skip: ADR-0038 item 8); `cruncha-kernel-rs/tests/stop.rs`.
- **The Python worker is sandboxed** (ADR-0005, ADR-0030): it reads only its environment, the worker package and system libraries and fonts, writes only its own scratch folder (one per worker start, removed on close, swept at start-up: `scratch.rs`), gets six environment variables, and has no network or subprocesses. macOS: `sandbox-exec`; Windows: an AppContainer with no capabilities inside a Job Object, started through `cruncha-app --py-sandbox`; a Windows sandbox that can't be set up is an error, never an unsandboxed fallback. Keep new worker needs inside the profile rather than widening it. **Linux: no sandbox yet** (ADR-0040, package 17). Still open on macOS (SBX-7): a cell can tell whether a path exists and read the host name. Tests: `cruncha-kernel-py/tests/escape.rs` (macOS and Windows CI); `scratch.rs` (all); Linux: no test.
- **Limits are enforced from outside the worker** (`cruncha_kernel_py::limits`): memory (half the machine's, at least 2 GB), scratch space, idle CPU after a cell; `RLIMIT_FSIZE`; answers read under per-kind caps with a deadline; outputs cut to fixed sizes with a note; stored outputs checked like fresh ones. Tests: `cruncha-kernel-py/tests/limits.rs`; `limits_tests.rs`; `engine.rs` `stored_outputs_are_checked_like_fresh_ones`.
- **Rust cells are built confined** (ADR-0037; `cruncha-kernel-rs/src/build.rs`). Stage 1: cargo builds the embedded prelude (`--locked --offline`, the user's `CARGO*`/`RUSTC*`/`RUSTUP*` variables removed) into `<work>/target`; no document text reaches it (not OS-sandboxed: ADR-0037 item 7). Stage 2: one `rustc` per cell under `cruncha_kernel_py::sandbox::Rules`, with an empty environment; it reads only the toolchain, the prelude's artifacts and the cell's folder, writes only its `out/` and `tmp/`, and has no network (macOS `sandbox-exec`; Windows the `io.github.acmeanvil.cruncha.build` AppContainer through `cruncha-app --build-sandbox`; Linux: an error until ADR-0040). Machine code is never loaded from disk: the cache is `cells/<hash>/cell.wasm`, compiled in memory. `scan::refused` rejects compile-time I/O (`include*!`, `env!`, `option_env!`), escapes from the function body, and macros or attributes outside its allowlists. Tests: `cruncha-kernel-rs/tests/build_sandbox.rs` (macOS and Windows CI; `CRUNCHA_TEST_RUST_BASE`).
- Rust cells are code cells like Python: the same states, trust rule, explicit Run and stored results; they run in wasmtime with an empty WASI context (no files, network or environment; they can read the clock), at most 2 GB, and their values travel as `Plain` (also between Python and Rust). `Cells::env_label` hashes the prelude and the generated code, so a change to either makes stored Rust results stale without a hand bump; bump `cells::CELL_FORMAT` for a change to how values travel. Tests: `code_cell_tests.rs` `run_runs_a_rust_cell_again`, `a_rust_cell_reads_the_python_value_the_document_shows`; `cells.rs` `a_prelude_or_generator_change_shows_in_build_keys_and_labels`.
- **A code cell computes from what the document shows** (package 6): the worker keeps each Python value with the input hash of the run that defined it; a run names each Python input by the key the document shows, and the worker refuses any other. A cell whose Python input the worker doesn't hold makes that cell run first (`Engine::evaluate_refilling`). Run (`Engine::rerun`) always runs. Values are never shared between Python cells: each reader gets its own copy (`main.private_copy`); a value that can't be copied fails its reader. Python and Rust values keep their `Plain` and are rebuilt in the format in force at their cell, never re-formatted from text. Tests: `code_cell_tests.rs` (all); `engine.rs` `run_ignores_a_matching_stored_result_until_the_cell_has_run`, `a_python_input_the_worker_does_not_hold_runs_its_cell_first`; `test_worker.py`.
- **Stored results** (ADR-0018, ADR-0019) live in the append-only `results/` table, never in `doc/`, keyed by `(cell_id, input_hash)`. The hash is `engine::py_input_hash`: SHA-256 over a length-prefixed encoding of `RESULT_FORMAT` (2), kind, source, environment label (`env-<lockfile>+worker-<hash of the worker's sources>`, or the Rust label) and each read's canonical `Plain` JSON (or upstream hash). `engine::py_base_hash` is the same without the environment; a `base_hash` match is shown only while the cell can't run here, labelled "different Python environment". **Changing how values or outputs are encoded, or how inputs are passed, means bumping `RESULT_FORMAT`.** Long strings go to `blobs/` before the row. Storing a run is never a document version and never counts toward history size or retention. Stored results are data: shown without trust and for past versions, never run. A row this installation didn't store (`ran_here.rs`: digests in `results-here.txt` beside the preferences) is labelled "not run on this computer", whatever its `computed_by` says. Calc results are never stored. After a prune, `stored::retain_after_prune` keeps runs that an available version or snapshot looks up. Tests: `results.rs` (all); `engine.rs` `python_input_hash_is_stable_and_order_independent`, `base_hash_ignores_the_environment_and_is_distinct`, `runs_from_another_environment_show_only_where_the_cell_cant_run`, `stored_runs_show_without_trust_and_feed_calcs`; `ran_here.rs`; `code_cell_tests.rs` `a_stored_result_this_installation_did_not_store_is_not_run_here`, `the_environment_label_covers_the_worker_code`. `retain_after_prune` itself: no test.
- Worker output is shown as data (text, PNG, table rows, figure specs), never as HTML (`test_worker.py` `test_html_and_unknown_objects_are_refused`).
- **Interactive figures** (ADR-0017, ADR-0020) are JSON specs of allowlisted MIME types (`FIGURE_MIMES`), at most 8 MB, fresh or stored. They are drawn only inside `<iframe sandbox="allow-scripts">` frames served by the `cruncha-figure` scheme (its own CSP: eval allowed there, no network); never in the app's page, whose CSP stays without `unsafe-eval` and gains only `frame-src` for that scheme. Specs are sanitized until nothing changes (no `config`, links, script URLs or images by URL); the frame and its CSP are the boundary. The page accepts only checked messages from its own frame. Reports place the app's SVG rendering (cached by `figures::static_key`) or print FIGURE NOT RENDERED; bump `figures::PLOTLY_JS` with the npm pin. Tests: `editor/figures.test.ts`; `figures.rs` (all); `test_worker.py` `test_specs_over_8_mb_are_refused`. The app CSP: no test.

### Reports

- **A report never runs code**: calcs of a past version are evaluated, code cells print their stored results. A cell without a usable result prints as NOT CALCULATED with the reason (`CellResult.not_calculated`; never by matching message text); an errored calc prints its formula and the reason; `@test` pass/fail comes from `Outcome::check`, and a test that isn't a comparison is an error. A version edited since its last snapshot prints as revision Draft. Image blocks print their own rendition at the printed width × dpi (never upscaled), a captioned one as a numbered figure; a file that can't be had prints IMAGE MISSING. Output from a stored result this installation didn't store prints its host as the record's claim. Tests: `report_tests.rs` (all; `every_block_kind_and_state_prints_as_it_should` renders latest, a snapshot, a past version and another computer and reads the text layer).
- **Same version, same Cruncha and preferences → byte-identical PDF**, on any computer: a report uses only its bundled fonts plus the families its house style names, and SVG text the same fonts; a character none has is a warning returned with the export. The provenance block prints the number display and whose setting it is; the content hash covers each cell's attributes and parent. Tests: `report_tests.rs` (`every_block_kind…`: same bytes twice; `the_provenance_says_whose_number_display_it_used`, `the_content_hash_covers_descriptions_settings_and_order`, `a_character_the_report_fonts_lack_is_a_warning`); `cruncha-report/tests/fonts.rs`. A real Plotly figure drawn into a report: no test (needs the app's window).
- The report's title block and options are the `meta` cell's `attrs.report`; snapshots are its revisions.

### Agents

- **Agents act on a document only through `cruncha-mcp`'s tools**, served by the app (the single writer). Tools return the engine's results verbatim; edits are proposals, never direct writes; `run` never runs code. The built-in agent has only those tools. Adapter agents (Claude Code, Codex, Gemini CLI, Qwen Code) are programs on this computer (ADR-0039): `cruncha-acp` refuses their `fs/*` and `terminal/*` requests, and by default their edit, delete, move, execute and fetch permission requests (a setting allows them, asked each time, never "always"); they start without other providers' key variables. What such a program does with its own tools outside the panel is not confined (ADR-0039 item 6). A panel conversation acts on another open document only after the user's grant. Tests: `cruncha-acp/tests/refusals.rs`; `agent_panel.rs` `the_catalog_says_what_each_agent_reaches`, `a_refused_action_is_a_notice`; `agent_tests.rs` `another_document_needs_the_users_grant`; `trust_tests.rs` `an_agents_run_never_approves_code`.
- **The external server** is off until the user allows it, binds 127.0.0.1 only, needs a fresh bearer token, requires exactly one `Host` header and refuses browser origins. While it runs, `connection.rs` keeps its URL and token in `<app data>/agents/server.json` (0600; an owner-only ACL on Windows; written atomically, removed on stop or quit if still its own). Clients act as `ai:external:<name>`. Agents without HTTP MCP use the stdio bridge (`cruncha-app --mcp-stdio <url>`, token in `CRUNCHA_MCP_AUTH`, never on the command line). Tests: `cruncha-mcp/tests/http.rs` `the_server_refuses_strangers`, `the_claude_command_reads_the_token_from_the_connection_file`; `connection.rs` (all; the Windows ACL: no test); `agent_tests.rs` `clients_of_the_external_server_are_told_apart`; `cruncha-agent/tests/agent.rs` `the_stdio_bridge_reaches_cruncha_mcp`.
- **Proposals** (ADR-0016) live in the append-only `proposals/` table, never in `doc/`: one row per state change, folded by `proposal_id` and highest `seq`. Accepting is one human commit (`Store::accept`) carrying `cruncha.proposal`, then an `accepted` row; `Store::open` finishes an accept interrupted between the two. Each modify/delete records the cell's `base_rev`; a changed cell makes the proposal stale, accepted only with `force`. "If accepted" results come from `Engine::what_if` on a scratch copy. Prune drops decided proposals older than the cutoff, except those accepted into a pinned version. Agents can change an image's caption, alt, width and crop, never its picture. Tests: `proposals.rs` (store, all); `session.rs` `agent_proposals_preview_accept_reject_and_go_stale`; `agents.rs` `agents_see_images_and_propose_only_their_text_width_and_crop`.
- **API keys live only in the OS credential store** (`secrets.rs`, service "cruncha"): never in `preferences.json`, never sent to the web UI, read only when an agent starts and passed in its environment. No test.
- The agent folder is 0700 and conversations 0600 (`agent_panel.rs` `the_agent_folder_and_conversations_are_private`). The panel sends patches (`panelPatch.test.ts`).

### Other

- The Units palette (`catalog()`) lists every name `unit_from_name` knows, Cruncha's added rows included (`cruncha-units/tests/catalog.rs`).

## Decisions and docs as we go

- Write an ADR (`docs/adr/NNNN-title.md`, from the template in `docs/adr/README.md`) for any significant, hard-to-reverse choice: a new dependency with lock-in, a file-format change, a semantics change, or a licence-affecting change. Add it to the index table. Proposals start as **Proposed**; only the project owner moves an ADR to **Accepted**.
- Accepted ADRs are immutable: supersede or amend them with a new ADR, and note it in the older one's index row. Ticking an action item, with a note on what delivered it, is the one allowed edit.
- `docs/TODO.md` lists every ADR action item not done yet, and every invariant above with "no test". When an item is done, tick it in its ADR and remove it from `docs/TODO.md` in the same change.
- When a spike finishes, record its numbers in the relevant ADR or design doc.
- `skills/` is the agent-facing spec of the calc syntax, the MCP tools and code cells. When an implementation changes syntax, tools or semantics, update the matching skill **in the same change**; `skills.rs` and `skill_example.rs` fail when a skill's example stops evaluating.
- A user-visible change gets a line in `docs/CHANGES.md`, written for the user.
- The agent interface reuses the user's own `~/Developer/looking_glass` (MIT; `lg-acp` and `lg-agent`); its UX (session view, permission prompts, model menus, usage, history) is the spec for the agent panel.
- Keep this file current when layout, commands or invariants change; a new invariant names its test.
