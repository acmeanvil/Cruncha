# B5 Platforms, packaging, scale (Reviewer B, ADR-0032)

- **Revision:** 828c1cc (main).
- **Scope:** Windows by reading (ADR-0030: paths, children, key labels, the sandbox launcher);
  scale by measuring (a 1,000-cell calc document); dependency licences (Rust, npm, Python).
- **Method.**
  - Windows: read `crates/cruncha-kernel-py/src/sandbox/windows.rs`, `sandbox.rs`, `env.rs`'s
    path functions, `app/src-tauri/src/connection.rs`, `stored.rs`, `lib.rs`'s menus and
    `open_*` commands, and searched the app's sources for macOS-only paths, signals and
    unwrapped key labels. **Nothing was run on Windows.**
  - Scale: the editor's own work measured in vitest (`app/src/reviewb/scale.test.ts`: the
    model in Node, and the real `EditorView` in jsdom); the backend's measured by a session
    test (`app/src-tauri/src/reviewb_tests.rs` `reviewb_perf_1000_cells`: open, evaluate, a
    mid-document edit, history, report). The backend test ran after the other builds had ended (an idle machine). The 300-image set
    of spike S8 was not re-run (a release build of the app; no number seemed to need it).
  - Licences: `cargo metadata` over the whole workspace, all platforms (1,008 packages); the
    `package-lock.json` of `app/` (175 packages, 38 of them shipped); `python/requirements.lock`.
- **Machine:** MacBook Pro, Intel i7-1068NG7 (8 threads), 32 GB, macOS 26.6.2, rustc 1.99.1
  (Homebrew), node 24.21. The editor measurements were taken while two other cargo builds ran (upper bounds); the
  backend ones on an idle machine.
- **Counts:** critical 0, high 0, medium 2, low 5 (PLAT-1 … PLAT-5, PERF-1 … PERF-2). What held: 7.

## Measurements

Editor, 1,000 and 5,000 cells (70 % calcs in chains, 25 % paragraphs, 5 % headings).
`cd app && npx vitest run src/reviewb/scale.test.ts --reporter=verbose`.

