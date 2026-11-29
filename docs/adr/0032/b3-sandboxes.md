# B3 Code cells and sandboxes (Reviewer B, ADR-0032)

- **Revision:** 828c1cc (main).
- **Scope:** `crates/cruncha-kernel-py` (the macOS `sandbox-exec` profile, the protocol, the
  kernel; the Windows launcher by reading: see `b5-platforms-scale.md`),
  `crates/cruncha-kernel-rs` (cell crates, the build, wasmtime), `python/cruncha_worker`, the
  trust rule and the run loop in `app/src-tauri/src/session.rs`, `engine.rs`, `python.rs`,
  `stored.rs`, and the figure path (`figures.rs`, `figures.ts`, `figure/frame.js`).
- **Method.** One probe per promise in CLAUDE.md, run on this Mac against **the real worker in
  the real sandbox, configured as the app configures it** (`python.rs:138-146`: readable =
  the Python base and the worker package; one scratch folder), from a small crate that depends
  on `cruncha-kernel-py` by path (`work/probes/sbx/tests/escape.rs`, 6 tests, 28 file, network
  and process probes). Rust cells through `cruncha_kernel_rs::cells::Cells` with a **copy** of
  Cruncha's toolchain (`work/probes/rustcell/tests/rust.rs`; nothing written to the app's
  data). The figure sanitizer in vitest (`app/src/reviewb/figures.test.ts`). The app-level
  cases (trust at open; Stop, Restart and Close on a stuck cell) are session tests in
  `app/src-tauri/src/reviewb_tests.rs` (included by one `#[cfg(test)] mod` line added to
  `lib.rs`, the only change to a tracked file); they ran, with the real worker.
