# ADR-0037: A Rust cell's build is confined: one sandboxed `rustc` per cell against a prelude built from Cruncha's own sources; no precompiled code loaded from disk (amends 0006)

**Status:** Accepted (2026-11-29, by the owner, as written)
**Date:** 2026-11-29
**Deciders:** acmeanvil

## Context

ADR-0006 put Rust cells in wasmtime with an empty WASI context, and that part holds: a running cell has no files, environment, network or clock. But a cell's source is compiled before it runs, and the design review (ADR-0032, [`b3-sandboxes.md`](0032/b3-sandboxes.md)) found the compile wide open:

- **SBX-3 (critical).** `cells::build` ran `cargo build` on the host as the user, with the app's environment. Rust has compile-time I/O in the language:
  - `include_str!`, `include_bytes!`, `include!`, `#[path] mod` read any file the user can;
  - `env!` and `option_env!` read the app's environment (API keys among it).
  
  The bytes become constants in the module and come back as the cell's value. The reviewer's probe (`0032/repro/b/probes/rustcell`) returned a stand-in SSH key and a stand-in API key as cell values. A cell could also close the generated `fn run` with `} }` and add items of its own.
- **SBX-9 (low).** `cells/<hash>/cell.cwasm` is machine code, mapped into the app's process by `Component::deserialize` (`unsafe`) with no integrity check. Anything that can write the app's data folder gets native code into the app, outside every sandbox.

The review's pattern 5 decides the shape: *the boundary is the life of the code (compile, run, stop, output), on every platform Cruncha ships for*. The owner's decisions (ADR-0032, 2026-11-29) add:

- Rust cells keep working, confined, on macOS, Windows and Linux; turning them off on a platform is not a solution;
- a sandbox that can't be set up is an error, never an unconfined build.

Two facts shape the solution:

- **A cell's build needs very little.** The cell crate's only dependency is `cruncha-prelude`, a crate Cruncha ships. The generated `Cargo.toml` has no build script and no proc macro of the cell's own. Every cell needs the same compiled prelude, which `cargo` builds once into the shared target directory. After that, a cell is a single `rustc` invocation. It reads:
  - the toolchain (its sysroot);
  - the prelude's `.rlib` and its dependencies;
  - the cell's `src/lib.rs`.
  
  It writes one `.wasm` and runs the toolchain's own linker (`wasm-component-ld` → `rust-lld`). Measured on this Mac, it builds unchanged under a deny-by-default `sandbox-exec` profile.
- **`cargo` in a sandbox is harder to confine than `rustc`.** It wants to:
  - write into `CARGO_HOME` (the package-cache lock, the global cache tracker);
  - write the shared target directory for every unit (fingerprints, `.cargo-lock`, the cell's outputs beside the prelude's);
  - run build scripts.
  
  A sandbox that allows all that lets one cell's build write beside another document's artifacts. The confined process needs write access only because cargo is in the loop.

## Decision

### 1. Two stages: the prelude is built from Cruncha's sources, a cell is built by a confined `rustc`

**Stage 1, the prelude.** No document's text reaches this stage, so it's setup, not a cell's build. It is built per prelude version:

- **Sources.** `cargo` builds the embedded `cruncha-prelude` (written to `<work>/guest-<hash>/`) for `wasm32-wasip2` into `<work>/target`. The new `Cargo.lock` is embedded with the guest sources.
- **Pinned dependencies.** The build uses `--locked --offline`, so cargo checks every crate it uses against the lock's checksums.
- **Fetch.** `cargo fetch --locked` is the only step that uses the network, and it runs only when the offline fetch finds a crate missing. It downloads and unpacks, and runs no crate's code.
- **Environment.** Every `CARGO*`, `RUSTC*`, `RUSTFLAGS`, `RUSTDOC*` and `RUSTUP*` variable is removed. The toolchain's own `cargo` and `rustc` are named directly, so the rustup proxies and the user's overrides play no part.
- **Output.** The build's JSON messages give the prelude's `.rlib`, its dependency directories and the native link paths its build scripts declare.
- **When.** At setup (`env::warm`), and once per session at the first Rust cell, where it's a no-op unless the app's prelude changed.