| | 1,000 cells | 5,000 cells | Grows |
| --- | --- | --- | --- |
| Build the document from cells (`docFromCells`) | 27 ms | 141 ms | linearly |
| One keystroke, model only (apply + `cellIdentity`'s pass) | 1.2 ms | 10 ms | linearly, per keystroke |
| One save: diff and signatures of every block (one cell sent) | 80 ms* | 69 ms | linearly, per save |
| Outline and variables | 0.7 ms | 6.7 ms | linearly, debounced 250 ms |
| Mount the view (jsdom, not WebKit) | 0.52 s | 1.2 s | linearly |
| One keystroke through the view (jsdom) | 6.7 ms | 16 ms | linearly |

\* includes first-call compilation; the 5,000-cell run that followed was faster.

Backend, 1,011 cells (700 calcs in chains with units, 250 paragraphs, 50 headings, one input
ten calcs read), 63 versions. A **debug** build of the app crate (dependencies at opt-level 2),
idle machine. `CARGO_TARGET_DIR=<work>/target cargo test -p cruncha-app --lib reviewb_perf -- --nocapture`.

| Step | Time |
| --- | --- |
| First commit of 1,011 cells (with evaluation) | 653 ms |
| A mid-document edit, commit to results back (60 of them) | median 196 ms, p95 246 ms, max 248 ms |
| Open (after close) | 113 ms |
| Read the cells | 30 ms |
| Evaluate everything (cold engine) | 631 ms, 0 errors |
| History (63 versions) | 26 ms |
| Report model | 461 ms |
| Typeset the PDF | 1.9 s |

Nothing here needs a finding. The edit commit is the one a user repeats: about 0.2 s in a
debug build for a change that ten calcs read; worth a release-build number before deciding
anything.

## Findings

### PLAT-1 (medium, read only) On Linux the Python worker runs with no sandbox, and the app says nothing

- Where: `crates/cruncha-kernel-py/src/sandbox.rs:18,45-49,107` (`program()` is `None` off
  macOS; `command` then returns `None` and the worker starts plain); `app/src-tauri/src/python.rs:131-146`.
- What: ADR-0005 item 2 records "seccomp on Linux remains". On Windows a missing sandbox is an
  error by rule; on Linux it is a silent fallback: a trusted document's cells read the user's
  files and use the network. Nothing in the UI or `python_status` says which case this is.
  Combined with SBX-1 (trust follows the file) this is the platform where a returned document
  does real harm.
- Failure: a Linux user (there is a Linux menu and PATH branch in the code, so a build is
  plainly intended) trusts a document; a later copy of it runs `curl`-equivalent code at open.
- Confidence: read only.
- Fix: until a Linux sandbox exists (bubblewrap is the short path: `bwrap --unshare-all
  --ro-bind` the environment, a tmpfs scratch), treat Linux as Windows was treated in
  ADR-0030 §2: no Python cell runs, or runs only after a per-session "this is not sandboxed"
  consent. `PythonStatus` gains `sandboxed`, shown in the trust banner (DOC-4).
- Test: on Linux CI, `the_sandboxed_worker_computes_but_reaches_nothing` must not skip.

### PLAT-2 (medium, read only) Windows: Stop can't reach a cell that holds the interpreter, and nothing kills it

- Where: `python/cruncha_worker/main.py:188-208` (message mode: a reader thread calls
  `signal.raise_signal`), `crates/cruncha-kernel-py/src/lib.rs:238-246`,
  `app/src-tauri/src/python.rs:67,196-204`.
- What: on Windows an interrupt is a message read by a Python thread. A cell inside a C call
  that holds the GIL (a long NumPy or SciPy call that doesn't release it, a regular
  expression) never lets that thread run, so the message isn't even read; on Unix SIGINT at
  least sets the flag. With no timeout and no kill after Stop (SBX-2), the Windows worker is
  easier to wedge than the macOS one, and Restart then hangs the same way.
- Confidence: read only (not run on Windows).
- Fix: SBX-2's fix (Stop escalates to `TerminateProcess` after the grace period) covers it.
- Test: on Windows CI: a cell `re.match(r'(a+)+$', 'a'*40 + 'b')`, Stop, the worker is
  restarted within the grace period.

### PLAT-3 (low) Three key labels added with ADR-0031 skip `keys()`

- Where: `app/src/lib/AnnotateDialog.svelte:284` ("⌘Z undoes"), `app/src/lib/CropDialog.svelte:197`
  ("undone with ⌘Z or Reset"), `app/src/lib/editor/imageView.ts:106` ("⌥ to drag freely").
- What: ADR-0030 item 4 is ticked ("shortcut labels per platform"); these three strings,
  written later, show Mac glyphs on Windows.
- Confidence: read (`grep -rn '⌘\|⌥' app/src` minus the lines that go through `keys(`).
- Fix: wrap them; add a test that scans `src/**/*.svelte` and `.ts` for the glyphs outside
  `keys(`, comments and `logAction`.
- Test: that scan.

### PLAT-4 (low, read only) The connection file has no owner-only ACL on Windows

- Where: `app/src-tauri/src/connection.rs:64-70` (`mode(0o600)` under `cfg(unix)` only).
- What: ADR-0030's own open item 6. `%APPDATA%` is per-user by default, so other accounts
  can't read it; listed so it isn't lost.
- Fix: as the ADR says. Test: on Windows CI, the file's DACL has one allow entry.

### PLAT-5 (low, read only) Scratch folders are never removed, and are found again by process id

- Where: `app/src-tauri/src/python.rs:140` (`temp_dir()/cruncha-worker-<pid>`).
- What: each run of the app (and each `cargo test` of it) leaves its folder. On this machine:
  103 of them in `$TMPDIR` (`ls -d $TMPDIR/cruncha-worker-* | wc -l`). A process that gets a
  recycled pid starts with a previous session's files (SBX-5). On Windows the folder also
  keeps a full-access ACL entry for the worker's AppContainer.
- Fix: a fresh `tempfile::TempDir` per document, removed on close and at start-up for dead pids.
- Test: after `Session::close`, the scratch folder is gone.

### PERF-1 (low) Every keystroke walks every block; every save serialises every block

- Where: `app/src/lib/editor/plugins.ts:21-57` (`cellIdentity.appendTransaction` on every
  transaction, selection moves included), `app/src/lib/editor/sync.ts:124-144` (`diff`).
- What: both are linear in the document and fine at 1,000 cells (about 1 ms and well under
  100 ms here, on a loaded machine). At 5,000 cells a keystroke costs 10 ms in the model before
  the view does anything. `cellIdentity` also runs for transactions that don't change the
  document.
- Confidence: measured (table above).
- Fix: return early from `appendTransaction` when no transaction changed the document; in
  `diff`, cache each node's signature by node identity (ProseMirror nodes are immutable, so a
  `WeakMap<Node, string>` makes a save cost the changed blocks only).
