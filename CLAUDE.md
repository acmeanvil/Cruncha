# Cruncha

An AI-forward engineering calculation and report tool. It combines Mathcad-style live, unit-aware, reviewable math with Jupyter-style Python (NumPy, SciPy, Polars) and Rust code blocks in one reactive document. Licensed GPL-3.0-or-later.

Status: early. `crates/cruncha-store` (the container, with retention and out-of-line content), the Tauri app in `app/` (a ProseMirror editor that commits as you work, typeset calcs, history and retention settings), `crates/cruncha-lang` (spike S1: Hurmet's lexer and parser ported, TeX + RPN output), `crates/cruncha-graph` (dependency graph), and `crates/cruncha-units` + `crates/cruncha-eval` (spike S2b: Hurmet's units and evaluator ported; `prepare`/`evaluate` give values, TeX and plain-text results), Python cells (spike S4: `python/` worker, `crates/cruncha-kernel-py`, the app's `python.rs`), PDF reports (spike S6: `crates/cruncha-report`, embedded Typst; the app's `report.rs`; any version or snapshot), agents (ADR-0009: `crates/cruncha-mcp`, `crates/cruncha-acp`, the in-app agent panel) with proposals (ADR-0016), stored code-cell results (ADR-0018, ADR-0019), interactive figures (ADR-0017) and Rust cells (ADR-0006) exist. Everything else is design.

## Read first

- `docs/adr/`: accepted and proposed decisions. **Check these before proposing an architectural change.**
- `docs/design/02-document-model.md`: the document, execution and storage model. Planned crates are listed in §7, spikes in §8.
- `docs/design/03-hurmet-differences.md`: where the calc language deliberately differs from Hurmet.
- `docs/research/01-landscape-survey.md`: why we use which open-source pieces.

## Layout