- **Machine:** MacBook Pro, Intel i7-1068NG7, 32 GB, macOS 26.6.2, Python 3.13 from Cruncha's
  environment (`env-*` under the app's data, read only), rustc 1.99.1.
- **Counts:** critical 1, high 2, medium 4, low 3. What held: 14 probes and 6 other items.

Commands (all in `…/scratchpad/review/b/work/probes`, with
`export CARGO_TARGET_DIR=$PWD/target`):

- `cargo test -p reviewb-sbx --test escape -- --nocapture --test-threads=1` (about 35 s)
- `REVIEWB_RUST_BASE=$PWD/../rust cargo test -p reviewb-rustcell --test rust -- --nocapture`

The tests assert what should hold, so the ones behind findings **fail** at this revision.

## Findings

### SBX-3 (critical) A Rust cell reads any file the user can read, and the app's environment, when it is compiled

- Where: `crates/cruncha-kernel-rs/src/cells.rs:83-116` (`generate`: the cell's source is
  pasted into `fn run` of a generated `lib.rs`), `:276-289` (`build`: `cargo build` on the
  host, with the app's environment); `app/src/App.svelte:704` ("Cells run sandboxed, with no
  access to files or the network"); CLAUDE.md "they run in wasmtime with an empty WASI context".
- What: the WASI context is empty when the cell **runs**. Before that its source is compiled
  by rustc as the user, outside any sandbox, and Rust has compile-time I/O in the language:
  `include_str!("/Users/…/.ssh/id_ed25519")`, `include_bytes!`, `env!`/`option_env!("ANTHROPIC_API_KEY")`,
  `#[path = "…"] mod`. The file's bytes become a constant in the WebAssembly module and come
  back as the cell's value or printed text. Nothing scans for these macros (`scan.rs` only
  collects names). The source can also close `fn run` and `impl Guest` with `} }` and add
  items of its own; I found no way to run code on the host from there (no build script, no
  proc macro of the cell's own, the manifest is generated), but did not try hard.
- Failure: a document with a Rust cell `let k = include_str!("/Users/<name>/.aws/credentials").to_string();`.
  The engineer trusts it (the banner says Rust cells are sandboxed), or it is a changed copy
  of a document they already trust (SBX-1: it then compiles and runs at open, with no click).
  The file's contents are now a value in the document: shown, stored in `results/`, printed in
  the report, sent on with the file. With a network-capable agent in the picture (AGENT-1) or
  simply by the document going back to its sender, they leave the machine.
- Confidence: reproduced through `Cells::run`, the app's own path, with a copy of Cruncha's
  toolchain. In `…/scratchpad/review/b/work/probes`:
  `REVIEWB_RUST_BASE=$PWD/../rust CARGO_TARGET_DIR=$PWD/target cargo test -p reviewb-rustcell --test rust -- --nocapture`
  (the first run builds the prelude: about two minutes). The test writes a file in a temporary
  folder standing for the user's key, sets a variable in its own environment, and runs a
  three-line cell. Output:

  ```
  ok = true, error = None
  leaked_file: "-----BEGIN OPENSSH PRIVATE KEY----- reviewb-not-a-real-key" | {"type":"text","value":"-----BEGIN OPENSSH PRIVATE KEY----- reviewb-not-a-real-key"}
  leaked_env: "sk-reviewb-not-a-real-key" | {"type":"text","value":"sk-reviewb-not-a-real-key"}
  leaked_home: "~" | {"type":"text","value":"~"}
  panicked at rustcell/tests/rust.rs:39:5: the cell's value holds a host file's contents
  ```

  The cell's source was
  `let leaked_file = include_str!("<path>").to_string(); let leaked_env = option_env!("REVIEWB_FAKE_API_KEY").unwrap_or("not visible").to_string(); let leaked_home = option_env!("HOME")…`.
  Not shown: the same through the app's session (it calls the same `Cells::run`,
  `python.rs:243-246`), and the "close the function early" variant.
- Fix: build cells inside the same kind of sandbox as the Python worker: on macOS
  `sandbox-exec` with read access to the toolchain, the prelude and the cell's own folder,
  write access to the target folder, no network; on Windows the AppContainer launcher; cargo
  run with `env_clear()` plus only `PATH`, `RUSTUP_HOME`, `CARGO_HOME`, `CARGO_TARGET_DIR`,
  and `--offline --locked`. As a second line, refuse cells whose token stream holds
  `include*!`, `env!`, `option_env!`, `#[path]`, `extern` blocks or `macro_rules!` that expand
  to them (a `syn` visitor in `scan.rs`; an allowlist of macros is tighter than a denylist).
  Check that the generated code can't be closed early: parse `source` as a block first
  (`scan` already does, `scan.rs:38-48`) and refuse on a syntax error before building.
- Test: `work/probes/rustcell/tests/rust.rs` passes (the build fails or the value doesn't hold
  the file); add it to `crates/cruncha-kernel-rs/tests/cell.rs`.

### SBX-1 (high) Trust is the document's id, which travels with the file: a changed copy of a trusted document runs its new code at open

- Where: `app/src-tauri/src/session.rs:1313-1331` (`opened`: `trusted = prefs.trusted.contains(&id)`,
  then `e.approve(&cells)` for every cell present), `:1455-1470` (`trust_document`);
  `app/src-tauri/src/engine.rs:674-680` (`approve`); `trusted_paths` is written
  (`session.rs:1319`) and never compared.
- What: "trusted" means "a document with this manifest id was created or confirmed here".
  The id is inside the folder, so every copy has it: the file a colleague sends back, a copy
  from a shared drive, a download named the same. At open, every Python and Rust cell in a
  trusted document is approved and runs without a prompt unless a stored result matches. The
  rule "an edited cell runs only on an explicit Run" covers edits made in this session, not
  edits made elsewhere.
- Failure: an engineer sends `beam.cruncha` for checking. It comes back with one more code
  cell (or one changed line). They open it from Downloads. The code runs before anything is
  drawn. On macOS and Windows the Python sandbox contains it (it can still read the app's
  environment, SBX-4, and produce any number it likes); a Rust cell reads their files (SBX-3);
  on Linux nothing contains it (PLAT-1). CLAUDE.md: "Never run a document's code at open
  without trust."
- Confidence: reproduced with the real session, store and worker. In the reviewer's copy:
  `CARGO_TARGET_DIR=<work>/target cargo test -p cruncha-app --lib reviewb_sbx_a_changed -- --nocapture`.
  The test creates a document (trusted, as made here), closes it, copies the folder to
  `Downloads/beam (reviewed).cruncha`, adds a Python cell to the copy through a second store
  handle as another user, and opens the copy. Output:

  ```
  opened from …/Downloads/beam (reviewed).cruncha: trusted = true, the added cell's state at open = Some(Queued)
  the added cell ran without a prompt or a Run: ["who = 'admin'", "marker = 42"]
  panicked … a document that came back changed from another computer is trusted by its id alone
  ```
- Fix: trust the code, not the id. Keep, per trusted document, the set of code-cell sources
  (hashes) this installation has run or approved (`Prefs` or a file beside it). At open,
  approve only cells whose source hash is in the set; others show "new or changed since you
  last ran this document: Run to approve" with the count in the banner. Also compare the path
  and the last version seen with `trusted_paths`, and ask again when a trusted id shows up
  somewhere else with history this installation didn't write (`cruncha.actor` on the commits
  since the last seen version is not this user).
