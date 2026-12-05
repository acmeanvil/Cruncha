// SPDX-License-Identifier: GPL-3.0-or-later
//! Running a document's Python cells (ADR-0005): the worker processes and the run loop.
//!
//! Each open document has two workers: one **runs** cells, one only **scans** sources for the
//! names they define and read, so a commit never waits behind a long-running cell. Both start
//! on first use. The run loop takes the next due job from the [`Engine`], runs it, records the
//! outcome and reports fresh results, until nothing is due. A newer commit starts a newer
//! loop; the older one stops before its next job (the cell already running finishes, and its
//! outcome is memoized, so the newer loop reuses it when the inputs still match).
//!
//! Rust cells (ADR-0006) are jobs of the same loop: they compile and run in wasmtime
//! ([`cruncha_kernel_rs::cells::Cells`]) instead of the worker, and come back as the same
//! `RunResult`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cruncha_kernel_py::{Config, Error as KernelError, Interrupter, Kernel, env};
use cruncha_store::Cell;
use tokio::sync::Mutex as AsyncMutex;

use crate::engine::{CellResult, Engine, PyNames};

/// The packages Python cells get.
pub const LOCK: &str = include_str!("../../../python/requirements.lock");

/// The environment's label (`env-9a9710dddbc2+worker-3f0c…`): the lockfile Python ran with
/// (the environment's directory name) and the worker code that ran the cell
/// ([`worker_hash`]). It is part of every Python cell's input hash, so a change to either
/// stops old stored results being used as current ones (ADR-0032, ENG-7).
pub fn env_label(base: &Path, worker_dir: &Path) -> String {
    let env = env::env_dir(base, LOCK)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("{env}+worker-{}", worker_hash(worker_dir))
}

/// SHA-256 (first 12 hex digits) over the worker's Python sources as they are on disk: every
/// `.py` file of the `cruncha_worker` and `cruncha` packages under `worker_dir`, by path.
/// `missing` when there are none (the worker can't start then either).
pub fn worker_hash(worker_dir: &Path) -> String {
    use sha2::{Digest, Sha256};
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for pkg in ["cruncha_worker", "cruncha"] {
        let Ok(dir) = std::fs::read_dir(worker_dir.join(pkg)) else { continue };
        for entry in dir.flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|e| e == "py")
                && let Ok(bytes) = std::fs::read(&p)
            {
                files.push((format!("{pkg}/{}", entry.file_name().to_string_lossy()), bytes));
            }
        }
    }
    if files.is_empty() {
        return "missing".into();
    }
    files.sort();
    let mut h = Sha256::new();
    for (name, bytes) in &files {
        h.update((name.len() as u64).to_le_bytes());
        h.update(name.as_bytes());
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(bytes);
    }
    h.finalize()[..6].iter().map(|b| format!("{b:02x}")).collect()
}

/// Called with fresh results of the latest version.
pub type Notify = Arc<dyn Fn(HashMap<String, CellResult>) + Send + Sync>;

/// How long a cell has to stop after ■ Stop before its worker is killed (ADR-0038). Python
/// raises `KeyboardInterrupt` at the next bytecode, so a cell that can be interrupted ends
/// in well under a second (the review measured 0.8 s with cleanup); 3 s leaves room for
/// `finally` blocks and for a library call that checks for signals between chunks, and is
/// short enough that the user sees Stop work before reaching for Force Quit. It is the
/// kernel's own grace period for timeouts and shutdowns (`Config::kill_after`).
pub const STOP_GRACE: Duration = Duration::from_secs(3);

/// How long ↻ Restart and closing a document wait for the run loop to let go of a worker
/// after killing it. A killed worker's run ends at once (its pipe closes); what can hold the
/// loop longer is a Rust cell's build, which then finishes on its own, off the session lock.
pub const RELEASE_WAIT: Duration = Duration::from_secs(2);