This stage is not OS-sandboxed. It runs the build scripts and proc macros of pinned crates.io dependencies with Cruncha's own sources, the same trust as `rustup-init` and the Python environment's locked install. Confining it too is a hardening option (see Consequences).

**Stage 2, a cell.** A cell is one `rustc` invocation, with no cargo:

```
rustc --crate-name cell_<hash> --edition=2024 src/lib.rs --crate-type cdylib --target wasm32-wasip2
      -C opt-level=2 -C embed-bitcode=no -C strip=debuginfo --error-format=json --out-dir out
      --extern cruncha_prelude=<rlib> -L dependency=<prelude deps…> -L native=<prelude link paths…>
```

It runs in `cells/<hash>/` under the build sandbox (§2). Compile errors are rustc's JSON diagnostics, mapped to the cell's lines as before. On success the app moves `out/cell_<hash>.wasm` to `cells/<hash>/cell.wasm` and removes `out/` and `tmp/`.

### 2. The build sandbox: what the cell's compiler may touch

The rules apply to every process of the cell's build: `rustc`, `wasm-component-ld`, `rust-lld`.

| | Allowed | Everything else |
| --- | --- | --- |
| Environment | `TMPDIR` (`TEMP`/`TMP` on Windows) set to the build's `tmp/`; `PATH` to system directories; `SystemRoot` on Windows | cleared: `option_env!` sees nothing of the app's |
| Read | the toolchain directory (`rustup/toolchains/<version>`); the prelude's artifact directories (read only); the cell's own `cells/<hash>/`; system libraries | denied, metadata included (macOS: only the allowed trees and their ancestors can be stat'ed) |
| Write | the cell's `out/` and `tmp/` | denied, so the shared target directory is never written by a cell's build |
| Run | programs inside the toolchain directory | denied |
| Network | none | denied |

Per platform:

- **macOS.** `sandbox-exec` with a deny-by-default SBPL profile written per build, the same mechanism as the Python worker's (ADR-0005).
- **Windows.** An AppContainer with no capabilities, `io.github.acmeanvil.cruncha.build`, inside a Job Object (ADR-0030's launcher):
  - **Its own container.** It has its own SID, separate from the worker's, so the worker never gains the toolchain or a cell's folders, and a build never gains the Python environment or its scratch folder.
  - **Grants.** The toolchain and the prelude's directories get read and execute, inheritable and set once. The first grant on the toolchain takes a while, once. Each cell's folder gets read, and its `out/` and `tmp/` get full access. Those two are deleted after the build, so the grant doesn't outlive it.
  - **Job Object.** At most 8 active processes (rustc, the component linker, lld), kill on close, no UI handles, no clipboard.
  - **Launcher.** The app's own executable with `--build-sandbox` starts the build; tests use the crate's `cruncha-build-sandbox` binary. Without a launcher, the build fails.
- **Linux.** No build sandbox yet, so the build fails with an error naming ADR-0040, and is never run unconfined. Package 17 (ADR-0040) plugs in at one place, `cruncha_kernel_py::sandbox::Rules::command`'s Linux arm (marked `ADR-0040`). It needs the same table as above:
  - **Files:** Landlock (kernel 5.13+; ABI 1 for files, ABI 4 for TCP on 6.7+), applied in a `pre_exec` hook. The allowed trees are read-only or read-write as listed, execute only inside the toolchain.
  - **Network:** a network namespace or a seccomp filter on `socket(2)` families other than `AF_UNIX`, since Landlock ABI below 4 has no network rule.
  - **Other:** `PR_SET_NO_NEW_PRIVS`, and the environment cleared as on the other platforms.
  - **The alternative:** bubblewrap or unprivileged user namespaces. These are simpler to write but often disabled (Ubuntu 24.04 restricts unprivileged user namespaces through AppArmor), so they would need a fallback, and a fallback here may only be an error.
  - ADR-0040 decides between them, for the Python worker too. A kernel without Landlock is an error there as well.

### 3. Where the sandbox code lives

The confinement code stays in `cruncha_kernel_py::sandbox`, and `cruncha-kernel-rs` depends on `cruncha-kernel-py` (whose dependencies are tokio, serde, sha2 and libc, already in the Rust kernel's tree). The module gains:

- `Rules`: what a program may read, write and run;
- `Rules::profile`, the SBPL text;
- `Rules::command`, the per-platform start;
- on Windows, `windows::prepare_build` (grants) and `windows::launch_build` (the launcher's `main`, sharing the worker's `CreateProcessW` + Job Object code).

The worker's own `Sandbox` is unchanged. A separate `cruncha-sandbox` crate is the tidier home. Moving the module there is mechanical, but it waits until the parallel fixes to the worker's profile (ADR-0032 package 10) have landed, so they don't collide.

### 4. The shared target directory can't be poisoned by a cell

- **Shared, read only.** Only stage 1 writes `<work>/target`, and only from Cruncha's own sources. A cell's build may read the prelude's directories and write only its own `cells/<hash>/out` and `tmp`.
- **Named by content.** A cell's folder name `<hash>` is the first 32 hex digits (128 bits) of SHA-256 over:
  - `CELL_FORMAT`;
  - the prelude's identity (its guest hash);
  - the generated code.
  
  So one document's cell can't occupy the name of another's, and an unchanged cell in two documents shares one build.
- **Isolated.** A build can't read another cell's source, so another document's code stays private too.

### 5. No precompiled machine code is loaded from disk (SBX-9)

The disk cache is the `.wasm`. wasmtime validates it and runs it in the same empty sandbox whatever its bytes, so a tampered file can only change that cell's result. A user program can already do that to the document itself.

Cranelift compiles the `.wasm` to machine code once per session, about 50 ms for a cell in spike S5. The compiled component is kept in memory only. `Runtime::precompile` and the `unsafe` `load_precompiled` are removed.

### 6. A second, lexical line (defence in depth)

The OS sandbox is the fix; this check makes the common cases fail early with a clear message. Before a build, a cell is refused with a compile error at its own line when:

- **Its function body isn't one body.** The source must parse as a single function body: balanced, no second item after a `}`. So it can't close `fn run` and add items.
- **It uses a macro outside an allowlist.** The allowlist is the formatting and assertion macros, `vec!`, `matches!`, `json!` and the like, plus the cell's own `macro_rules!`. A metavariable can't be invoked as a macro (`$m!`).
- **It names compile-time I/O.** That is `include`, `include_str`, `include_bytes`, `option_env`, `asm` or `global_asm` anywhere, or `env` followed by `!` or `as`.
- **It uses an attribute outside an allowlist.** The allowlist is lint levels, `derive` of the standard traits, `inline`, `must_use`, `repr`, `cfg`, and `doc` with a literal. So `#[path]`, `#[link]`, `#[export_name]`, `#[no_mangle]`, `#[cfg_attr]` and inner attributes are refused.
- **It uses `extern`.**

### 7. `CELL_FORMAT` is `rust-cell/3`

The build invocation changed: rustc directly, the prelude built at opt-level 2 on its own. It is part of every Rust result's environment label, so stored Rust results from before are found by their base hash only (ADR-0019) until the cell runs again.

## Options Considered

### Option A: `cargo build` as today, inside the sandbox, `--offline --locked`, env cleared (the review's proposal)

| Dimension | Assessment |
| --- | --- |
| Complexity | Low in code; the profile needs writes to `CARGO_HOME` (locks, cache tracker) and the whole target directory |
| Cost | None at run time |
| Scalability | As today |
| Team familiarity | High |

**Pros:** smallest change; the deps' build scripts run confined too.

**Cons:**
- The confined process must be able to write the shared target directory and parts of `CARGO_HOME`, so one cell's build is a process with write access to every other cell's and the prelude's artifacts. A sandbox can only narrow that with path patterns (SBPL regexes), which Windows ACLs don't have.
- The deps' build scripts on Windows need MSVC's `link.exe`, found through the registry and COM, which an AppContainer may not reach.

### Option B: Cargo for the shipped prelude, one confined `rustc` per cell (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Moderate: the prelude's artifacts are read from cargo's JSON; the cell's rustc flags are Cruncha's to keep in step with what cargo would pass |
| Cost | A warm cell build: 0.39 s of `rustc` under the sandbox by hand (0.43 s for `cargo build` before); 0.49–0.67 s through `Cells::run`, Cranelift included (`rs_bench`, below) |
| Scalability | Builds don't contend for cargo's locks; one at a time as before |
| Team familiarity | rustc's flags are documented and stable |

**Pros:**
- The cell's compiler gets read-only access to everything shared, and writes only its own folder.
- No cargo, `CARGO_HOME` or build script in the confined stage.
- The same rules on every platform, expressible as plain directory grants.

**Cons:**
- Stage 1 is not OS-confined; it is input-confined (embedded sources, locked checksums, scrubbed environment).
- If the toolchain or the prelude ever needs a flag cargo would add (a new `-C` default), Cruncha passes it itself.

### Option C: The lexical filter alone

**Pros:** no platform code.

**Cons:**
- Rust's compile-time surface is open-ended: macros of dependencies (wit-bindgen's `generate!` reads paths), `cfg_attr` producing attributes, new built-in macros in future toolchains.
- A filter that misses one leaks files; a sandbox that misses one fails the build. Kept as the second line only (§6).

### Option D: Build in a WebAssembly-hosted `rustc`, or on a server

**Pros:** the compiler itself sandboxed.

**Cons:**
- No maintained `rustc` for wasm hosts with `wasm32-wasip2` linking.
- A server breaks offline use and sends documents' code off the machine.

### Option E: No Rust cells where the build can't be sandboxed

Rejected by the owner (ADR-0032, 2026-11-29).

### For SBX-9: a keyed MAC on the cached machine code

The review's other proposal: keep `cell.cwasm`, with a MAC under a key kept in the OS keychain.

**Pros:** no recompile at a session's first run.

**Cons:**
- It adds the keychain to the kernel crate, and a key to manage.
- The win is about 50 ms per cell per session, and stored results (ADR-0018) mean most cells don't run at open anyway.

Rejected for now; it can return if the cost shows.

## Trade-off Analysis

The chosen split trades a little Cruncha-owned build plumbing (the `rustc` command line, reading cargo's artifact messages) for a confined process that needs no write access to anything shared and no package-manager state. That one property makes the sandbox the same short list of directories on macOS, Windows and, later, Linux. It also answers the "one document poisons another's build" question by construction rather than by profile patterns.

Leaving stage 1 outside the OS sandbox is the one concession. It's acceptable because nothing a document contains reaches it, its inputs are pinned by checksum, and it is the same trust the app already gives `rustup-init` and the locked Python install.

## Measured (2026-11-29)

`cargo run -p cruncha-kernel-rs --release --example rs_bench`, on the reviewers' MacBook Pro (Intel i7-1068NG7), Rust 1.99.1, macOS sandbox. Other builds were running on the machine, so the cold figure varies.

| Step | Time |
| --- | --- |
| Prelude, cold: an empty target directory, the dependencies compile (stage 1, once per prelude version, at setup) | 77–140 s |
| Prelude, fresh: a new session's check (stage 1, a no-op) | 0.26 s (one outlier of 9 s under load) |
| First cell build, sandboxed (stage 2) | 0.60–0.78 s |
| Warm build after an edit, sandboxed (Cranelift included) | 0.49–0.67 s |
| Unchanged cell, new session: Cranelift from the cached `.wasm` (SBX-9's cost) | 75 ms |
| Unchanged cell, same session | under 1 µs |
| Cranelift compile of a component; instantiate | 56 ms; 0.16 ms |
| Calls: no data; 100k `f64`; JSON `run` with two inputs | 1.2 µs; 0.21 ms; 3.3 µs |

The cold prelude figure is higher than S5's 30 s. The difference is mostly the machine's load. Some is also that the prelude is now built on its own at opt-level 2, and before that its build was shared with the first cell's.

## Consequences

- **What a cell can read at compile time.** Only its own source, the toolchain and the prelude. `include_str!("/Users/…")` fails at the lexical check, and, past it, with rustc's "Operation not permitted". `option_env!` of any variable gives `None`.
- **Cell crate layout.** The generated `Cargo.toml` is gone; a cell's folder holds `src/lib.rs` and, once built, `cell.wasm`. Old `cell.cwasm` files are never read (their names are of the old format) and can be deleted.
- **Linux builds fail until ADR-0040.** Rust cells there fail to build, with an error naming ADR-0040, until package 17 lands. That is the owner's rule that a missing sandbox is an error. It is an interim state, not the end state.
- **Setup's warm step** builds the prelude (stage 1) instead of a first cell, so it needs no sandbox launcher.
- **Hardening, later:** confine stage 1 too (network only in the separate fetch; writes to the target directory and the cargo lock files), once the Windows MSVC question is answered. Move the sandbox code into its own crate (§3).
- **Rejected cells.** Cells that used `include_str!`, `env!`, `#[path]` or `extern` now fail, at their line. None of the built-in templates has a Rust cell.

## Action Items

1. [x] Stages 1 and 2 (`cruncha-kernel-rs` `build.rs`), the cell cache as `.wasm` (`cells.rs`), `CELL_FORMAT` `rust-cell/3`.
   - *Follow-up 2026-11-29:* each build has its own folder (`cells/<hash>/.build-<unique>`) and renames its module over `cell.wasm` in one step, so sessions sharing a cache can't clash.
   - The prelude's build is setup: the first Rust job of a session does it before the cell, outside its timeout, shown as "Preparing Rust cells…" and logged.
   - The guest no longer embeds `cruncha-units`' palette catalog, which it doesn't compile.
2. [x] `cruncha_kernel_py::sandbox::Rules` (SBPL; Windows grants and launcher, `cfg`-gated), the app's `--build-sandbox`.
3. [x] The lexical check (`scan::refused`).
4. [x] Tests: the review's probe (`tests/build_sandbox.rs`), the sandbox past the lexical check, ordinary cells; warm and cold timings from `rs_bench`.
5. [x] Windows: run the tests on CI's `windows` job with a real toolchain. The job sets one up with `examples/setup_rust.rs` and passes it to the tests as `CRUNCHA_TEST_RUST_BASE`. **Done 2026-11-29** (CI run 46309134272, `windows` job green: every build-sandbox and Rust-cell test). What it took:
   - **Error 203** (`ERROR_ENVVAR_NOT_FOUND`) from `CreateProcessW`: an AppContainer process's block must carry the profile variables, from which Windows places the container's own folders. The launcher now keeps its own environment and gives the build an explicit, sorted Unicode block of only `windows::BUILD_ENVIRONMENT`. That is the minimum on Windows: `SystemRoot`, `windir`, `SystemDrive`, `PATH` (System32), `TEMP`/`TMP`/`TMPDIR` (the build's `tmp/`), and `USERPROFILE`, `LOCALAPPDATA`, `APPDATA`. The last three name the user's profile folder, not its contents; Windows points `TEMP`/`LOCALAPPDATA` at the container's `…\Packages\io.github.acmeanvil.cruncha.build\AC` for the build.
   - **"rust-lld.exe: permission denied"**: LLVM's tools expand their own path with `GetLongPathNameW` at start, which lists every folder above it. The build's container is now given list, attributes and traverse, on each folder above its trees only. These are not inherited, and are written with `SetFileSecurityW` so the profile folders aren't re-walked. It can see names there, not read files.
   - **`0x800703fa`** (`ERROR_KEY_DELETED`) when parallel builds created the container's profile at once: profiles are created one at a time per process with retries, and the launcher only derives the SID.
   - `link.exe` isn't needed (the wasm link is `wasm-component-ld` → `rust-lld`), and the process limit of 8 holds.
6. [x] Linux: the build sandbox (ADR-0040, package 17), at `Rules::command`'s Linux arm. *(2026-11-30: Landlock + seccomp; CI run 46507037559, every build-sandbox and Rust-cell test on ubuntu-24.04.)*
7. [ ] Later: confine stage 1; a `cruncha-sandbox` crate.