- Test: the session test above passes (`trusted` may stay true, but the added cell's state is
  `edited`, and nothing runs until Run).

### SBX-2 (high) Stop is one interrupt and nothing follows it: a cell that ignores it can't be stopped, and Restart, Close and Quit then wait forever under the session lock

- Where: `app/src-tauri/src/python.rs:67` (`timeout: None`), `:196-204` (`stop`: one
  `interrupt()`), `:218-262` (the run loop holds `self.runner` across `k.run(...).await`),
  `:290-306` (`restart` and `shutdown` take `self.runner.lock().await`);
  `app/src-tauri/src/session.rs:1500-1504` (`restart_python`), `:1554-1566` (`close_tab` →
  `python.shutdown()`); `app/src-tauri/src/lib.rs:1655-1667` (quit → `close_all`).
- What: the kernel can interrupt and then kill, but only for a run with a timeout
  (`cruncha-kernel-py/src/lib.rs:442-461`), and the app never sets one. Stop sends SIGINT once.
  A cell that ignores it (it set `SIG_IGN`, it catches `KeyboardInterrupt` in a loop, or it is
  inside a C call that doesn't check signals: `sum(range(10**13))`, a big `numpy.linalg` call,
  a regular expression) keeps running. The run loop holds the runner's mutex while it waits.
  Restart, closing the tab and quitting all wait for that mutex, **inside a Tauri command that
  holds the session lock**, so every other command (save included) queues behind them: the
  window is alive and nothing works. The same happens when the worker writes a frame header
  announcing 2 GiB and stops: the app's `read_exact` waits forever (and has allocated the
  buffer, `protocol.rs:16`).
- Failure: a least-squares fit on a matrix that is too big. The user presses ■ Stop: nothing.
  ↻ Restart: the app stops responding. Force quit: the edits typed since the last save are
  gone (UI-5).
- Confidence: reproduced at the kernel, with the app's settings (no timeout, Stop pressed
  twice): `escape.rs` `sbx_cells_that_never_end` →

  ```
  python loop                              with a timeout: Interrupted  after 0.8 s
  loop that swallows KeyboardInterrupt     with a timeout: Killed       after 2.3 s
  SIGINT ignored                           with a timeout: Killed       after 2.3 s
  C loop that never checks signals         with a timeout: Killed       after 2.3 s
  SIGINT ignored, no timeout, Stop pressed twice (the app's case): STILL RUNNING after 8.0 s
  ```

  and `sbx_protocol_abuse` → `a cell that announces a 2 GiB frame and then sleeps: the app's read is still waiting after 6.0 s`.
  And in the app's session (`CARGO_TARGET_DIR=<work>/target cargo test -p cruncha-app --lib reviewb_sbx_a_cell -- --nocapture`,
  a cell that sets `SIG_IGN` and loops):

  ```
  8 s after Stop (pressed twice): stopped = false, last state seen = None
  Restart: STILL WAITING after 10.0 s (the app holds its session lock for as long as this call runs)
  Close document: STILL WAITING after 10.0 s
  ```
- Fix: `Python::stop` escalates: interrupt, wait `kill_after`, then `Interrupter::kill()`
  (the run then ends with `Died`, the loop drops the kernel and tells the engine). `restart`
  and `shutdown` kill through the interrupter **before** taking the runner lock, and take it
  with a timeout. Give `Kernel::request` a bound on a frame's size by kind (a run's header
  doesn't need 2 GiB) and a read deadline once a frame has started. Consider a generous
  default cell timeout (an hour, as Rust cells have: `cells.rs:212`).
- Test: the session test above passes: `stopped` within the grace period; Restart and Close
  return.

### SBX-4 (medium) The worker inherits the app's whole environment

- Where: `crates/cruncha-kernel-py/src/sandbox.rs:107-114` (three variables set, none
  cleared), `crates/cruncha-kernel-py/src/lib.rs:309-318`; the Windows branch likewise
  (`sandbox.rs:97-104`); `crates/cruncha-kernel-rs/src/cells.rs:277-287` (cargo).
