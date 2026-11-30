// SPDX-License-Identifier: GPL-3.0-or-later
//! Rust cells (ADR-0006; spike S5): a cell is a small crate built with Cruncha's own Rust
//! toolchain for `wasm32-wasip2`, and run as a WebAssembly component in wasmtime with an
//! empty WASI context: no files, no network, no environment. The clocks and random numbers are
//! wasmtime's defaults (the host's wall clock; a cell can read the time), except the monotonic
//! clock, whose sleeps ■ Stop ends (ADR-0038).
//!
//! - [`Toolchain`] finds the toolchain (rustup home under the app's data, with the
//!   `wasm32-wasip2` target); [`build::Builder`] builds the prelude once into a shared target
//!   directory and each cell with one confined `rustc` (ADR-0037: the build is sandboxed like
//!   the run).
//! - [`Runtime`] compiles components (Cranelift) and instantiates them; [`Cell`] calls the
//!   `cell` world's exports (`wit/cell.wit`).

pub mod build;
pub mod cells;
pub mod env;
pub mod rename;
pub mod scan;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use wasmtime::component::{Component, Linker, ResourceTable};
use wasmtime::{Config, Engine, Result, Store};
use wasmtime_wasi::p2::pipe::MemoryOutputPipe;

/// Windows: start a console program (cargo, rustup-init, curl) without a console window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `cmd` without a console window on Windows; nothing elsewhere.
pub(crate) fn no_window(cmd: &mut tokio::process::Command) -> &mut tokio::process::Command {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

mod bindings {
    wasmtime::component::bindgen!({ world: "cell", path: "wit" });
}
use bindings::Cell as CellWorld;

/// The most linear memory a cell may have, in bytes, enforced by the runtime (outside the
/// cell): a cell that allocates without bound fails at this, not when the app's process runs
/// out (ADR-0032 SBX-6, its Rust sibling).
pub const CELL_MEMORY: usize = 2 << 30;

/// Holds a cell's memory and tables to their limits and remembers whether it hit one.
struct CellLimits {
    memory: usize,
    hit: bool,
}

impl wasmtime::ResourceLimiter for CellLimits {
    fn memory_growing(&mut self, _current: usize, desired: usize, maximum: Option<usize>) -> Result<bool> {
        let ok = desired <= self.memory && maximum.is_none_or(|m| desired <= m);
        self.hit |= !ok;
        Ok(ok)
    }

    fn table_growing(&mut self, _current: usize, desired: usize, maximum: Option<usize>) -> Result<bool> {
        let ok = desired <= 1_000_000 && maximum.is_none_or(|m| desired <= m);
        self.hit |= !ok;
        Ok(ok)
    }
}

/// The guest crates' sources, built into the binary so an installed app needs no source tree:
/// the prelude and the `cruncha-units` it uses (paths relative to the guest directory). Only
/// what the guest compiles: not `cruncha-units`' Units-palette catalog or its tests, so edits
/// there don't make a new prelude, whose first build takes a minute or two (ADR-0037).
const GUEST: &[(&str, &str)] = &[
    ("cruncha-prelude/Cargo.toml", include_str!("../guest/cruncha-prelude/Cargo.toml")),
    ("cruncha-prelude/Cargo.lock", include_str!("../guest/cruncha-prelude/Cargo.lock")),
    ("cruncha-prelude/src/lib.rs", include_str!("../guest/cruncha-prelude/src/lib.rs")),
    ("wit/cell.wit", include_str!("../wit/cell.wit")),
    ("cruncha-units/Cargo.toml", include_str!("../../cruncha-units/Cargo.toml")),
    ("cruncha-units/LICENSE-HURMET", include_str!("../../cruncha-units/LICENSE-HURMET")),
    ("cruncha-units/src/lib.rs", include_str!("../../cruncha-units/src/lib.rs")),
    ("cruncha-units/src/jsmath.rs", include_str!("../../cruncha-units/src/jsmath.rs")),
    ("cruncha-units/src/jsnum.rs", include_str!("../../cruncha-units/src/jsnum.rs")),
    ("cruncha-units/src/rational.rs", include_str!("../../cruncha-units/src/rational.rs")),
    ("cruncha-units/src/table.rs", include_str!("../../cruncha-units/src/table.rs")),
    ("cruncha-units/src/units.rs", include_str!("../../cruncha-units/src/units.rs")),
];

/// The version the guest copy of `cruncha-units` states: fixed, so the embedded `Cargo.lock`
/// (built `--locked`, ADR-0037) doesn't change with the app's version.
const GUEST_UNITS_VERSION: &str = "0.0.1";

/// A guest file as written out: the prelude finds `cruncha-units` and the cell world beside it, and
/// `cruncha-units` states what it otherwise inherits from this repository's workspace.
fn guest_text(path: &str, text: &'static str) -> std::borrow::Cow<'static, str> {
    match path {
        "cruncha-prelude/Cargo.toml" => text.replace("path = \"../../../cruncha-units\"", "path = \"../cruncha-units\"").into(),
        "cruncha-units/Cargo.toml" => text
            .replace("version.workspace = true", &format!("version = \"{GUEST_UNITS_VERSION}\""))
            .replace("edition.workspace = true", "edition = \"2024\"")
            .replace("license.workspace = true", concat!("license = \"", env!("CARGO_PKG_LICENSE"), "\""))
            .into(),
        "cruncha-prelude/src/lib.rs" => text.replace("path: \"../../wit\"", "path: \"../wit\"").into(),
        "cruncha-units/src/lib.rs" => text.replace("pub mod catalog;\n", "").into(),
        _ => text.into(),
    }
}

/// The prelude's identity: a hash of the guest sources as written (part of each cell's build
/// key, so a new prelude never reuses a cell built against the old one, and of
/// [`cells::Cells::env_label`], so a stored result computed with the old one isn't current).
pub fn prelude_id() -> String {
    prelude_id_of(GUEST)
}

/// The embedded guest files (tests).
#[cfg(test)]
pub(crate) fn guest_files() -> &'static [(&'static str, &'static str)] {
    GUEST
}

/// [`prelude_id`] over these guest files (tests change one byte of one).
pub fn prelude_id_of(files: &[(&str, &'static str)]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for (path, text) in files {
        let t = guest_text(path, text);
        h.update((path.len() as u64).to_le_bytes());
        h.update(path);
        h.update((t.len() as u64).to_le_bytes());
        h.update(t.as_bytes());
    }
    h.finalize()[..6].iter().map(|b| format!("{b:02x}")).collect()
}

/// The prelude crate each cell depends on, written under `work` (`<work>/guest-<hash>/`, named
/// by its contents, so a new app version writes a new one) the first time it's needed.
pub fn prelude_dir(work: &Path) -> std::io::Result<PathBuf> {
    let hash = prelude_id();
    let dir = work.join(format!("guest-{hash}"));
    if !dir.join("cruncha-prelude/Cargo.toml").is_file() {
        // Written aside and renamed into place, so a half-written copy is never used.
        // A name of its own per writer: two sessions in one process may write it at once.
        let tmp = work.join(format!(".guest-{hash}-{}", cells::unique()));
        let _ = std::fs::remove_dir_all(&tmp);
        for (path, text) in GUEST {
            let f = tmp.join(path);
            std::fs::create_dir_all(f.parent().expect("a guest file is in a directory"))?;
            std::fs::write(&f, guest_text(path, text).as_bytes())?;
        }
        if std::fs::rename(&tmp, &dir).is_err() {
            let _ = std::fs::remove_dir_all(&tmp);
            if !dir.join("cruncha-prelude/Cargo.toml").is_file() {
                return Err(std::io::Error::other(format!("couldn't write {}", dir.display())));
            }
        }
    }
    Ok(dir.join("cruncha-prelude"))
}

/// Cruncha's Rust toolchain: a rustup home with `wasm32-wasip2`.
#[derive(Debug, Clone)]
pub struct Toolchain {
    pub rustup_home: PathBuf,
    pub cargo_home: PathBuf,
}

impl Toolchain {
    /// `<base>/rustup` and `<base>/cargo`, if the cargo there exists.
    pub fn at(base: &Path) -> Option<Toolchain> {
        let t = Toolchain { rustup_home: base.join("rustup"), cargo_home: base.join("cargo") };
        t.cargo().exists().then_some(t)
    }

    /// The default place, `<app data>/rust`: the app's data directory as Tauri's
    /// `app_data_dir()` has it (`~/Library/Application Support/<id>` on macOS,
    /// `%APPDATA%\<id>` on Windows, `$XDG_DATA_HOME/<id>` or `~/.local/share/<id>` elsewhere).
    /// For tests and tools; the app asks Tauri.
    pub fn default_base() -> Option<PathBuf> {
        let var = |k| std::env::var_os(k).map(PathBuf::from).filter(|p: &PathBuf| p.is_absolute());
        let home = || var("HOME").or_else(|| if cfg!(windows) { var("USERPROFILE") } else { None });
        let data = if cfg!(target_os = "macos") {
            home()?.join("Library/Application Support")
        } else if cfg!(windows) {
            var("APPDATA")?
        } else {
            var("XDG_DATA_HOME").or_else(|| Some(home()?.join(".local/share")))?
        };
        Some(data.join("io.github.acmeanvil.cruncha").join("rust"))
    }

    pub fn cargo(&self) -> PathBuf {
        self.cargo_home.join("bin").join(if cfg!(windows) { "cargo.exe" } else { "cargo" })
    }

    /// The toolchain itself (`<rustup home>/toolchains/<version>-<host>`, the one with the cell
    /// target): its `bin/cargo` and `bin/rustc` are run directly, without rustup's proxies.
    pub fn toolchain_dir(&self) -> std::result::Result<PathBuf, String> {
        let dirs = std::fs::read_dir(self.rustup_home.join("toolchains")).map_err(|e| format!("the Rust toolchain: {e}"))?;
        let mut found: Vec<PathBuf> =
            dirs.flatten().map(|e| e.path()).filter(|p| p.join("lib/rustlib").join(env::TARGET).is_dir()).collect();
        found.sort();
        found.pop().ok_or_else(|| format!("no Rust toolchain with {} under {}", env::TARGET, self.rustup_home.display()))
    }
}

/// Write a cell crate's source: `source` is `lib.rs` after the prelude import. Build it with
/// [`build::Builder::compile`].
pub fn write_cell(dir: &Path, source: &str) -> Result<()> {
    std::fs::create_dir_all(dir.join("src"))?;
    std::fs::write(dir.join("src/lib.rs"), format!("use cruncha_prelude::*;\n\n{source}\n"))?;
    Ok(())
}

struct State {
    ctx: WasiCtx,
    table: ResourceTable,
    /// Changes when the runtime is stopped ([`Runtime::stop`]): wakes a sleeping cell.
    stop: tokio::sync::watch::Receiver<u64>,
    /// When the cell's monotonic clock reads 0 ([`Mono`]).
    start: Instant,
    limits: CellLimits,
}

/// The cell's monotonic clock: nanoseconds since its instance was made.
struct Mono(Instant);

impl wasmtime_wasi::HostMonotonicClock for Mono {
    fn resolution(&self) -> u64 {
        1
    }
    fn now(&self) -> u64 {
        self.0.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64
    }
}

/// A cell's sleep (`wasi:clocks/monotonic-clock` subscriptions), which ■ Stop ends early
/// (ADR-0038): a host call doesn't reach an epoch check, so WASI's own sleep would hold a
/// stopped cell until it ran out. Woken, the cell traps at its next check.
struct Sleep {
    until: Option<tokio::time::Instant>,
    stop: tokio::sync::watch::Receiver<u64>,
}

impl wasmtime_wasi::p2::Pollable for Sleep {
    fn ready<'a, 'b>(&'a mut self) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'b>>
    where
        'a: 'b,
        Self: 'b,
    {
        Box::pin(async move {
            let sleep = async {
                match self.until {
                    Some(t) => tokio::time::sleep_until(t).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                _ = sleep => {}
                _ = self.stop.changed() => {}
            }
        })
    }
}

fn subscribe_sleep(state: &mut State, until: Option<tokio::time::Instant>) -> Result<wasmtime::component::Resource<wasmtime_wasi::p2::DynPollable>> {
    let r = state.table.push(Sleep { until, stop: state.stop.clone() })?;
    wasmtime_wasi::p2::subscribe(&mut state.table, r)
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView { ctx: &mut self.ctx, table: &mut self.table }
    }
}

/// The WASI interface whose subscriptions [`Runtime`] replaces (wasmtime-wasi 51's version).
const MONOTONIC_CLOCK: &str = "wasi:clocks/monotonic-clock@0.2.12";

/// Compiles and instantiates cell components.
pub struct Runtime {
    pub(crate) engine: Engine,
    linker: Linker<State>,
    stop: tokio::sync::watch::Sender<u64>,
    /// A cell's memory limit ([`CELL_MEMORY`] unless set).
    memory: std::sync::atomic::AtomicUsize,
}

impl Runtime {
    pub fn new() -> Result<Runtime> {
        let mut config = Config::new();
        config.wasm_component_model(true);
        // Timeouts: a call gets a deadline in epochs, and a timer advances the epoch.
        config.epoch_interruption(true);
        let engine = Engine::new(&config)?;
        let mut linker = Linker::new(&engine);
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
        // A sleep ■ Stop can end (ADR-0038): the clock's subscriptions, replaced.
        linker.allow_shadowing(true);
        let mut clock = linker.instance(MONOTONIC_CLOCK)?;
        clock.func_wrap("subscribe-duration", |mut store: wasmtime::StoreContextMut<'_, State>, (ns,): (u64,)| {
            let until = tokio::time::Instant::now().checked_add(Duration::from_nanos(ns));
            Ok((subscribe_sleep(store.data_mut(), until)?,))
        })?;
        clock.func_wrap("subscribe-instant", |mut store: wasmtime::StoreContextMut<'_, State>, (when,): (u64,)| {
            let state = store.data_mut();
            let at = state.start.checked_add(Duration::from_nanos(when)).map(tokio::time::Instant::from_std);
            Ok((subscribe_sleep(state, at)?,))
        })?;
        linker.allow_shadowing(false);
        Ok(Runtime { engine, linker, stop: tokio::sync::watch::channel(0).0, memory: CELL_MEMORY.into() })
    }

    /// The most linear memory a cell instantiated from now on may have, in bytes.
    pub fn set_memory_limit(&self, bytes: usize) {
        self.memory.store(bytes, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn memory_limit(&self) -> usize {
        self.memory.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// ■ Stop (ADR-0038): every running cell traps at its next epoch check, and one asleep
    /// in a host call wakes first.
    pub fn stop(&self) {
        self.stop.send_modify(|n| *n += 1);
        self.engine.increment_epoch();
    }

    /// Compile a component to machine code (Cranelift). Machine code is only ever made here, in
    /// memory: none is loaded from disk (ADR-0037 §5).
    pub fn compile(&self, wasm: &Path) -> Result<Component> {
        Component::from_file(&self.engine, wasm)
    }

    /// A fresh instance with an empty WASI context: no files, environment or network; its
    /// stdout and stderr are kept (up to 1 MB each) for the cell's output.
    pub fn instantiate(&self, component: &Component) -> Result<Cell> {
        let stdout = MemoryOutputPipe::new(1 << 20);
        let stderr = MemoryOutputPipe::new(1 << 20);
        let start = Instant::now();
        let ctx = WasiCtx::builder().stdout(stdout.clone()).stderr(stderr.clone()).monotonic_clock(Mono(start)).build();
        let limits = CellLimits { memory: self.memory_limit(), hit: false };
        let mut store = Store::new(&self.engine, State { ctx, table: ResourceTable::new(), stop: self.stop.subscribe(), start, limits });
        store.limiter(|s| &mut s.limits);
        store.set_epoch_deadline(u64::MAX / 2);
        let bindings = CellWorld::instantiate(&mut store, component, &self.linker)?;
        Ok(Cell { store, bindings, engine: self.engine.clone(), stdout, stderr })
    }
}

/// An instance of a cell.
pub struct Cell {
    store: Store<State>,
    bindings: CellWorld,
    engine: Engine,
    stdout: MemoryOutputPipe,
    stderr: MemoryOutputPipe,
}

impl Cell {
    /// What the cell printed so far.
    pub fn stdout(&self) -> String {
        String::from_utf8_lossy(&self.stdout.contents()).into_owned()
    }

    pub fn stderr(&self) -> String {
        String::from_utf8_lossy(&self.stderr.contents()).into_owned()
    }

    /// Whether the cell asked for more memory (or table space) than its limit allows.
    pub fn hit_memory_limit(&self) -> bool {
        self.store.data().limits.hit
    }

    pub fn run(&mut self, inputs: &str) -> Result<std::result::Result<String, String>> {
        self.bindings.call_run(&mut self.store, inputs)
    }

    /// `run`, trapped if it takes longer than `timeout` (the instance is unusable after a trap).
    pub fn run_with_timeout(&mut self, inputs: &str, timeout: Duration) -> Result<std::result::Result<String, String>> {
        self.run_unless(inputs, timeout, &|| false)
    }

    /// [`Cell::run_with_timeout`], or an interrupt trap without running when `stopped` says
    /// so once the deadline is armed (ADR-0038): a Stop advances the epoch after it can be
    /// seen, so it either reaches the armed deadline or is seen here, never neither.
    pub fn run_unless(&mut self, inputs: &str, timeout: Duration, stopped: &dyn Fn() -> bool) -> Result<std::result::Result<String, String>> {
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.store.set_epoch_deadline(1);
        if stopped() {
            self.store.set_epoch_deadline(u64::MAX / 2);
            return Err(wasmtime::Trap::Interrupt.into());
        }
        let (engine, flag) = (self.engine.clone(), done.clone());
        let timer = std::thread::spawn(move || {
            let start = Instant::now();
            while !flag.load(std::sync::atomic::Ordering::Relaxed) {
                if start.elapsed() >= timeout {
                    engine.increment_epoch();
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let r = self.bindings.call_run(&mut self.store, inputs);
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = timer.join();
        self.store.set_epoch_deadline(u64::MAX / 2);
        r
    }

    pub fn scalar(&mut self, x: f64) -> Result<f64> {
        self.bindings.call_scalar(&mut self.store, x)
    }

    pub fn sum(&mut self, xs: &[f64]) -> Result<f64> {
        self.bindings.call_sum(&mut self.store, xs)
    }
}

#[cfg(test)]
mod guest_tests {
    use super::*;

    fn files(root: &Path, under: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(under).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n != "target") {
                    files(root, &p, out);
                }
            } else if p.extension().is_some_and(|x| x == "rs" || x == "toml" || x == "wit" || x == "lock") || p.ends_with("LICENSE-HURMET") {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }

    #[test]
    fn every_guest_source_is_embedded() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut on_disk = Vec::new();
        let prelude = Path::new(env!("CARGO_MANIFEST_DIR")).join("guest");
        files(&prelude, &prelude.join("cruncha-prelude"), &mut on_disk);
        let units = crates.join("cruncha-units");
        files(crates, &units.join("src"), &mut on_disk);
        // The palette's catalog isn't compiled into the guest (see GUEST).
        on_disk.retain(|p| p != "cruncha-units/src/catalog.rs");
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        files(here, &here.join("wit"), &mut on_disk);
        on_disk.push("cruncha-units/Cargo.toml".into());
        on_disk.push("cruncha-units/LICENSE-HURMET".into());
        on_disk.sort();
        let mut embedded: Vec<String> = GUEST.iter().map(|(p, _)| p.to_string()).collect();
        embedded.sort();
        assert_eq!(embedded, on_disk, "list new guest files in GUEST");
    }

    #[test]
    fn the_written_prelude_stands_alone() {
        let work = tempfile::tempdir().unwrap();
        let p = prelude_dir(work.path()).unwrap();
        assert_eq!(prelude_dir(work.path()).unwrap(), p, "written once, then reused");
        let prelude = std::fs::read_to_string(p.join("Cargo.toml")).unwrap();
        assert!(prelude.contains("cruncha-units = { path = \"../cruncha-units\" }"), "{prelude}");
        let lib = std::fs::read_to_string(p.join("src/lib.rs")).unwrap();
        assert!(lib.contains("path: \"../wit\"") && p.parent().unwrap().join("wit/cell.wit").is_file());
        let units = std::fs::read_to_string(p.parent().unwrap().join("cruncha-units/Cargo.toml")).unwrap();
        assert!(!units.contains(".workspace"), "{units}");
        assert!(units.contains("edition = \"2024\"") && units.contains("license = \"GPL-3.0-or-later\""), "{units}");
        // Nothing left over from writing it.
        assert_eq!(std::fs::read_dir(work.path()).unwrap().count(), 1);
    }
}