```
Cargo.toml                 workspace (edition 2024, resolver 3)
crates/cruncha-store/      Delta Lake document container (ADR-0003)
  src/cell.rs              Cell, CellKind, Change, Provenance, CellDiff
  src/schema.rs            Arrow schemas + row <-> struct conversion (doc log, refs, pins)
  src/store.rs             Store: create/open/lock, commit (append + squash), time travel, history, diff, tag, restore (to a version or a snapshot), compact, prune
  src/retention.rs         Retention policy, `_delta_log` commit reader, cutoff computation (ADR-0011)
  src/logindex.rs          LogIndexStore (ADR-0021): every table's _delta_log listed from an index kept by this (single) writer; call forget() after any write that bypasses it
  src/blobs.rs             content-addressed, zstd-compressed `blobs/` for large cell sources (ADR-0013)
  src/assets.rs            binary assets (ADR-0031): `assets/ab/cdef…`, raw bytes named by SHA-256 (images, stored once)
  src/proposals.rs         agents' proposals (ADR-0016): `proposals/` schema, ProposedChange, Proposal folding
  src/archive.rs           the save log (ADR-0023): `archive/` schema, ArchivedSave (one row per save a prune or archive removed)
  src/results.rs           stored code-cell runs (ADR-0018): `results/` schema, RunRecord, long strings ↔ blob references (`$blob`/`$json`)
  examples/store_bench.rs  spike S3 benchmark
  examples/store_variants.rs  spike S3b: merge vs append-only vs bucketed layouts
  tests/                   integration tests (tempdir containers): store, retention, blobs, proposals, results, archive, crash
crates/cruncha-lang/       Hurmet lexer + parser port (spike S1; MIT notice in LICENSE-HURMET): parse_tex, parse_calc
  tests/golden.rs          Hurmet's golden TeX/RPN tests (tests/fixtures/*.json); keep green when adding an AST
  src/lib.rs `hurmet`      helpers shared with cruncha-eval (doc-hidden, not a stable API)
crates/cruncha-prose/      prose cells: the stored ProseMirror JSON (one block: paragraph, heading, list, quote, rule) as a tree, written back exactly as the editor writes it
                           (tests/fixtures/canonical.json, also checked by app's markdown.test.ts), Markdown in (pulldown-cmark; fenced calc/python/rust/tex become cells) and out
crates/cruncha-templates/  templates and snippets (ADR-0014): the `<id>.cruncha.md` format (TOML front matter + Markdown cells via cruncha-prose; images as `[[asset]]` tables in the file, ADR-0031), validate, run_tests
                           (run_tests_with: code cells through a CodeRunner; tests/support/py.rs runs them on the real worker); examples/check.rs checks files while writing them
                           (worked examples evaluated with cruncha-eval, compared in SI); tests/library.rs checks every built-in template under templates/
                           write (a template back to its file) and load_dir (a library folder) for the app's library
                           src/table.rs table templates (ADR-0027): `[table]` (a standard's size table), table_cells (the cells a picked row inserts)
templates/                 the built-in library: templates/<section>/…/<id>.cruncha.md (bundled with the app as a resource); `from = "lacewing:<id>"` names a calculator in research 02
crates/cruncha-graph/      reactive dependency graph (design 02 §3.1): evaluation order, duplicate names, cycles, use-above-definition lint, affected cells
crates/cruncha-kernel-py/  the Python worker from Rust (ADR-0005): Kernel (start, scan, run with timeout, interrupt/kill; InterruptMode: SIGINT or a message, ADR-0030), protocol.rs framing, sandbox.rs (macOS profile; sandbox/windows.rs: AppContainer + Job Object launcher, ACL grants; src/bin/cruncha-sandbox.rs),
                           env.rs (uv + python-build-standalone environment per lockfile; app_data_dir/default_base per platform, no_window); examples/setup_env.rs, examples/py_bench.rs (S4)
python/                    the worker (stdlib-only protocol; numeric packages only when cells import them)
  cruncha_worker/          main.py loop (fresh namespace per cell, STORE of Python values), scan.py (ast/symtable), rename.py (tokenize-based renames), values.py (Plain <-> pint/NumPy/Polars),
                           outputs.py (PNG figures, tables, text; never HTML), figures.py (ADR-0017: Plotly adapter installed on import,
                           `figure` outputs as JSON specs of allowlisted MIME types, units into axis titles, stable uids, summary + ranges), protocol.py, bench.py (S4)
  cruncha/                 what cells import: `ureg`, `Q_` (the shared pint registry), `show` (figures)
  requirements.in/.lock    the packages Python cells get (lock compiled by uv with hashes; a new lock means a new environment)
  tests/test_worker.py     unittest; tools/scan_check.py (scan vs bytecode, S4)
crates/cruncha-kernel-rs/  Rust cells (ADR-0006): scan.rs (syn: top-level lets define, free names read), rename.rs (proc_macro2 token renames), cells.rs (generated crate per source + input types, cached builds, cell-line errors), env.rs (setup: rustup-init, checksum, warm build),
                           wit/cell.wit (the cell world), guest/cruncha-prelude (Quantity on cruncha-units, Plain in/out; built only for wasm32-wasip2; not a workspace member; embedded with cruncha-units' sources and wit/ in the binary (`GUEST`) and written to `<work>/guest-<hash>/` by `prelude_dir`, so an installed app needs no source tree),
                           src/lib.rs (Toolchain: Cruncha's rustup home; build with a shared target dir; Runtime/Cell: wasmtime, empty WASI context, epoch timeouts),
                           examples/rs_bench.rs (S5), tests/cell.rs (sandbox and timeout; skips without the toolchain)
crates/cruncha-report/     reports (spike S6, ADR-0015): model.rs (Report, blocks, statuses), world.rs (in-memory Typst World: no files, network or packages),
                           tex.rs (the engine's TeX -> Typst math; unknown commands are errors), templates/calc-package.typ (cover, summary, calcs, provenance),
                           tests/tex_corpus.rs (every golden TeX string compiles), tests/figures.rs (Plotly SVG, FIGURE NOT RENDERED), examples/report_demo.rs
crates/cruncha-mcp/        the MCP server agents use (ADR-0009): lib.rs (Backend trait + view types; no cruncha-store dependency), mirror.rs (text mirror),
                           tools.rs (read_doc, view_image, run, explain, check, history, propose_edit (op image: an image's caption, alt, width, crop), proposals, withdraw, documents, propose_copy, templates, propose_template; rmcp); mirror.rs image_line, http.rs (Streamable HTTP on 127.0.0.1, bearer token, Host/Origin checks)
crates/cruncha-agent/      the built-in agent, ported from looking_glass's lg-agent (MIT notice in LICENSE-LOOKING-GLASS): providers (anthropic.rs, llm.rs; images from view_image go to Claude in the tool result, to OpenAI-style providers flagged `images` as a user message, else a note), mcp.rs (Streamable-HTTP MCP
                           client: its tools are the session's MCP servers'), skills.rs (system prompt, AGENTS.md, skills index, load_skill), demo.rs; the app runs it as
                           `cruncha-app --acp-agent`; tests/ drive it through cruncha-acp against a real cruncha-mcp
crates/cruncha-acp/        ACP client for the agent panel, ported from looking_glass's lg-acp (MIT notice in LICENSE-LOOKING-GLASS): no fs/terminal, sessions get MCP servers;
                           tests/demo_agent.rs runs looking_glass's lg-agent demo when it is built (CRUNCHA_TEST_ACP_AGENT)
crates/cruncha-units/      units and numbers (spike S2b; MIT notice in LICENSE-HURMET)
  src/units.rs             unit_from_name (`kip·ft`, `in²`, prefixes, plurals, gauges, currencies), Dims
  src/table.rs             Hurmet's unit table, generated by tools/gen_table.py from Hurmet's src/units.js at 87f30ed0 (do not edit by hand; corrections in its CORRECTIONS)
  src/catalog.rs           the Units palette's catalog: units by quantity, aliases folded, size in SI, prefixes; tests/catalog.rs reads every name
  src/rational.rs          Rational: Hurmet's Rnl (big-integer fractions, deliberately not auto-reduced)
  src/jsnum.rs             JavaScript number formatting/parsing (toPrecision, String(x), Number(bigint))
  src/jsmath.rs            JavaScript's Math functions bit for bit (fdlibm sin/cos/log/log10, libm rest)
  tests/v8_math.rs         jsmath vs 12,880 vectors printed by Node.js (tests/fixtures/v8_math.json)
crates/cruncha-eval/       Hurmet's evaluator over cruncha-lang's RPN (spike S2b; MIT notice in LICENSE-HURMET)
  src/lib.rs               API: prepare, evaluate, calculate, Statement, Display, Vars, Value, Outcome, Options, UnitAware
  src/compile.rs           statement preparation (Hurmet compile.js); eval.rs evalRpn + user functions
  src/operations.rs        operator tables by shape; functions.rs built-ins; result.rs unit checks + display
  src/value.rs             operand model (Hurmet's dtype flags and JS-shaped values), public Value/Kind
  src/dataframe.rs  matrix.rs  complex.rs  format.rs  literal.rs  module.rs  echo.rs  error.rs
  src/exchange.rs          Value <-> Plain (serde) for the Python worker: exact numbers, UnitView, arrays, frames, SI fallback
  tests/golden.rs          Hurmet's assignment + calc golden tests (249/250; `|matrix|` is a deliberate correction, ADR-0022, in KNOWN_GAPS); tests/robustness.rs, tests/api.rs, tests/exchange.rs,
                           tests/functions.rs (ADR-0022: where built-ins differ from Hurmet, docs/design/03-hurmet-differences.md)
  reference/functions.json the function reference the app shows (`REFERENCE`): every built-in, operator and constant with an example;
                           tests/reference.rs evaluates each example and checks every built-in the parser knows is listed
  examples/eval_bench.rs   spike S2b throughput; examples/eval_demo.rs prints TeX/results in both modes
app/                       desktop app (ADR-0008, ADR-0012): Svelte 5 + Vite + TypeScript web UI
  src/App.svelte           shell: toolbar, history panel, cell view, dialogs
  src/lib/api.ts           typed wrappers for the backend's Tauri commands (keep in sync with lib.rs)
  src/lib/Editor.svelte    the document editor; src/lib/editor/: schema (one top-level block per cell), cells <-> blocks,
                           Markdown input rules and list keys (plugins.ts), Markdown paste via the backend (paste.ts), copy and paste of cells (clipboard.ts, ADR-0024: `data-cruncha-*` HTML, new IDs, Imported provenance, partial blocks), cell identity plugin (ULIDs, fractional order keys), calc node view (Temml), image node view (imageView.ts: renditions sized to the frame, toolbar, resize handle, caption; imageEdit.ts: turns, mirror and crop as attribute changes, the crop dialog's selection ↔ pixels, Reset, after a reduce; cropper.ts: Cropper.js 2's elements, pinned), CropDialog.svelte and ReduceDialog.svelte (Reduce stored size…: `reduce_image`), imageRow.ts (image rows: Side by side, Out of row), AdjustDialog.svelte (brightness and contrast; Straighten is in CropDialog), AnnotateDialog.svelte and overlay.ts (annotations: shapes, their SVG, `withOverlay` keeps them on the picture through turns and crops), DocSync (commit on submit/idle),
                           outline.ts and variables.ts (sidebar models), figures.ts (ADR-0017/0020: sanitizer, sandboxed FigureFrame, report drawing)
  src/lib/*.svelte         Sidebar (Outline, History tabs), HistoryPanel (versions grouped by snapshot, "Rev A · 3": history.ts), SnapshotDialog,
                           BottomPanel (full width, ⌘J: Variables = VariableTable + VariableInspector (head/tail of frames from the engine's `Preview`), Proposals = ProposalsPanel, Log = LogViewer (ADR-0029, ⌘⌥L; log.ts, logView.ts, logFeed.svelte.ts)),
                           FunctionReference (⌘⇧F; functionRef.ts; inserts into the calc being edited) with a Units tab (⌘⇧U; UnitReference, unitRef.ts)
                           and a Templates tab (⌘⇧T; TemplateLibrary, templateRef.ts, SnippetDialog, LibraryDialog: ADR-0014 insert, snippets, trash; TablePicker: a table template's rows, ADR-0027) and a Tables tab (⌘⇧L; table templates only),
                           RetentionControl, SettingsPage (this computer: agents, connections, agents outside Cruncha, defaults, report style,
                           Python, trusted documents; ⌘,), DocumentSettings (tabs: Document, Report, History; kept in the document), …
  src-tauri/               Rust backend (crate `cruncha-app`): src/lib.rs commands, src/session.rs state, src/engine.rs evaluation (graph order, memoized, always unit-aware; Python cells as jobs),
                           src/python.rs the document's two workers (runner, scanner) and the background run loop (`results` events),
                           src/library.rs the template libraries (ADR-0014: built-in read-only, the user's folder; save, update, duplicate, trash, import, export),
                           src/applog.rs the debug log (ADR-0029: file in ~/Library/Logs, ring buffer, panic hook, `SessionLock` with command timing and a lock watchdog),
                           src/rename.rs renames in pasted or copied cells (ADR-0024: calcs lexically, Python by the worker's tokenizer, Rust by proc_macro2; every rename re-scanned and checked),
                           src/proposals.rs agents' edits → proposals, apply/what-if, staleness, key_between (the editor's keyBetween), cards,
                           src/stored.rs stored results (ADR-0018): look up before running, flush finished runs, trim after a prune,
                           src/bench.rs ADR-0031 item 9's benchmarks (ignored tests: images_at_scale, serve_renditions; see docs/spikes/S8-images.md),
                           src/report.rs a version (latest, past or snapshot) as a Report (title block from the meta cell, snapshots as revisions, house style from Prefs),
                           src/overlay.rs image annotations (ADR-0031 §11: the overlay as SVG, the same as editor/overlay.ts by the shared fixture; drawn onto pixels with resvg for view_image and Copy image),
                           src/images.rs images (ADR-0031): import checks (limits; SVG kept as it is and only rasterized by resvg, no external loads; EXIF orientation: a kept file's tag, applied to the pixels of anything re-encoded; BMP/TIFF/GIF → PNG, reduction under Settings → Images), Reduce stored size… (`reduce`), renditions (oriented, freely rotated, cropped, scaled, adjusted; disk cache in the app cache dir, LRU) served by the `cruncha-image` scheme without the session lock,
                           src/image_sources.rs where imported images came from (ADR-0031 §8: full path + file hash by asset, `image-sources.json` beside preferences.json, never in a document; Reload from file),
                           src/figures.rs figures' static SVG cache for reports (keyed by spec, renderer, fonts) and the `cruncha-figure` scheme (frame page in figure/, its own CSP),
                           src/agents.rs the session as cruncha-mcp's Backend; the external server starts only from Settings → Agents outside Cruncha (src/connection.rs: its connection file),
                           src/agent_panel.rs the in-app agent (catalog, transcript, permissions, saved conversations; its own MCP server per agent;
                           AgentSettings and launch_def: default agent, per-agent model and connection, provider accounts),
                           src/secrets.rs API keys in the Keychain (`keyring`, service "cruncha"; ported from looking_glass),
                           src/login_path.rs the login shell's PATH when opened from Finder (ported from looking_glass); src/main.rs also runs `--acp-agent` and `--mcp-stdio`
docs/spikes/               spike write-ups with measured numbers (s7/: the WKWebView figure harness; s8/: the image-scroll harness, the app's editor in WKWebView)
docs/adr/  docs/design/  docs/research/
skills/                    Agent Skills (SKILL.md) for AI agents working inside Cruncha documents
scripts/run-app.sh         launch the app for review (deps check, npm ci if needed, tauri dev)
scripts/lacewing-status.py the Lacewing Lab conversion table in docs/research/02 §5 (from each template's `from`; --check fails if stale)
scripts/gen-table-templates.py  the table templates (ADR-0027) under templates/mechanical/tables/, templates/structural/shapes/ and templates/structural/tables/asce7/, from a JSON dump of Lacewing's size tables and shape databases
                           (scripts/lacewing-tables/dump.dart, run with Lacewing's package config; see the script's docstring)
```