/// What a cell killed by Stop shows (ADR-0038).
pub const KILLED_BY_STOP: &str = "the cell didn't respond to Stop within 3 s, so Python was restarted; values from other Python cells are recomputed when a cell needs them";
/// What a cell Stop, Restart or Close caught before it began shows.
pub const STOPPED_BEFORE_START: &str = "stopped before it started";
/// What a cell killed by Restart (or by closing its document) shows.
pub const KILLED_BY_RESTART: &str = "stopped by Restart; every Python value is recomputed";

/// One worker process and a way to kill it without its lock.
struct Worker {
    kernel: AsyncMutex<Option<Kernel>>,
    /// Kills the process in `kernel` while someone else holds that lock (Stop, Restart or
    /// Close during a run). Set while `kernel` holds a process that hasn't been reaped, and
    /// cleared under this lock before that process is dropped or reaped
    /// ([`Worker::release`], [`Python::ensure`]), so a kill never reaches a recycled process
    /// id.
    killer: Mutex<Option<Interrupter>>,
}

impl Worker {
    fn new() -> Worker {
        Worker { kernel: AsyncMutex::new(None), killer: Mutex::new(None) }
    }

    /// Take the kernel out of its slot (the caller shuts it down or drops it).
    fn release(&self, slot: &mut Option<Kernel>) -> Option<Kernel> {
        let mut killer = self.killer.lock().unwrap();
        *killer = None;
        slot.take()
    }

    /// Kill the process now, whoever holds the slot. Returns whether there was one.
    fn kill(&self) -> bool {
        match &*self.killer.lock().unwrap() {
            Some(i) => {
                i.kill();
                true
            }
            None => false,
        }
    }
}

/// How long SymPy may work on one symbolic result (ADR-0046 §3).
pub const SYMBOLIC_TIMEOUT: Duration = Duration::from_secs(10);

pub struct Python {
    base: PathBuf,
    worker_dir: PathBuf,
    runner: Worker,
    scanner: Worker,
    /// The run in progress in the runner: its number and its interrupter.
    current: Mutex<Option<(u64, Interrupter)>>,
    runs: AtomicU64,
    /// The run Stop, Restart or Close killed, and what its cell shows.
    killed: Mutex<Option<(u64, &'static str)>>,
    generation: AtomicU64,
    /// How many times Stop, Restart or Close was used (a job they caught before it began
    /// shows as stopped; one a newer loop replaced just runs there).
    stops: AtomicU64,
    /// A cell is interrupted after this long (none: never).
    pub timeout: Option<Duration>,
    /// Between ■ Stop's interrupt and the kill ([`STOP_GRACE`]).
    pub stop_grace: Duration,
    /// Rust cells, once Rust is set up.
    rust: Mutex<Option<Arc<cruncha_kernel_rs::cells::Cells>>>,
    /// When the workers were last used (a scan or a run), for stopping idle ones (ADR-0024).
    last_used: Mutex<std::time::Instant>,
    /// What a worker may use, enforced from outside it (ADR-0032 SBX-6).
    limits: Mutex<cruncha_kernel_py::limits::Limits>,
    /// This document's scratch folder (ADR-0032 PLAT-5): last, so it is removed after the
    /// workers above have been dropped.
    scratch: crate::scratch::Scratch,
}

impl Python {
    /// Python for one document. `base` holds the environments (see `cruncha_kernel_py::env`);
    /// `worker_dir` the `cruncha_worker` package.
    pub fn new(base: &Path, worker_dir: &Path) -> Arc<Python> {
        Arc::new(Python {
            base: base.to_owned(),
            worker_dir: worker_dir.to_owned(),
            runner: Worker::new(),
            scanner: Worker::new(),
            current: Mutex::new(None),
            runs: AtomicU64::new(0),
            killed: Mutex::new(None),
            generation: AtomicU64::new(0),
            stops: AtomicU64::new(0),
            timeout: None,
            stop_grace: STOP_GRACE,
            rust: Mutex::new(None),
            last_used: Mutex::new(std::time::Instant::now()),
            limits: Mutex::new(Default::default()),
            scratch: crate::scratch::Scratch::new(&std::env::temp_dir()),
        })
    }