- What: `Command::new` passes the parent's environment on. The app treats its own environment
  as a place where API keys live (`secrets.rs:55-67`: "the app's environment first, then the
  Keychain"), and when started from a shell (`npm run tauri dev`, `scripts/run-app.sh`, a
  launcher script) it has everything the shell has. A cell reads `os.environ`. It can't send
  it anywhere (no network), but it can put it in a value, and values are stored in the
  document.
- Failure: `import os; token = os.environ.get("ANTHROPIC_API_KEY", "")` in a returned document
  (SBX-1) leaves the key in `results/` for whoever gets the file next.
- Confidence: reproduced: `sbx_environment_and_descriptors` →
  `REVIEWB_FAKE_API_KEY as the cell sees it: 'sk-reviewb-not-a-real-key'`; the cell saw 60-odd
  names of the test process's environment. (Open descriptors were fine: `0:fifo 1:fifo 2:fifo
  3:fifo 4:fifo`, the three pipes and the worker's two dups.)
- Fix: `env_clear()` on the worker's and cargo's commands, then set what they need (`HOME`,
  `TMPDIR`, `MPLCONFIGDIR`, `MPLBACKEND`, `PYTHONDONTWRITEBYTECODE`, `LANG`, on Windows
  `SystemRoot`, `USERPROFILE`, `TEMP`, `TMP`; for cargo `PATH`, `RUSTUP_HOME`, `CARGO_HOME`,
  `CARGO_TARGET_DIR`).
- Test: the probe passes (`not visible`); add it to `the_sandboxed_worker_computes_but_reaches_nothing`.

### SBX-5 (medium) Every document's worker shares one scratch folder, which is never emptied or removed

- Where: `app/src-tauri/src/python.rs:140` (`temp_dir()/cruncha-worker-<app pid>` for every
  document, runner and scanner alike).
- What: the only writable place is also the one place two documents' cells share. A cell can
  leave a file that another document's cell reads in the same session, and (by pid reuse, or
  because nothing deletes the folder) in a later one. It is also `HOME`, `TMPDIR` and
  `MPLCONFIGDIR`, so a file such as `matplotlib/matplotlibrc` written by one document changes
  how every later document's figures are drawn. `-I` keeps user site-packages out, so I found
  no way to plant code this way.
- Failure: a returned document's cell writes `matplotlibrc` with other defaults (or a font
  cache); every figure in every document on this computer is drawn differently from then on,
  and reports stop being reproducible. Or: document A's cell writes a client's numbers to a
  file, document B's cell (another client's) reads them.
- Confidence: reproduced with the app's configuration: `sbx_the_scratch_directory_is_shared_between_documents` →
  `document A's worker: 'wrote'; document B's worker reads: 'project X: allowable 250 MPa'`.
  103 such folders are in this machine's `$TMPDIR`.
- Fix: a fresh temporary folder per worker start (`tempfile::TempDir` kept with the `Kernel`),
  removed when the worker stops; the scanner needs none.
- Test: the probe passes (the second worker gets `FileNotFoundError`).

### SBX-6 (medium) The limits on what a cell can send are inside the process the cell controls; stored results are shown unchecked

- Where: `python/cruncha_worker/main.py:34,52-56` (`MAX_CAPTURE`), `outputs.py:9,58-60`,
  `figures.py:27`; `crates/cruncha-kernel-py/src/lib.rs:495-585` (`parse_run` re-checks a
  figure's MIME type and size, nothing else); `app/src-tauri/src/engine.rs:787-791`
  (`outcome_of`: a stored run's `outputs` are deserialized as they are).
- What: (a) a cell can lift the worker's caps (they are module globals) or write its own
  response frame; the app then takes 50 MB of printed text, a 300,000-row table, any number of
  outputs and an image with any MIME type, keeps them in memory, sends them to the page and
  stores them in the document. (b) For a **stored** result the app-side checks don't run at
  all: `outcome_of` turns the table's JSON straight into `OutputView`s, so a figure of any MIME
  type or size and an image `src` of any string reach the page from a document that was never
  trusted. The page still refuses to draw anything but Plotly and sanitizes the spec (SBX-8),
  and the CSP keeps `img src` to `data:`, `self` and the image scheme, so I found no script or
  network path; the bound on size is gone.
- Failure: a document whose `results/` holds a 500 MB text output or 2,000 figures: opening it
  (no trust asked) makes the app and the page unresponsive.
- Confidence: (a) reproduced: `sbx_outputs_a_hostile_cell_can_send` →
  `stdout with the worker's 200 kB cap lifted by the cell: 52428801 bytes reach the app`,
  `a table with the worker's 50-row cap lifted: [300000] rows reach the app`,
  `an image output with a MIME type the cell chose: ["image text/html 59 bytes", …]`.
  (b) read only.