## Commands

```sh
cargo build -p cruncha-store
cargo test  -p cruncha-store
cargo run   -p cruncha-store --release --example store_bench -- <commits>
cargo run   -p cruncha-store --release --example store_variants -- <store|append|bucketed|all> [commits] [cells] [squash_every]
cargo test  -p cruncha-store --test crash      # SIGKILLs a writer 8 times mid-commit and 8 times mid-prune (~40 s)
cargo run   -p cruncha-store --release --example history_scale -- <dir> 10000   # S3c: latency vs versions; history_variants compares remedies
cargo clippy --all-targets -- -D warnings
cargo test  -p cruncha-app                     # backend session logic, no window needed
cargo test  -p cruncha-lang                    # Hurmet golden tests (65/66 TeX + 217/217 RPN; 1 known gap)
cargo run   -p cruncha-lang --release --example parse_bench
cargo test  -p cruncha-units -p cruncha-eval   # Hurmet evaluator goldens (249/250 + 1 deliberate correction), V8 Math vectors, fragment robustness
cargo run   -p cruncha-eval --release --example eval_bench -- 300
cargo test  -p cruncha-graph                   # graph rules; fast
cargo test  -p cruncha-prose                   # prose JSON <-> tree <-> Markdown; fast
cargo test  -p cruncha-templates               # the format, and every built-in template's worked examples (Python ones need the environment)
cargo run   -p cruncha-templates --example check -- templates/…/<id>.cruncha.md   # one template's validation and worked examples
cargo test  -p cruncha-report                  # TeX -> Typst corpus (371 strings) and converter tests
cargo test  -p cruncha-mcp                     # MCP tools over real HTTP with rmcp's client; auth guard
cargo test  -p cruncha-acp                     # ACP client against looking_glass's lg-agent demo (skips without it)
cargo test  -p cruncha-agent                   # the built-in agent end to end (mock model APIs, real cruncha-mcp)
cargo run   -p cruncha-report --release --example report_demo -- <out dir> 5   # spike S6: PDF + PNG pages, timings, determinism
cargo run   -p cruncha-kernel-py --example setup_env   # set up the Python environment (uv, Python 3.13, packages) where the app looks
cargo test  -p cruncha-kernel-py               # the real worker (skips without the environment)
cargo run   -p cruncha-kernel-rs --release --example rs_bench -- <work dir>   # spike S5 (needs Cruncha's Rust toolchain)
cargo test  -p cruncha-kernel-rs               # a sandboxed Rust cell (skips without the toolchain)
cargo run   -p cruncha-kernel-py --release --example py_bench -- 1000000   # spike S4
<env>/bin/python python/tests/test_worker.py   # worker unit tests; <env> = ~/Library/Application Support/io.github.acmeanvil.cruncha/python/env-*
cargo clippy -p cruncha-units -p cruncha-eval -p cruncha-lang --all-targets -- -D warnings   # fast: no DataFusion

cd app && npm install                          # once
npm run tauri dev                              # run the app (Vite on :5173 + the Rust backend)
scripts/run-app.sh [--check] [--reset-prefs]  # same, from the repo root, with prerequisite checks
npm run check                                  # svelte-check (TypeScript)
npm test                                       # vitest: editor model + calc node view (jsdom)
npm run build                                  # front end to app/dist
```