    /// Run Rust cells with `cells` (Rust is set up).
    pub fn set_rust(&self, cells: Option<Arc<cruncha_kernel_rs::cells::Cells>>) {
        *self.rust.lock().unwrap() = cells;
    }

    pub fn rust(&self) -> Option<Arc<cruncha_kernel_rs::cells::Cells>> {
        self.rust.lock().unwrap().clone()
    }

    /// The limits workers started from now on get (tests lower them).
    #[cfg(test)]
    pub fn set_limits(&self, limits: cruncha_kernel_py::limits::Limits) {
        *self.limits.lock().unwrap() = limits;
    }

    /// Clear `slot` if its worker has ended on its own (a crash, or a limit's watchdog), saying
    /// why; it starts again on next use. Under the killer's lock, so no kill races the reaping.
    fn reap(worker: &Worker, slot: &mut Option<Kernel>) -> Option<String> {
        let mut killer = worker.killer.lock().unwrap();
        let k = slot.as_mut()?;
        if k.is_alive() {
            return None;
        }
        let why = k.limit_hit().unwrap_or_else(|| "it had ended".into());
        *killer = None;
        *slot = None;
        Some(why)
    }

    /// The interpreter, if the environment is set up.
    pub fn interpreter(&self) -> Option<PathBuf> {
        env::ready(&self.base, LOCK)
    }

    fn touch(&self) {
        *self.last_used.lock().unwrap() = std::time::Instant::now();
    }

    /// This document's scratch folder.
    #[cfg(test)]
    pub fn scratch_dir(&self) -> PathBuf {
        self.scratch.dir().to_owned()
    }

    /// Is a worker process running (a runner or a scanner)?
    #[cfg(test)]
    pub fn has_workers(&self) -> bool {
        let live = |w: &Worker| w.kernel.try_lock().map_or(true, |s| s.is_some());
        live(&self.runner) || live(&self.scanner)
    }

    /// Is a cell running in the worker now (not just shown as running while it starts)?
    #[cfg(test)]
    pub fn in_worker(&self) -> bool {
        self.current.lock().unwrap().is_some()
    }

    /// Stop the workers if they have been idle for `idle` and nothing is running (ADR-0024: a
    /// background tab's Python stops after 10 minutes). They start again on the next scan or
    /// run. Returns whether they were stopped; the caller tells the engine its values are gone.
    pub async fn sleep_if_idle(&self, idle: Duration) -> bool {
        if self.last_used.lock().unwrap().elapsed() < idle {
            return false;
        }
        // A run in progress holds the runner; a scan, the scanner. Never wait for either.
        let (Ok(mut runner), Ok(mut scanner)) = (self.runner.kernel.try_lock(), self.scanner.kernel.try_lock()) else {
            return false;
        };
        if runner.is_none() && scanner.is_none() {
            return false;
        }
        if let Some(k) = self.runner.release(&mut runner) {
            k.shutdown().await;
        }
        if let Some(k) = self.scanner.release(&mut scanner) {
            k.shutdown().await;
        }
        true
    }