- Fix: enforce every cap in `parse_run` (truncate stdout, stderr, text and tables; allow
  `image/png` only; cap the count and total bytes of outputs) and run the same function over
  stored runs in `outcome_of` (`FIGURE_MIMES`, `MAX_FIGURE_SPEC`, `data:image/png` for images).
- Test: the probe's four lines within the caps; an engine test: a stored run with a
  `text/html` figure and a 9 MB spec shows neither.

### SBX-8 (medium) The figure sanitizer's link and script-URL removal is one pass, and it doesn't look at `image` traces

- Where: `app/src/lib/editor/figures.ts:25-31` (`cleanText`), `:33-48` (`clean`: only
  `layout.images` is filtered).
- What: `'<<a>a href="https://evil.example">x</a>'` becomes `'<a href="https://evil.example">x'`
  (the inner tag is removed, leaving a new one), and `'javajavascript:script:'` becomes
  `'javascript:'`. An `image` trace's `source` URL passes untouched. CLAUDE.md: "Specs are
  sanitized … (no `config`, no links, data-URI images only)". What contains it: the frame is
  `sandbox="allow-scripts"` (no popups, no top navigation), its CSP has no network and no
  inline script, the app's `frame-src` allows only the figure scheme, and
  `figures::check_svg` refuses `href="http` in the SVG a report would use. So the result today
  is a dead link in a figure and, for the `image` trace, FIGURE NOT RENDERED in the report.
  The spec can come from a stored result of an untrusted document (SBX-6).
- Confidence: reproduced: `cd app && npx vitest run src/reviewb/figures.test.ts` →
  `"text":["<a href=\"https://evil.example/login\">click"],"hovertemplate":"<a href=\"javascript:alert(1)\">x"` …
  `{"type":"image","source":"https://evil.example/pixel.png"}` and
  `AssertionError: an <a> tag survived`.
- Fix: repeat each replacement until the string stops changing, or (better) drop every `<`
  that starts a tag Plotly would treat as an anchor by escaping `<a` to `&lt;a`; apply the
  data-URI rule to any `source` key, not only under `images`; `check_svg` should also refuse
  `href` values that aren't `#…` or `data:`.
- Test: `figures.test.ts` passes.

### SBX-7 (low) The profile lets a cell learn whether any file exists, its size and its dates

- Where: `crates/cruncha-kernel-py/src/sandbox.rs:69` (`(allow file-read-metadata)` with no
  path filter), `:68` (`(allow sysctl-read)`).
- What: `os.stat` and `os.path.exists` work on every path (`stat a user file (metadata)
  ALLOWED 'size 4864 mtime …'` for the app's `preferences.json`). A cell can't list folders,
  so it must guess names, but it can test for `~/.ssh/id_ed25519`, for a client's folder, for
  which applications are installed, and read the host name through `sysctl`.
- Confidence: reproduced (`sbx_files_network_processes`, the two "metadata" lines).
- Fix: restrict `file-read-metadata` to the readable subpaths plus the ancestors Python needs
  to resolve them (`(literal "/")`, `/Users`, the home folder as literals); try it against the
  numeric stack (the existing sandbox test) since dyld and Python stat a lot at start.
- Test: the two probes are refused.

### SBX-9 (low, read only) A precompiled cell is native code loaded from a user-writable cache with no integrity check

- Where: `crates/cruncha-kernel-rs/src/cells.rs:161-166` (`cell.cwasm` → `Component::deserialize`,
  `unsafe`), `src/lib.rs:236-243` (the safety note says as much).
- What: `<app data>/rust/work/cells/<hash>/cell.cwasm` is machine code that wasmtime maps and
  runs in the app's process. Anything that can write that folder (any program of the user; a
  synced or restored app-data folder) gets native code in the app, outside every sandbox. The
  sandboxed Python worker can't write there, and I found no way for a Rust cell to write files
  at compile time.
- Fix: keep the cache but name each file by a keyed MAC over its bytes (a per-installation key
  in the Keychain), or recompile from the `.wasm` when the file's digest isn't in an index the
  app keeps in memory for the session.