- Test: the scale test asserts a keystroke under 2 ms at 5,000 cells (model).

### PERF-2 (low, read only) The agent panel's whole state crosses to the page on every event

- Where: `app/src-tauri/src/agent_panel.rs:418-420` (`view()` clones `PanelView` with every
  entry), `:711-730` (`pump`), `:651-680` (`save` rewrites the whole conversation file after
  each turn).
- What: a long conversation (hundreds of tool cards with outputs) is cloned and serialised per
  streamed chunk. Not measured.
- Fix: send deltas (the new or changed entry) with a sequence number.
- Test: a `pump` test counting bytes emitted for 1,000 chunks.

## What held

- **Licences.** Rust, all platforms, 1,008 packages: MIT, Apache-2.0 (some `WITH
  LLVM-exception`), BSD-2/3, ISC, Zlib, MPL-2.0, Unicode-3.0, BSL-1.0, CC0, Unlicense,
  CDLA-Permissive-2.0, bzip2, and the workspace's own GPL-3.0-or-later. No GPL-2.0-only, AGPL,
  SSPL, BUSL, non-commercial or licence-file-only package. npm: MIT, Apache-2.0, BSD, ISC,
  MPL-2.0 (dev only), CC0, 0BSD, BlueOak, and one PSF-2.0 (`argparse`, under markdown-it); all
  GPL-3 compatible. Python (`requirements.lock`): NumPy, SciPy, pandas, pint (BSD), Polars,
  Plotly, mpmath/SymPy (MIT/BSD), pyarrow (Apache-2.0), matplotlib (PSF-style), Pillow (HPND):
  from my knowledge of those projects, not re-checked file by file.
- **Paths.** App data comes from `env::default_base`/Tauri's `app_data_dir`; the only
  `Library/Application Support` literals are the macOS branches of those two functions
  (`cruncha-kernel-py/src/env.rs:37`, `cruncha-kernel-rs/src/lib.rs:129`).
- **Signals.** `libc::kill` is under `cfg(unix)`; Windows uses `TerminateProcess` and message
  interrupts.
- **Children.** The worker, cargo, `hostname` (not used on Windows) and the launcher go
  through `no_window`; `open_url`/`open_path` pick `open`, `explorer` or `xdg-open`.
- **The Windows launcher, by reading** (`prepare`, `container_sid`, `grant` and the first half
  of `run` read in full; the process-creation half only by its doc comment): no capabilities; an
  inherit list of the three standard handles; a job with an active-process limit (1, or 2 for a venv redirector) and
  kill-on-close; grants only on the readable trees and the scratch folder; a missing launcher
  is an error (`sandbox.rs:91-95`).
- **The figure and image schemes** have Windows forms in the CSP and in `frameUrl()`.
- **`npm run check`** (svelte-check): 203 files, 0 errors; **`npm test`**: 22 files, 117 tests pass.

## Not reached

- Anything on a Windows or Linux machine. The dmg and its bundled resources (ADR-0032 §2 names
  "the dmg"): not built, not inspected; `tauri.conf.json`'s `resources` globs were read only.
- The 300-image document (S8) and memory numbers; scroll performance in WebKit.
- Whether Windows CI's sandbox test actually runs (the workflow file wasn't read).
- First-run downloads (uv, Python, rustup): checksums and what happens offline.