    async fn ensure<'a>(
        &self,
        worker: &Worker,
        slot: &'a mut Option<Kernel>,
    ) -> Result<&'a mut Kernel, KernelError> {
        self.touch();
        if let Some(why) = Self::reap(worker, slot) {
            crate::applog::warn("python", format!("a Python worker had stopped ({why}); starting a new one"));
        }
        if slot.is_none() {
            let python = self
                .interpreter()
                .ok_or_else(|| KernelError::Start("Python isn't set up".into()))?;
            let mut config = Config::new(python, &self.worker_dir);
            config.limits = self.limits.lock().unwrap().clone();
            // ADR-0005, ADR-0030: on macOS and Windows the worker reads only its environment
            // and package, writes only its scratch directory, and has no network or
            // subprocesses. On Windows this program starts it in its AppContainer
            // (`--py-sandbox`, main.rs); without that it doesn't start at all.
            config.sandbox = Some(cruncha_kernel_py::sandbox::Sandbox {
                read: vec![self.base.clone(), self.worker_dir.clone()],
                scratch: self.scratch.dir().to_owned(),
                launcher: std::env::current_exe().ok().map(|program| cruncha_kernel_py::sandbox::Launcher {
                    program,
                    args: vec!["--py-sandbox".into()],
                }),
            });
            let k = Kernel::start(config).await?;
            *worker.killer.lock().unwrap() = Some(k.interrupter());
            *slot = Some(k);
        }
        Ok(slot.as_mut().expect("just started"))
    }

    /// `source` with these names renamed, by the worker (Python's tokenizer; ADR-0024).
    pub async fn rename(&self, source: &str, names: &std::collections::BTreeMap<String, String>) -> Result<String, String> {
        if self.interpreter().is_none() {
            return Err("renaming in a Python cell needs Python set up".into());
        }
        let mut slot = self.scanner.kernel.lock().await;
        let k = self.ensure(&self.scanner, &mut slot).await.map_err(|e| e.to_string())?;
        k.rename(source, names).await.map_err(|e| e.to_string())
    }

    /// A symbolic result (ADR-0046 §3), by the scanner's worker: it holds no cell's values, so
    /// a request SymPy can't finish in [`SYMBOLIC_TIMEOUT`] is killed and nothing else is lost.
    pub async fn symbolic(&self, expr: &serde_json::Value) -> Result<serde_json::Value, String> {
        if self.interpreter().is_none() {
            return Err("SymPy needs Python set up".into());
        }
        self.touch();
        let mut slot = self.scanner.kernel.lock().await;
        let k = self.ensure(&self.scanner, &mut slot).await.map_err(|e| e.to_string())?;
        match k.symbolic(expr, SYMBOLIC_TIMEOUT).await {
            Ok(h) => Ok(h),
            Err(e) => {
                drop(self.scanner.release(&mut slot));
                Err(match e {
                    KernelError::Killed => format!("SymPy took longer than {} s and was stopped", SYMBOLIC_TIMEOUT.as_secs()),
                    other => other.to_string(),
                })
            }
        }
    }

    /// Scan these sources (empty when Python isn't set up).
    pub async fn scan(&self, sources: &[&str]) -> Vec<(String, PyNames)> {
        if sources.is_empty() || self.interpreter().is_none() {
            return Vec::new();
        }
        let mut slot = self.scanner.kernel.lock().await;
        let mut out = Vec::new();
        for s in sources {
            let k = match self.ensure(&self.scanner, &mut slot).await {
                Ok(k) => k,
                Err(e) => {
                    crate::applog::warn("python", format!("Python scan unavailable: {e}"));
                    return out;
                }
            };
            match k.scan(s).await {
                Ok(r) => out.push((
                    (*s).to_owned(),
                    PyNames {
                        defines: r.defines,
                        reads: r.reads,
                        warnings: r.warnings,
                        syntax_error: r.error,
                    },
                )),
                Err(e) => {
                    crate::applog::warn("python", format!("Python scan failed: {e}"));
                    drop(self.scanner.release(&mut slot));
                }
            }
        }
        out
    }

    /// ■ Stop: end the run loop and interrupt the running cell. A Python cell that hasn't
    /// stopped after [`Python::stop_grace`] has its worker killed (ADR-0038): it ignored the
    /// interrupt, or it is inside a call that never checks for one. A Rust cell traps at its
    /// next epoch check.
    pub fn stop(self: &Arc<Self>) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        self.generation.fetch_add(1, Ordering::SeqCst);
        if let Some(r) = self.rust() {
            r.stop();
        }
        let Some((run, interrupter)) = self.current.lock().unwrap().clone() else { return };
        interrupter.interrupt();
        let py = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(py.stop_grace).await;
            if py.kill_run(Some(run), KILLED_BY_STOP) {
                crate::applog::warn("python", format!("a cell didn't respond to Stop within {:?}: its worker was killed", py.stop_grace));
            }
        });
    }

    /// Kill the runner's process if run `run` is still the one in progress (`None`: whatever
    /// runs, or the idle worker), recording why for the cell. Returns whether it killed.
    fn kill_run(&self, run: Option<u64>, why: &'static str) -> bool {
        let current = self.current.lock().unwrap();
        if let Some(r) = run
            && current.as_ref().is_none_or(|(now, _)| *now != r)
        {
            return false;
        }
        if let Some((n, _)) = &*current {
            *self.killed.lock().unwrap() = Some((*n, why));
        }
        self.runner.kill()
    }

    /// Start a run loop over `cells` (the latest version), replacing any older one.
    pub fn start(
        self: &Arc<Self>,
        engine: Arc<Mutex<Engine>>,
        cells: Arc<Vec<Cell>>,
        notify: Notify,
    ) {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let py = self.clone();
        tokio::spawn(async move { py.run_loop(generation, engine, cells, notify).await });
    }

    async fn run_loop(
        &self,
        generation: u64,
        engine: Arc<Mutex<Engine>>,
        cells: Arc<Vec<Cell>>,
        notify: Notify,
    ) {
        let current = || self.generation.load(Ordering::SeqCst) == generation;
        loop {
            let mut slot = self.runner.kernel.lock().await;
            // Read before the generation check: Stop bumps the generation before it stops
            // Rust cells, so a Stop after the check is seen by `run_since` (ADR-0038).
            let rust_since = self.rust().map(|r| r.stops());
            if !current() {
                return;
            }
            let stops = self.stops.load(Ordering::SeqCst);
            // A worker that ended between runs (a limit's watchdog, a crash) took its values
            // with it: planned as such, so the cells that need them run first.
            if let Some(why) = Self::reap(&self.runner, &mut slot) {
                crate::applog::warn("python", format!("the Python worker had stopped between runs: {why}"));
                engine.lock().unwrap().python_lost();
            }
            // Refilling: a cell due to run whose Python inputs the worker doesn't hold from
            // the runs the document shows makes those cells run first (ADR-0032, ENG-2).
            let run = engine.lock().unwrap().evaluate_refilling(&cells);
            // Symbolic answers first (ADR-0046 §3): they need no cell's values, only SymPy.
            if let Some(sj) = run.sym_jobs.first().cloned() {
                drop(slot);
                let started = std::time::Instant::now();
                let answer = {
                    let _op = crate::applog::Op::new("python", "work out a symbolic result");
                    self.symbolic(&serde_json::json!(sj.request.tree)).await
                };
                if let Err(e) = &answer {
                    crate::applog::warn("python", format!("a symbolic result failed: {}", e.len()));
                }
                let results = {
                    let mut e = engine.lock().unwrap();
                    e.record_symbolic(&sj, answer, started.elapsed().as_millis() as u64);
                    e.run(&cells)
                };
                notify(results);
                if !current() {
                    return;
                }
                continue;
            }
            let Some(job) = run.jobs.into_iter().next() else {
                notify(run.results);
                return;
            };
            self.touch();
            // A Python cell whose worker is about to start shows as starting, not as running
            // (a start can take seconds: the sandbox, the interpreter, the first imports).
            let starting = job.kind == cruncha_store::CellKind::Python && slot.is_none();
            let results = {
                let mut e = engine.lock().unwrap();
                e.set_running(Some(&job));
                e.set_starting(starting);
                e.run(&cells)
            };
            notify(results);
            if job.kind == cruncha_store::CellKind::Rust {
                let outcome = match self.rust() {
                    Some(rust) => {
                        // The prelude's build is setup (ADR-0037): a minute or two after an
                        // update, before the cell's own build and run, and shown as such.
                        let prepared = if rust.prelude_checked() {
                            Ok(())
                        } else {
                            let results = {
                                let mut e = engine.lock().unwrap();
                                e.set_preparing(true);
                                e.run(&cells)
                            };
                            notify(results);
                            let r = {
                                let _op = crate::applog::Op::new("rust", "prepare Rust cells (the prelude)");
                                rust.prelude().await
                            };
                            if let Err(e) = &r {
                                crate::applog::error("rust", format!("the Rust prelude didn't build: {e}"));
                            }
                            engine.lock().unwrap().set_preparing(false);
                            r
                        };
                        match prepared {
                            Ok(()) => {
                                let since = rust_since.unwrap_or_else(|| rust.stops());
                                Ok(rust_result(rust.run_since(&rust_request(&job.request), self.timeout, since).await))
                            }
                            Err(e) => Err(format!("Rust cells couldn't be prepared: {e}")),
                        }
                    }
                    None => Err("Rust isn't set up".to_string()),
                };
                let results = {
                    let mut e = engine.lock().unwrap();
                    e.record(&job, outcome);
                    e.run(&cells)
                };
                notify(results);
                if !current() {
                    return;
                }
                continue;
            }
            let ensured = self.ensure(&self.runner, &mut slot).await;
            if starting {
                engine.lock().unwrap().set_starting(false);
                if ensured.is_ok() && current() {
                    let results = engine.lock().unwrap().run(&cells);
                    notify(results);
                }
            }
            let (outcome, killed) = match ensured {
                Ok(k) => {
                    // Begun under `current`'s lock after checking the generation: Stop,
                    // Restart and Close bump it before they look, so either they see this
                    // run (and can kill it) or it sees them (and doesn't start).
                    let begun = {
                        let mut now = self.current.lock().unwrap();
                        current().then(|| {
                            let run = self.runs.fetch_add(1, Ordering::SeqCst) + 1;
                            *now = Some((run, k.interrupter()));
                            run
                        })
                    };
                    let Some(run) = begun else {
                        // Stopped (or replaced by a newer loop) before it began: it didn't run.
                        let results = {
                            let mut e = engine.lock().unwrap();
                            e.set_running(None);
                            if self.stops.load(Ordering::SeqCst) != stops {
                                e.record(&job, Ok(stopped(STOPPED_BEFORE_START)));
                            }
                            e.run(&cells)
                        };
                        notify(results);
                        return;
                    };
                    let outcome = k.run(&job.request, self.timeout).await;
                    *self.current.lock().unwrap() = None;
                    let killed = self.killed.lock().unwrap().take().filter(|(n, _)| *n == run).map(|(_, why)| why);
                    (outcome, killed)
                }
                Err(e) => (Err(e), None),
            };
            let outcome = match (outcome, killed) {
                // Killed by Stop, Restart or Close: the worker is gone and holds nothing; the
                // cell shows why (ADR-0038). What other cells show stays.
                (Err(e), Some(why)) if !matches!(e, KernelError::Worker(_)) => {
                    drop(self.runner.release(&mut slot));
                    engine.lock().unwrap().python_lost();
                    Ok(stopped(why))
                }
                (r, _) => r.map_err(|e| {
                    if !matches!(e, KernelError::Worker(_)) {
                        // The worker is gone, and the values it held with it.
                        drop(self.runner.release(&mut slot));
                        engine.lock().unwrap().python_restarted();
                    }
                    e.to_string()
                }),
            };
            let results = {
                let mut e = engine.lock().unwrap();
                e.record(&job, outcome);
                e.run(&cells)
            };
            // Report even when stopped or replaced: results carry their document version, so
            // the window ignores them if a newer version's results have arrived.
            notify(results);
            if !current() {
                return;
            }
        }
    }

    /// End a worker without waiting on its cell: politely when it is idle; killed when it is
    /// busy (a running cell holds its lock), then taken once the run loop lets go, waiting at
    /// most [`RELEASE_WAIT`]. Returns whether it was taken (otherwise the loop drops it when
    /// it ends).
    async fn end(&self, worker: &Worker, why: &'static str) -> bool {
        if let Ok(mut slot) = worker.kernel.try_lock() {
            if let Some(k) = worker.release(&mut slot) {
                k.shutdown().await;
            }
            return true;
        }
        if std::ptr::eq(worker, &self.runner) {
            self.kill_run(None, why);
        } else {
            worker.kill();
        }
        match tokio::time::timeout(RELEASE_WAIT, worker.kernel.lock()).await {
            Ok(mut slot) => {
                if let Some(k) = worker.release(&mut slot) {
                    k.shutdown().await;
                }
                true
            }
            Err(_) => {
                crate::applog::warn("python", format!("the run loop didn't let go of the worker within {RELEASE_WAIT:?}; it ends when the loop does"));
                false
            }
        }
    }

    /// ↻ Restart: a fresh worker, every Python value recomputed. A running cell is killed at
    /// once (the user asked for a new worker); nothing waits on it (ADR-0038).
    pub async fn restart(&self, engine: &Mutex<Engine>) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        self.generation.fetch_add(1, Ordering::SeqCst);
        if let Some(r) = self.rust() {
            r.stop();
        }
        self.end(&self.runner, KILLED_BY_RESTART).await;
        engine.lock().unwrap().python_restarted();
    }

    /// The document is closing: end both workers, a running cell killed at once.
    pub async fn shutdown(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        self.generation.fetch_add(1, Ordering::SeqCst);
        if let Some(r) = self.rust() {
            r.stop();
        }
        self.end(&self.runner, KILLED_BY_RESTART).await;
        self.end(&self.scanner, KILLED_BY_RESTART).await;
    }
}