The first build compiles DataFusion and takes about 10 minutes on this machine. Dependencies are built at `opt-level = 2`, even in dev builds. Rust on PATH comes from Homebrew (no `rustup`). Rust cells use Cruncha's own toolchain instead: a rustup home with `wasm32-wasip2` under `~/Library/Application Support/io.github.acmeanvil.cruncha/rust` (`rustup/`, `cargo/`; spike S5). MacPorts' rustc in `/opt/local/bin` is unused. Don't `brew install uv` here: there's no bottle for this macOS, so Homebrew builds and relinks Rust from source. The app (and `setup_env`) installs uv from PyPI into its own venv instead.

## Conventions

- Every new source file starts with `// SPDX-License-Identifier: GPL-3.0-or-later` (or `#` for Python).
- **Dependency licenses must be GPL-3 compatible:** MIT, BSD, Apache-2.0, ISC, MPL-2.0, LGPL, and GPL "v2-or-later" or v3. **Never** GPL-2.0-only, proprietary, or non-commercial/source-available licenses (for example, Symbolica). Check before adding a crate or package (`npm view <pkg> license` for npm).
- Ported Hurmet code or data (MIT) keeps Hurmet's copyright notice.
- A quantity carries the unit it was stated in (`cruncha-eval` `value::Stated`; ADR-0032 package 3); built-ins that depend on the unit (rounding; `abs`, `sign` and sums on an offset scale) use it. Values on an offset scale (°C, °F, psig, barg) can't be added or scaled by a plain number, and a difference of two is shown in Δ°C or K. Every built-in has a row in `crates/cruncha-eval/tests/units_of_builtins.rs` saying what it does with units, checked against non-SI units by hand-worked results; a new built-in without a row fails. Unit factors are checked against published values in `crates/cruncha-units/tests/conversions.rs`; corrections to the table go in `gen_table.py`'s CORRECTIONS with their source.
- Transcendental functions in the calc engine go through `cruncha_units::jsmath`, never `f64::sin` and friends: Hurmet's results depend on V8's fdlibm, and the platform libm differs in the last bit (spike S2b). `jsmath` is also deterministic across platforms.
- `deltalake` is used with `default-features = false, features = ["datafusion", "native-tls"]`. deltalake-core refuses to build without a TLS backend, and `native-tls` avoids building aws-lc from C. Use its re-exports (`deltalake::arrow`, `deltalake::datafusion`) instead of adding separate `arrow` or `datafusion` dependencies, so the versions stay in lockstep.
- Use async APIs on tokio.
- The app process is the single writer of each document it has open: its `Session` holds one `OpenDoc` (with its `Store`) per tab (ADR-0024). Document commands take an optional `doc` and call `Session::select` first (`None`: the active tab); `api.ts` adds the active tab's ID, and the editor's own saves and runs pass theirs. Anything that acts later on a document (background results, an agent) selects its document by ID, never relying on the current one. Tauri commands are thin wrappers over `Session` methods, so logic is tested without a window. It prunes (with the document's effective policy) only when an edited document closes, or when the user confirms "Trim history now".

## Store invariants (do not break)

- **History is never rewritten.** Rollback is a new commit (`Store::restore`). Never use Delta `RESTORE`. Only `Store::prune` (ADR-0011) may `VACUUM` or expire logs, with explicit parameters derived from the document's policy, after pinning refs. **Never change Delta's retention table properties**: they act on wall-clock time during unrelated commits. A document with no new edits must never lose history: `prune` acts only after edit commits since its last marker, and the activity window counts back from the last edit (`cruncha.at`), never from today.
- `doc/` is an **append-only revision log** (ADR-0010; container format 3). A commit appends the changed rows with `rev = version + 1`, and the store fails loudly if the committed version differs. Reads reduce to the highest `rev` per id. Every 50 commits the log is squashed (overwritten with current rows); old files stay, so time travel still works. Older containers are migrated on open by adding nullable columns (no data rewritten).
- Sources of at least 1 KiB live out of line (ADR-0013): the row has `source_hash` (SHA-256) and a null `source`; the text is in `blobs/ab/cdef….zst`. Blobs are immutable and written **before** the commit that references them. Only `Store::prune` deletes blobs, and only those no data file left in `doc/` or `pins/` references. Keep the layout seam (`commit_with` appends, `maintain` squashes) so a deletion-vector layout (S3 option C) can replace those two steps; `reduce_log` already reads a one-row-per-id table.
- Images are assets (ADR-0031, container format 7): `Store::put_asset` writes the bytes as they are to `assets/ab/cdef…` (SHA-256 of the bytes, immutable) **before** the commit; a cell lists the hashes it uses in `Cell::assets` (the `assets` column of `doc/` and `pins/`), and a commit refuses a row listing an asset that isn't stored. The backend recomputes a cell's `assets` from its content on every commit, including accepted proposals; the store never parses content. Edits (crop, rotation, width, dpi) are block attributes, never new pixels. Only `Store::prune` deletes assets: those no data file left in `doc/` or `pins/` lists, except ones stored since the last commit (an uncommitted import). New asset bytes count in `cruncha.blobBytes` once, on the commit that first lists them. Renditions (previews, report copies) are caches outside the container.
- Container tables are created with expired-log cleanup **disabled**. Delta's default 30-day log retention would silently destroy time travel. `Store::history` reads `doc/_delta_log/NNN.json` directly, from `manifest.earliest_version` to the latest version, and fails loudly on a gap.
- Pruning order (each step crash-safe): pin refs older than the cutoff into `pins/` → append a save-log row to `archive/` for every removed save not logged yet (ADR-0023) → checkpoint at the cutoff → write `earliest_version` to the manifest (point of no return) → VACUUM (Lite, explicit retention, fixed clock) → `cleanup_expired_logs_for(cutoff, …)` → delete unreferenced blobs, then unreferenced assets → marker squash carrying `cruncha.prunedBefore`. An interrupted prune is finished by the next call.
- Archiving (ADR-0023, container format 6) is `Store::archive_before(cutoff)`: the same pruning steps with an explicit cutoff that must be a snapshot's version (the oldest groups only, never the newest), no wait for new edits and no floor, because the user chose it. The save log in `archive/` is append-only and never pruned. The History tab hides archived groups (`history.ts` `splitArchived`) and lists them in the archive dialog; agents read them with `read_doc(snapshot)` and `history(archived)`.
- There is a single writer per container, enforced by the `.lock` file through `File::try_lock`. Tables are opened and created through the `Store`'s `LogIndexStore` (ADR-0021), whose `_delta_log` listings rely on that: anything that writes a table through other storage (e.g. a URL-based delta-rs call) must be followed by `storage.forget()`. Other writers (UI, MCP agents, CLI) must go through the process that holds the `Store`.
- The editor's saves are bound to the document and version they were made in (ADR-0032 package 1): `DocSync.load(cells, {doc, version})`, never the active tab. The `commit` command requires `doc` and `base`, and `Session::commit_seen` refuses a base the document never had or one older than its last change to shown cells (`OpenDoc::content_version`; meta-only commits, snapshots and prunes don't count). `flush()` resolves to whether everything is committed. Every way of leaving the editor (tab, version, close, window, open/new, accept) goes through App's `leaveEditor`: freeze synchronously, flush, and on failure ask (Stay here / lose them). Async editor work checks the editor's load `generation` before inserting. `app/src/App.saving.test.ts` (the real App over `src/test/appHarness.ts`, a fake backend with two documents) keeps this.
- Quitting never skips the page (ADR-0032 package 2): Quit is Cruncha's own menu item (⌘Q; File → Exit on Windows and Linux), never the predefined one. It emits `menu: quit`, and the page saves as closing the window does (`leaveApp`) before destroying the window. On macOS, `applicationShouldTerminate:` (`lib.rs` `mac_quit`) routes the Dock, logout and Apple-event quits the same way. Inputs that write to the document only on Enter or blur (an open calc's source and description, an image's caption and alt) are taken into it by `Editor.freeze()` and `Editor.flush()` (`commitPending`), so every save and every way out carries them; a new input of that kind gets a `commitPending()`. `app/src/App.leaving.test.ts` keeps this.
- One `Store::commit` is one atomic Delta version (a squash, when due, adds a second, maintenance version). Batch changes (on cell submit or idle), never per keystroke.
- A calc cell's `defines` and `reads` are always recomputed by the backend (`cruncha_eval::prepare`) when it is committed; the editor's values are ignored. A Python cell's come from the worker's scan when Python is set up. Other kinds keep what they were given.
- Rust cells (ADR-0006) are code cells like Python: the same states, trust rule, explicit Run and stored results (input hash uses the Rust toolchain label `Cells::env_label`); they run in wasmtime with an empty WASI context, and their values travel as `Plain` (also between Python and Rust). Bump `cells::CELL_FORMAT` when the generated code or the prelude changes.
- Python runs only in documents this computer trusts (`Prefs.trusted`: created here or confirmed by the user), and an edited Python cell runs only on an explicit Run; after that it re-runs when its inputs change. Never run a document's code at open without trust. On macOS the worker runs under `sandbox-exec` (`cruncha_kernel_py::sandbox`): it reads only its environment, the worker package and system libraries and fonts, writes only its scratch directory, and has no network or subprocesses; keep new worker needs inside that profile rather than widening it. On Windows (ADR-0030) the same rules come from an AppContainer with no capabilities inside a Job Object (`sandbox::windows`): the app starts the worker through its own executable (`cruncha-app --py-sandbox`; tests use the crate's `cruncha-sandbox` binary), after granting the AppContainer's SID the environment, the base interpreter, the worker package and the scratch directory; a Windows sandbox that can't be set up is an error, never an unsandboxed fallback. A cell is interrupted by SIGINT on Unix and by an `interrupt` message on Windows (`InterruptMode`; the worker's reader thread). Worker output is shown as data (text, PNG, table rows, figure specs), never as HTML.
- Interactive figures (ADR-0017, ADR-0020) are JSON specs of allowlisted MIME types (`FIGURE_MIMES`), at most 8 MB. They are drawn only inside `<iframe sandbox="allow-scripts">` frames served by the `cruncha-figure` scheme (its own CSP: eval allowed there, no network); never in the app's page, whose CSP stays without `unsafe-eval` and gains only `frame-src` for that scheme. Specs are sanitized before they're posted (no `config`, no links, data-URI images only), and the page accepts only checked messages from its own frame. Reports place the app's SVG rendering (cached by `figures::static_key`, the plot id made stable) or print FIGURE NOT RENDERED; bump `figures::PLOTLY_JS` with the npm pin.
- A prose cell is one top-level block (paragraph, heading, list, quote, rule, page break (ADR-0028: `page_break`, Markdown `\pagebreak`) or image (ADR-0031: `image`, every attribute in schema order, Markdown `![caption](cruncha-asset:<sha256>){…}`; `cruncha_prose::assets` gives the hashes it uses) or image row (`image_row`: 2–3 images, each `width` its share of the row; Markdown: the images on one line)) stored as ProseMirror JSON. Rust code that writes prose uses `cruncha_prose::to_json`, which writes exactly what the editor writes (key order, mark order, no cell attributes), so the cell doesn't look edited when it opens. A new prose node or mark goes in the editor's schema, `cruncha-prose` (JSON, Markdown both ways), the report template and the canonical fixture together. Links are http, https or mailto only, never followed by the app's page (⌘-click opens the browser).
- A calc's description is `attrs.description` (a string) on its cell, not part of its source; the UI shows it beside the result and in the variable browser. "Snapshots" in the UI are store tags (refs): unique names, kept through pruning, restorable from their pin (`Store::restore_ref`).
- Agents touch a document only through `cruncha-mcp`, served by the app (the single writer). The server is off until the user allows it, binds 127.0.0.1 only, needs a fresh bearer token, and refuses browser origins. While it runs, `connection.rs` keeps its URL and token in `<app data>/agents/server.json` (0600, written atomically, removed on stop or quit if still its own) for local clients such as looking_glass. Agents without HTTP MCP reach it through the stdio bridge (`cruncha-app --mcp-stdio <url>`, token in `CRUNCHA_MCP_AUTH`, never on the command line). Tools return the engine's results verbatim; edits are proposals, never direct writes.
- Proposals (ADR-0016, container format 4) live in the append-only `proposals/` table (created by the first one), never in `doc/`: one row per state change, folded by `proposal_id` and highest `seq`. Accepting is one human commit (`Store::accept`) carrying `cruncha.proposal`, then an `accepted` row; `Store::open` finishes an accept interrupted between the two. Each modify/delete records the cell's `base_rev`; a changed cell makes the proposal stale, accepted only with `force`. "If accepted" results come from `Engine::what_if` on a scratch copy (no commit, the document's memo untouched). Prune drops decided proposals older than the cutoff, except those accepted into a pinned version.
- API keys live only in the OS credential store (`secrets.rs`): never in `preferences.json`, never sent to the web UI, read only when an agent starts and passed in its environment. Prefs hold connections without keys.
- A document's own settings (type sizes `attrs.textSizes`, report `attrs.report`, number display `attrs.numbers`) live in its meta cell and are versioned; app-wide settings (defaults, agents, report style, `numbers`) live in `preferences.json`. Numbers (ADR-0034): the engine reads the evaluated version's meta cell over the app's setting (`engine::NumberFormat::with_document`); separators are display only, sources always use a dot.
- `format = "…"` calcs (ADR-0036) are positional, not graph names: `Engine::formats_in_force` gives each cell the nearest one above it, else the document's `attrs.numbers.format`, else the app's; several are allowed. Python and Rust values keep their `Plain` (`PyOutcome::plains`) and are rebuilt in the separators and format in force at their cell (`PyOutcome::show_in`, `Value::from_plain_shown`), never re-formatted from text. Values are never shared between Python cells: the worker's `STORE` keeps a copy taken when a run ends, and each reading cell gets its own copy (`main.private_copy`); a value that can't be copied fails its reader with a message.
- A report never evaluates: cells without a usable result print as NOT CALCULATED (with the reason), never as a pass. `@test` pass/fail comes from `Outcome::check`, not from display text. The report's title block and options are the `meta` cell's `attrs.report` (the editor doesn't show that cell). Same version → byte-identical PDF. Image blocks (ADR-0031 §6) print their own rendition at the printed width × dpi (never upscaled), a captioned one as a numbered figure; a file that can't be had prints IMAGE MISSING, never a gap.
- A code cell computes from what the document shows (ADR-0032 package 6). The worker keeps each Python value with the input hash of the run that defined it; a run names each Python input with the key the document shows, and the worker refuses any other (a failed request, never stored). A cell whose Python input the worker doesn't hold makes that cell run first (`Engine::evaluate_refilling`). Run (`Engine::rerun`) always runs: no memo or stored result stands for the cell until it has run, unless it can't run here. The environment label is `env-<lockfile>+worker-<hash of the worker's sources>`. A stored row this installation didn't store (`ran_here.rs`: digests in `results-here.txt` beside preferences.json) is labelled "not run on this computer", whatever its `computed_by` says. `RESULT_FORMAT` is 2. `app/src-tauri/src/code_cell_tests.rs` keeps this against the real worker and toolchain.
- Results do not live in `doc/`. Code-cell runs go in the append-only `results/` table (ADR-0018, container format 5; created by the first stored run), keyed by `(cell_id, input_hash)`. The hash is `engine::py_input_hash`: SHA-256 over a fixed, length-prefixed encoding of `RESULT_FORMAT`, kind, source, environment label and each read with its canonical `Plain` JSON (or upstream hash). A second hash, `engine::py_base_hash` (ADR-0019), is the same without the environment, under its own tag and with upstream Python inputs by *their* base hashes; it's the nullable `base_hash` column (added to older tables on open, still format 5). Lookup is by `input_hash` first; a `base_hash` match (another environment) is shown only while the cell can't run here (no Python, untrusted, past version, edited), labelled "different Python environment"; otherwise the cell runs. **Changing how values or outputs are encoded, or how inputs are passed, means bumping `RESULT_FORMAT`** (both hashes change); the golden hash tests guard both encodings. Storing a run is a `results/` commit, never a document version, and never counts toward the history size or retention. Long strings (images, specs) go to `blobs/` before the row, and the row lists them in its `blobs` column so prune keeps them. Stored results are data: shown without trust and for past versions, never run; ones from another host are labelled "not run on this computer" (app and report). Calc results are never stored. After a prune, `stored::retain_after_prune` keeps runs computed at an available version and runs the latest version, the earliest available version or any snapshot looks up by either hash; "Clear stored results" drops them all.
- Table properties include `delta.dataSkippingNumIndexedCols = 1` (statistics on `id` only; spike S3b).
- Commit metadata keys are `cruncha.actor`, `cruncha.message`, `cruncha.kind`, `cruncha.at` (µs; Cruncha's clock), `cruncha.restoredFrom`, `cruncha.prunedBefore`, `cruncha.proposal` (the accepted proposal's id) and `cruncha.blobBytes` (new blob and asset bytes, counted by the size limit) (see `store.rs`).

## Decisions and docs as we go

- Write an ADR (`docs/adr/NNNN-title.md`, using the template in `docs/adr/README.md`) for any significant, hard-to-reverse choice: a new dependency with lock-in, a file-format change, a semantics change, or a license-affecting change. Add it to the index table. Proposals start as **Proposed**. Only the project owner moves an ADR to **Accepted**.
- Accepted ADRs are immutable. Supersede them with a new ADR rather than editing. Ticking an action item, with a note on what delivered it, is the one allowed edit.
- `docs/TODO.md` lists every ADR action item not done yet (not started or partial). When an item is done, tick it in its ADR and remove it from `docs/TODO.md` in the same change.
- When a spike finishes, record its numbers in the relevant ADR or design doc.
- `skills/` is the agent-facing spec of the calc syntax and the MCP tools. When an implementation changes syntax, tools or semantics, update the matching skill **in the same change**.
- The agent interface reuses the user's own `~/Developer/looking_glass` (MIT; `lg-acp` and `lg-agent`). Keep the MIT notice on anything ported from it (ADR-0009). Its UX (session view, permission prompts, model menus, usage, history) is the spec for the agent panel.
- The debug log (ADR-0029, `app/src-tauri/src/applog.rs`): a new Tauri command takes the session with `s.lock("<command>")`, so its time and the lock watchdog name it; a new operation logs one line (`applog::Op`, or `applog::info/warn/error` with a category), and the page logs user actions with `logAction` (`app/src/lib/log.ts`). The log never holds document contents (sources, values, prose), keys or tokens: log names, ids and counts. Use `applog` rather than `eprintln!`.
- Windows (ADR-0030): paths come from Tauri's `app_data_dir()` (tools and tests: `cruncha_kernel_py::env::default_base`), never `~/Library`; console children start with `no_window`; shortcut labels go through `keys()` (`app/src/lib/keys.ts`); `.gitattributes` keeps LF checkouts. CI's `windows` job checks it.
- Keep this file current when layout, commands or invariants change.