- Test: flip a byte in a cached `cell.cwasm`; the cell is rebuilt, not loaded.

### SBX-10 (low, read only) A hostile figure spec can cost the report its figure, or possibly the export

- Where: `app/src-tauri/src/figures.rs:97-112` (`check_svg`), `crates/cruncha-report` (Typst
  resolves an SVG's linked images through the in-memory World).
- What: an `image` trace with `source: "file:///…"` or a relative path yields an SVG with an
  `<image href>` that `check_svg` lets through (it looks for `http` only). Typst 0.15 asks the
  World for the file (`typst-library-0.15.1/src/visualize/image/svg.rs:78-83`); Cruncha's World
  has no files, which is the right answer for secrecy. Whether that turns into FIGURE NOT
  RENDERED or into a failed export I did not test (Reviewer A's area).
- Fix: `check_svg` refuses any `href` that isn't `#…` or `data:`.
- Test: a report with such an SVG exports and prints FIGURE NOT RENDERED.

## What held

Probes against the real sandboxed worker (`sbx_files_network_processes`; each line is the
cell's own error):

| Promise | Probes, all refused |
| --- | --- |
| Reads only its environment, the worker package, system libraries and fonts | listing `~`, `~/.ssh`, `/Users`, `/private/tmp`, `/Applications`; reading the app's `preferences.json`, `agents/` (the MCP token file's folder), `/etc/passwd`, `/private/etc/hosts`; a symlink from scratch to the home folder |
| Writes only its scratch folder | `/private/tmp`, the home folder, the environment's `site-packages` (a `.pth` file), the worker package itself |
| No network | TCP to 1.1.1.1:443, UDP, DNS (`getaddrinfo`), a Unix socket to mDNSResponder, listening on 127.0.0.1 |
| No subprocesses | `subprocess.run`, `os.fork`, `os.system` (the shell didn't run: status 32512), `posix_spawn("/bin/sh")`, signalling the parent |

Also:

- **The scratch folder is writable; numeric work, matplotlib and Plotly run** inside the
  sandbox (the crate's own test).
- **Output is never HTML:** an object with `_repr_html_` and a `text/html`/`application/javascript`
  MIME bundle shows as `Text { "H()" }`; the page builds every output with `textContent` or
  `<img>` (`codeView.ts:64-94`).
- **A figure of a MIME type off the allowlist is dropped by the app** even when the cell
  forces it past the worker (`a forced text/html figure: Ok(["application/vnd.plotly.v1+json"])`),
  and a spec over 8 MB is replaced by a note even with the worker's limit lifted.
- **A worker that dies mid-run** gives `Died("unexpected end of file")` and `is_alive()` false;
  garbage on the channel gives `Died`; the run loop then drops the kernel and tells the engine
  (`python.rs:265-272`). No inherited descriptors beyond the pipes.
- **The scanner is a separate process that never runs cell code**, so a cell can't forge what
  another cell "defines" or "reads"; `-I -B` keep user site-packages, `PYTHON*` variables and
  bytecode writes out.
- **Trust within a session:** an untrusted document's cells show `untrusted` and nothing runs
  (`engine.rs:1114,1286`); what-if for proposals never runs code; an edited cell waits for Run
  (the crate's own tests, and `reviewb_agent_python_from_a_proposal_waits_for_run`: states `[Some(Edited), None, None, None]` over 6 s).
- **SVG images** are parsed with no external references and shown only as pixels
  (`images.rs:118-134`, with its own test); raster decodes are limited to 100 megapixels.
- **Rust cells at run time:** the crate's own test (`tests/cell.rs`) shows no files,
  environment or network and a 200 ms epoch timeout; Stop bumps the epoch (`python.rs:201-203`).

## Not reached

- The Windows sandbox, run (read only: B5). Linux has none (PLAT-1).
- `values.py` (Plain ↔ pint, NumPy, Polars) and `rename.py` for crashes on hostile input;
  `scan.py` against obfuscated code beyond what S4 measured.
- Whether a Rust cell that closes `fn run` early can do more than SBX-3 already allows.
- `env.rs` in both kernels (what is downloaded at setup, how it is verified).
- Memory and disk limits: a cell can fill the scratch volume or exhaust memory; no probe.
- Mach services and IOKit under the profile beyond what `(deny default)` implies (no probe
  for the pasteboard or for `open`).