/// The outcome of a cell whose worker was killed (ADR-0038): stopped, with why.
fn stopped(why: &str) -> cruncha_kernel_py::RunResult {
    use cruncha_kernel_py::{PyError, RunResult, Status};
    RunResult {
        status: Status::Interrupted,
        defines: vec![],
        stdout: String::new(),
        stderr: String::new(),
        outputs: vec![],
        error: Some(PyError { kind: "Stopped".into(), message: why.to_owned(), line: None, traceback: String::new() }),
        ms: 0.0,
    }
}

/// A Rust job's request (its inputs are all `Plain` values).
fn rust_request(r: &cruncha_kernel_py::RunRequest) -> cruncha_kernel_rs::cells::Request {
    cruncha_kernel_rs::cells::Request {
        cell: r.cell.clone(),
        source: r.source.clone(),
        defines: r.defines.clone(),
        inputs: r.inputs.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
    }
}

/// A Rust cell's outcome as a run result (the shape the engine records for code cells).
fn rust_result(mut o: cruncha_kernel_rs::cells::Outcome) -> cruncha_kernel_py::RunResult {
    use cruncha_kernel_py::{Defined, PyError, RunResult, Status, limits};
    // The same caps as a Python cell's (ADR-0032 SBX-6).
    limits::cut(&mut o.stdout, limits::MAX_STREAM, "stdout");
    limits::cut(&mut o.stderr, limits::MAX_STREAM, "stderr");
    RunResult {
        status: if o.ok {
            Status::Done
        } else if o.interrupted {
            Status::Interrupted
        } else {
            Status::Error
        },
        defines: o
            .defines
            .into_iter()
            .map(|(name, summary, plain)| Defined { name, summary, plain })
            .collect(),
        stdout: o.stdout,
        stderr: o.stderr,
        outputs: vec![],
        error: o.error.map(|e| PyError { kind: e.kind, message: e.message, line: e.line, traceback: e.detail }),
        ms: o.compile_ms + o.run_ms,
    }
}
