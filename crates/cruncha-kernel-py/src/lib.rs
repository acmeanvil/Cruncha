// SPDX-License-Identifier: GPL-3.0-or-later
//! Cruncha's Python worker, from the app's side (ADR-0005, design 02 §3.3).
//!
//! A [`Kernel`] is one worker process (`python/cruncha_worker`) running a document's Python
//! cells. It answers one request at a time over its stdin and stdout ([`protocol`]). A cell
//! that runs too long, or that the user stops, is interrupted (the worker reports
//! `interrupted` and keeps its state); a worker that doesn't respond to that is killed. The
//! interrupt is SIGINT on Unix and an `interrupt` message on Windows ([`InterruptMode`]).
//!
//! Values cross as JSON in cruncha-eval's exchange form (`Plain`), kept opaque here as
//! [`serde_json::Value`] so this crate doesn't depend on the evaluator. Images come back as
//! binary blobs. [`env`] sets up the interpreter and packages.

pub mod env;
pub mod limits;
pub mod sandbox;
pub mod protocol;

use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::BufReader;
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The worker couldn't be started.
    Start(String),
    /// The worker died or broke the protocol; it must be restarted.
    Died(String),
    /// The worker answered with an error.
    Worker(String),
    /// A cell didn't stop after an interrupt and the worker was killed.
    Killed,
    /// The worker went past one of its [`limits::Limits`] (or sent more than an answer may
    /// hold) and was stopped; the message says which, for the cell.
    Limit(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Start(e) => write!(f, "couldn't start Python: {e}"),
            Error::Died(e) => write!(f, "the Python worker stopped: {e}"),
            Error::Worker(e) => write!(f, "{e}"),
            Error::Killed => write!(
                f,
                "the Python worker didn't respond to stop and was restarted"
            ),
            Error::Limit(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

/// How to start a worker.
#[derive(Debug, Clone)]
pub struct Config {
    /// The interpreter (see [`env::setup`]).
    pub python: PathBuf,
    /// The directory holding the `cruncha_worker` and `cruncha` packages (the repo's `python/`
    /// in development, bundled resources in a release).
    pub worker_dir: PathBuf,
    /// Grace period between an interrupt and a kill.
    pub kill_after: Duration,
    /// Run the worker in this sandbox (macOS, Windows, Linux; see [`sandbox`]; a system that
    /// can't provide it fails the start). `None`: unsandboxed, for tools and tests only.
    pub sandbox: Option<sandbox::Sandbox>,
    /// How a running cell is interrupted.
    pub interrupt: InterruptMode,
    /// What the worker may use, enforced from outside it (ADR-0032 SBX-6).
    pub limits: limits::Limits,
    /// Once an answer has begun, how long the rest of it may take ([`protocol::MESSAGE_DEADLINE`]).
    pub message_deadline: Duration,
}

/// How a running cell is interrupted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterruptMode {
    /// SIGINT to the worker (Unix).
    Signal,
    /// An `interrupt` message on the worker's stdin, which a reader thread in the worker turns
    /// into `KeyboardInterrupt` in the running cell (Windows has no signal to send another
    /// process; works everywhere).
    Message,
}

impl InterruptMode {
    /// This platform's mode.
    pub fn native() -> InterruptMode {
        if cfg!(unix) { InterruptMode::Signal } else { InterruptMode::Message }
    }

    fn arg(self) -> &'static str {
        match self {
            InterruptMode::Signal => "signal",
            InterruptMode::Message => "message",
        }
    }
}

impl Config {
    pub fn new(python: impl Into<PathBuf>, worker_dir: impl Into<PathBuf>) -> Config {
        Config {
            python: python.into(),
            worker_dir: worker_dir.into(),
            kill_after: Duration::from_secs(3),
            sandbox: None,
            interrupt: InterruptMode::native(),
            limits: limits::Limits::default(),
            message_deadline: protocol::MESSAGE_DEADLINE,
        }
    }
}

/// What the worker reports on start.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Hello {
    pub protocol: u32,
    pub python: String,
    pub executable: String,
    pub pid: u32,
}

/// An error in a cell (or in its source).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PyError {
    #[serde(rename = "type")]
    pub kind: String,
    pub message: String,
    /// 1-based line in the cell's source.
    pub line: Option<u32>,
    #[serde(default)]
    pub traceback: String,
}

/// What a cell defines and reads (the worker's `ast` scan), or its syntax error.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct Scan {
    #[serde(default)]
    pub defines: Vec<String>,
    #[serde(default)]
    pub reads: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub error: Option<PyError>,
}

/// Run one cell. Inputs from calc cells are sent as values; inputs defined by other Python
/// cells are already in the worker and are named in `python_inputs`, each with the `key` of
/// the run whose value the cell must get. The worker keeps every value it defines with the
/// request's `key`, and refuses a request (an [`Error::Worker`], never a cell result) whose
/// Python input it doesn't hold from that run (ADR-0032, ENG-1).
#[derive(Debug, Clone, Default, Serialize)]
pub struct RunRequest {
    pub cell: String,
    pub source: String,
    pub defines: Vec<String>,
    pub inputs: BTreeMap<String, Json>,
    /// Name → the key of the run that must have defined it.
    pub python_inputs: BTreeMap<String, String>,
    /// This run's key (the app's input hash): what the values it defines are kept with.
    pub key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Done,
    Error,
    Interrupted,
}

/// One name a cell defined: a summary for display and, when it converts, its calc value.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Defined {
    pub name: String,
    pub summary: String,
    pub plain: Json,
}

/// Rich output of a cell.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Output {
    Image {
        mime: String,
        data: Vec<u8>,
        width: u32,
        height: u32,
    },
    Table {
        columns: Vec<Json>,
        rows: Vec<Vec<Option<String>>>,
        total_rows: u64,
    },
    Text {
        text: String,
    },
    /// An interactive figure (ADR-0017): a JSON spec of an allowlisted MIME type, drawn by the
    /// app's sandboxed renderer. `ranges` holds each trace's data range; `static_image` is a
    /// PNG or SVG the cell supplied for reports.
    Figure {
        mime: String,
        spec: String,
        summary: String,
        ranges: Json,
        static_image: Option<(String, Vec<u8>)>,
    },
}

/// The figure formats the app can draw (ADR-0017). Anything else is dropped.
pub const FIGURE_MIMES: [&str; 2] = ["application/vnd.plotly.v1+json", "application/vnd.vegalite.v5+json"];

/// Largest figure spec accepted (the worker refuses bigger ones first).
pub const MAX_FIGURE_SPEC: usize = 8 << 20;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunResult {
    pub status: Status,
    pub defines: Vec<Defined>,
    pub stdout: String,
    pub stderr: String,
    pub outputs: Vec<Output>,
    pub error: Option<PyError>,
    pub ms: f64,
}

/// Interrupts a running cell from another task (the kernel itself is busy awaiting it).
#[derive(Debug, Clone)]
pub struct Interrupter {
    pid: u32,
    mode: InterruptMode,
    stdin: Arc<tokio::sync::Mutex<ChildStdin>>,
    runtime: tokio::runtime::Handle,
}

impl Interrupter {
    /// Interrupt the running cell: it raises `KeyboardInterrupt`.
    pub fn interrupt(&self) {
        match self.mode {
            InterruptMode::Signal => {
                #[cfg(unix)]
                // SAFETY: kill(2) with a pid we started; a stale pid only fails with ESRCH.
                unsafe {
                    libc::kill(self.pid as libc::pid_t, libc::SIGINT);
                }
            }
            InterruptMode::Message => {
                let stdin = self.stdin.clone();
                // A request writes its frames under the same lock, so this never splits one.
                self.runtime.spawn(async move {
                    let mut w = stdin.lock().await;
                    let _ = protocol::write_message(&mut *w, &json!({"op": "interrupt"}), &[]).await;
                });
            }
        }
    }

    /// Kill the worker outright (it is restarted on next use).
    pub fn kill(&self) {
        kill_pid(self.pid);
    }
}

#[cfg(unix)]
fn kill_pid(pid: u32) {
    // SAFETY: as above.
    unsafe {
        libc::kill(pid as libc::pid_t, libc::SIGKILL);
    }
}

#[cfg(windows)]
fn kill_pid(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    // SAFETY: a handle to a process we started, closed after use; a stale pid fails to open.
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !h.is_null() {
            TerminateProcess(h, 1);
            CloseHandle(h);
        }
    }
}

/// A running worker. Drop it before the tokio runtime it started on: on Windows that runtime's
/// blocking pool holds the worker's pending stderr read, so dropping the runtime first waits
/// for a worker that only dropping the kernel would stop.
pub struct Kernel {
    config: Config,
    child: Child,
    stdin: Arc<tokio::sync::Mutex<ChildStdin>>,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
    hello: Hello,
    /// The limits' watch over this worker (ADR-0032 SBX-6).
    watch: Arc<Watch>,
    /// This worker's own scratch folder, made empty at its start and removed when it ends
    /// (SBX-5): nothing one worker leaves there reaches the next.
    scratch: Option<PathBuf>,
}

/// What the limits' watchdog and the kernel share.
struct Watch {
    /// Whether a request is in flight (CPU then is the cell's, not leftover work).
    busy: std::sync::atomic::AtomicBool,
    /// Why the watchdog stopped the worker, for the cell.
    hit: std::sync::Mutex<Option<String>>,
    /// Whether the worker's process id is still ours to kill: cleared, under this lock, once
    /// it has been reaped or the kernel is dropped, so a kill never reaches a recycled pid.
    ours: std::sync::Mutex<bool>,
}

/// What every limit's message ends with.
const RESTARTED: &str = "Python was stopped; it starts again on the next run, and values from other Python cells are recomputed when needed";

/// Clears `busy` when a request ends, however it ends (an abandoned future included).
struct Busy<'a>(&'a std::sync::atomic::AtomicBool);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Sample the worker `pid` every `limits.every`; past a limit, record why and kill `kill`
/// (the worker, or on Windows its launcher, whose job takes the worker with it). Ends when the
/// process has gone or the kernel has.
async fn watchdog(watch: std::sync::Weak<Watch>, pid: u32, kill: u32, scratch: Option<PathBuf>, limits: limits::Limits) {
    use std::sync::atomic::Ordering;
    let mut tick = tokio::time::interval(limits.every);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_scratch = std::time::Instant::now();
    // The idle window: when it began and the CPU time then.
    let mut idle: Option<(std::time::Instant, Duration)> = None;
    let mut gone = 0;
    loop {
        tick.tick().await;
        let Some(w) = watch.upgrade() else { return };
        let Some(u) = limits::Usage::of(pid) else {
            // A process just started may not be readable for a moment; one that stays
            // unreadable has gone.
            gone += 1;
            if gone > 40 {
                return;
            }
            continue;
        };
        gone = 0;
        let mut why = None;
        if u.memory > limits.memory {
            why = Some(format!("the cell used more than {} of memory, so {RESTARTED}", limits::bytes(limits.memory)));
        }
        if w.busy.load(Ordering::SeqCst) {
            idle = None;
        } else {
            let (since, cpu) = *idle.get_or_insert((std::time::Instant::now(), u.cpu));
            let elapsed = since.elapsed();
            if elapsed >= limits.idle_window {
                let share = u.cpu.saturating_sub(cpu).as_secs_f64() / elapsed.as_secs_f64();
                if share > limits.idle_cpu && why.is_none() {
                    why = Some(format!(
                        "Python kept working after its cell had finished (something the cell left running used {:.0}% of a CPU), so {RESTARTED}",
                        share * 100.0
                    ));
                }
                idle = Some((std::time::Instant::now(), u.cpu));
            }
        }
        if why.is_none()
            && let Some(dir) = &scratch
            && last_scratch.elapsed() >= Duration::from_secs(1).max(limits.every)
        {
            last_scratch = std::time::Instant::now();
            let (dir, max) = (dir.clone(), limits.scratch_entries);
            if let Ok((bytes, entries)) = tokio::task::spawn_blocking(move || limits::scratch_usage(&dir, max)).await {
                if entries > limits.scratch_entries {
                    why = Some(format!("the cell made more than {} files in its scratch folder, so {RESTARTED}", limits.scratch_entries));
                } else if bytes > limits.scratch {
                    why = Some(format!("the cell's files took more than {} of disk, so {RESTARTED}", limits::bytes(limits.scratch)));
                }
            }
        }
        if let Some(why) = why {
            let ours = w.ours.lock().unwrap();
            if *ours {
                w.hit.lock().unwrap().get_or_insert(why);
                kill_pid(kill);
            }
            return;
        }
    }
}

/// The variables the worker gets, and no other (ADR-0032 SBX-4): the app's environment (API
/// keys among it) never reaches a cell. Everything it writes goes to `scratch`.
fn worker_environment(scratch: Option<&std::path::Path>) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    use std::ffi::OsString;
    let mut env: Vec<(OsString, OsString)> = vec![("MPLBACKEND".into(), "Agg".into()), ("PYTHONDONTWRITEBYTECODE".into(), "1".into())];
    // Windows: the system's own locations, which its libraries need, and the profile folders,
    // which starting a process in an AppContainer needs (ADR-0032 package 8's finding).
    #[cfg(windows)]
    {
        for name in ["SystemRoot", "windir", "SystemDrive", "LOCALAPPDATA", "APPDATA", "PROCESSOR_ARCHITECTURE", "NUMBER_OF_PROCESSORS"] {
            if let Some(v) = std::env::var_os(name) {
                env.push((name.into(), v));
            }
        }
        if let Some(root) = std::env::var_os("SystemRoot") {
            env.push(("PATH".into(), PathBuf::from(root).join("System32").into_os_string()));
        }
    }
    match scratch {
        Some(s) => {
            let s = s.as_os_str().to_owned();
            for name in ["HOME", "TMPDIR", "TEMP", "TMP", "USERPROFILE"] {
                if cfg!(windows) || !["TEMP", "TMP", "USERPROFILE"].contains(&name) {
                    env.push((name.into(), s.clone()));
                }
            }
            env.push(("MPLCONFIGDIR".into(), PathBuf::from(&s).join("matplotlib").into_os_string()));
        }
        // Unconfined (tests, tools): where the user's own temporary files go.
        None => {
            for name in ["HOME", "TMPDIR", "TEMP", "TMP", "USERPROFILE"] {
                if let Some(v) = std::env::var_os(name) {
                    env.push((name.into(), v));
                }
            }
        }
    }
    env
}

impl Drop for Kernel {
    fn drop(&mut self) {
        *self.watch.ours.lock().unwrap() = false;
        // Killed first (as `kill_on_drop` would), so the folder can go.
        let _ = self.child.start_kill();
        if let Some(d) = &self.scratch {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

impl Kernel {
    /// Start a worker and wait for its greeting.
    pub async fn start(mut config: Config) -> Result<Kernel> {
        // A folder of its own in the sandbox's scratch directory, empty, for this worker only.
        let scratch = match &mut config.sandbox {
            Some(sb) => {
                let dir = sb.scratch.join(format!("w{}-{}", std::process::id(), unique()));
                std::fs::create_dir_all(&dir).map_err(|e| Error::Start(format!("{}: {e}", dir.display())))?;
                sb.scratch = dir.clone();
                Some(dir)
            }
            None => None,
        };
        let r = Self::start_in(config, scratch.clone()).await;
        if r.is_err()
            && let Some(d) = &scratch
        {
            let _ = std::fs::remove_dir_all(d);
        }
        r
    }

    async fn start_in(config: Config, scratch: Option<PathBuf>) -> Result<Kernel> {
        let boot = "import sys; sys.path.insert(0, sys.argv[1]); from cruncha_worker.main import main; main()";
        #[cfg(windows)]
        if let Some(sb) = &config.sandbox {
            let (sb, py) = (sb.clone(), config.python.clone());
            tokio::task::spawn_blocking(move || sandbox::windows::prepare(&sb, &py))
                .await
                .map_err(|e| Error::Start(e.to_string()))?
                .map_err(Error::Start)?;
        }
        // A sandbox this system can't provide is an error, never an unconfined worker (ADR-0040);
        // `sandbox: None` is the caller's explicit choice (tools, tests).
        let mut cmd = match &config.sandbox {
            Some(sb) => sb.command(&config.python, &config.limits).map_err(Error::Start)?,
            None => Command::new(&config.python),
        };
        if let Some(s) = &scratch {
            cmd.current_dir(s);
        }
        // Nothing of the app's environment, only what the worker needs (SBX-4).
        cmd.env_clear().envs(worker_environment(scratch.as_deref()));
        // Limits the kernel enforces before the worker's first instruction (SBX-6): no file
        // larger than `file_size`, and no core dumps of its memory.
        #[cfg(unix)]
        {
            let file_size = config.limits.file_size as libc::rlim_t;
            // SAFETY: setrlimit is async-signal-safe, and nothing else runs in the child.
            unsafe {
                cmd.pre_exec(move || {
                    let set = |what, n: libc::rlim_t| {
                        let l = libc::rlimit { rlim_cur: n, rlim_max: n };
                        if libc::setrlimit(what, &l) != 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
                    };
                    set(libc::RLIMIT_FSIZE, file_size)?;
                    set(libc::RLIMIT_CORE, 0)
                });
            }
        }
        // -I: isolated (no PYTHON* variables, user site or current directory on the path);
        // -B: no bytecode written next to the worker's sources.
        cmd.args(["-I", "-B", "-c", boot])
            .arg(&config.worker_dir)
            .arg(config.interrupt.arg())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        env::no_window(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|e| Error::Start(format!("{}: {e}", config.python.display())))?;
        // The worker's own stderr (a crash before the protocol starts, or the Windows
        // launcher's reason): drained so it never blocks, its tail kept for start errors.
        let stderr_tail = Arc::new(std::sync::Mutex::new(String::new()));
        if let Some(mut err) = child.stderr.take() {
            let tail = stderr_tail.clone();
            tokio::spawn(async move {
                use tokio::io::AsyncReadExt;
                let mut buf = [0u8; 4096];
                while let Ok(n @ 1..) = err.read(&mut buf).await {
                    let mut t = tail.lock().unwrap();
                    t.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if t.len() > 4000 {
                        let cut = t.ceil_char_boundary(t.len() - 2000);
                        t.replace_range(..cut, "…");
                    }
                }
            });
        }
        let stdin = Arc::new(tokio::sync::Mutex::new(child.stdin.take().expect("piped stdin")));
        let stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
        let mut k = Kernel {
            config,
            child,
            stdin,
            stdout,
            next_id: 0,
            hello: Hello {
                protocol: 0,
                python: String::new(),
                executable: String::new(),
                pid: 0,
            },
            watch: Arc::new(Watch {
                busy: Default::default(),
                hit: Default::default(),
                ours: std::sync::Mutex::new(true),
            }),
            scratch: scratch.clone(),
        };
        let answer = tokio::time::timeout(Duration::from_secs(30), k.request(json!({"op": "hello"}), vec![])).await;
        let mut why = match answer {
            Ok(Ok((h, _))) => {
                k.hello = serde_json::from_value(h).map_err(|e| Error::Start(e.to_string()))?;
                // The worker's own process (on Windows inside its launcher's job) is sampled;
                // the process this kernel started is what is killed.
                let kill = k.child.id().unwrap_or(k.hello.pid);
                let pid = if cfg!(windows) { k.hello.pid } else { kill };
                tokio::spawn(watchdog(Arc::downgrade(&k.watch), pid, kill, scratch, k.config.limits.clone()));
                return Ok(k);
            }
            Ok(Err(e)) => e.to_string(),
            Err(_) => "the worker didn't answer within 30 s".to_owned(),
        };
        // Let a crashing worker finish exiting and its stderr arrive.
        *k.watch.ours.lock().unwrap() = false;
        if let Ok(Ok(status)) = tokio::time::timeout(Duration::from_secs(2), k.child.wait()).await {
            why.push_str(&format!(" ({status})"));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        let tail = stderr_tail.lock().unwrap().trim().to_owned();
        if !tail.is_empty() {
            why.push_str(&format!(": {tail}"));
        }
        Err(Error::Start(why))
    }

    pub fn hello(&self) -> &Hello {
        &self.hello
    }

    pub fn interrupter(&self) -> Interrupter {
        Interrupter {
            pid: self.child.id().unwrap_or(self.hello.pid),
            mode: self.config.interrupt,
            stdin: self.stdin.clone(),
            runtime: tokio::runtime::Handle::current(),
        }
    }

    /// Send a request and wait for its answer.
    pub async fn request(
        &mut self,
        mut header: Json,
        blobs: Vec<Vec<u8>>,
    ) -> Result<(Json, Vec<Vec<u8>>)> {
        self.next_id += 1;
        let id = self.next_id;
        header["id"] = id.into();
        // Each kind of answer has its caps (ADR-0032 SBX-6).
        let caps = match header["op"].as_str() {
            Some("run" | "echo") => protocol::Caps::RUN,
            _ => protocol::Caps::SMALL,
        };
        let watch = self.watch.clone();
        watch.busy.store(true, std::sync::atomic::Ordering::SeqCst);
        let _busy = Busy(&watch.busy);
        let written = {
            let mut w = self.stdin.lock().await;
            protocol::write_message(&mut *w, &header, &blobs).await
        };
        if let Err(e) = written {
            return Err(self.lost(Error::Died(e.to_string())));
        }
        loop {
            let read = protocol::read_message_within(&mut self.stdout, caps, self.config.message_deadline).await;
            let (h, blobs) = match read {
                Ok(m) => m,
                Err(protocol::ReadError::Io(e)) => return Err(self.lost(Error::Died(e.to_string()))),
                // The channel can't be trusted past this: the worker is stopped.
                Err(e @ protocol::ReadError::TooLarge(_)) => return Err(self.lost(Error::Limit(format!("{e}, so {RESTARTED}")))),
                Err(e @ protocol::ReadError::Stalled(_)) => return Err(self.lost(Error::Died(e.to_string()))),
            };
            // Answers to an earlier, abandoned request (after a timeout) are skipped.
            if h.get("id").and_then(Json::as_u64) != Some(id) {
                continue;
            }
            if h.get("ok") != Some(&Json::Bool(true)) {
                let mut e = h.get("error").and_then(Json::as_str).unwrap_or("unknown error").to_owned();
                // Out of memory outside the cell's own code (collecting its output): say which
                // limit (on Windows the Job Object's).
                if e.starts_with("MemoryError") {
                    e = format!("{e} (a Python worker may use at most {} of memory)", limits::bytes(self.config.limits.memory));
                }
                return Err(Error::Worker(e));
            }
            return Ok((h, blobs));
        }
    }

    pub async fn scan(&mut self, source: &str) -> Result<Scan> {
        let (h, _) = self
            .request(json!({"op": "scan", "source": source}), vec![])
            .await?;
        serde_json::from_value(h).map_err(|e| Error::Died(e.to_string()))
    }

    /// `source` with these names renamed (old → new), by Python's tokenizer: strings,
    /// comments, attributes and keyword arguments are left alone (ADR-0024).
    pub async fn rename(&mut self, source: &str, names: &std::collections::BTreeMap<String, String>) -> Result<String> {
        let (h, _) = self
            .request(json!({"op": "rename", "source": source, "names": names}), vec![])
            .await?;
        h["source"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| Error::Died("rename gave no source".into()))
    }

    /// A symbolic result (ADR-0046 §3): `{"expr": tree}` in, `{"tree": …, "sympy": version}`
    /// or `{"error": why, …}` out. The worker builds SymPy's expression from the tree's
    /// allowlisted nodes and never parses text. Past `timeout` the request is interrupted, and
    /// the worker killed if it doesn't stop (SymPy's `integrate` can run without end).
    pub async fn symbolic(&mut self, expr: &Json, timeout: Duration) -> Result<Json> {
        let interrupter = self.interrupter();
        let kill_after = self.config.kill_after;
        let fut = self.request(json!({"op": "symbolic", "expr": expr}), vec![]);
        tokio::pin!(fut);
        let (h, _) = match tokio::time::timeout(timeout, &mut fut).await {
            Ok(r) => r?,
            Err(_) => {
                interrupter.interrupt();
                match tokio::time::timeout(kill_after, &mut fut).await {
                    Ok(r) => r?,
                    Err(_) => {
                        interrupter.kill();
                        return Err(Error::Killed);
                    }
                }
            }
        };
        Ok(h)
    }

    /// Run a cell. With a `timeout`, the cell is interrupted when it expires (and the worker
    /// killed if it doesn't stop); the result then has status `interrupted`.
    pub async fn run(&mut self, req: &RunRequest, timeout: Option<Duration>) -> Result<RunResult> {
        let mut header = serde_json::to_value(req).expect("serializable");
        header["op"] = "run".into();
        let interrupter = self.interrupter();
        let kill_after = self.config.kill_after;
        let limits = self.config.limits.clone();
        let fut = self.request(header, vec![]);
        tokio::pin!(fut);
        let (h, blobs) = match timeout {
            None => fut.await?,
            Some(t) => match tokio::time::timeout(t, &mut fut).await {
                Ok(r) => r?,
                Err(_) => {
                    interrupter.interrupt();
                    match tokio::time::timeout(kill_after, &mut fut).await {
                        Ok(r) => r?,
                        Err(_) => {
                            interrupter.kill();
                            return Err(Error::Killed);
                        }
                    }
                }
            },
        };
        parse_run(h, blobs, &limits)
    }

    /// The channel broke (`e`): the worker is stopped, and when the watchdog stopped it, the
    /// cell is told which limit.
    fn lost(&mut self, e: Error) -> Error {
        {
            let ours = self.watch.ours.lock().unwrap();
            if *ours {
                let _ = self.child.start_kill();
            }
        }
        match self.limit_hit() {
            Some(why) => Error::Limit(why),
            None => e,
        }
    }

    /// Why the limits' watchdog stopped this worker, if it did.
    pub fn limit_hit(&self) -> Option<String> {
        self.watch.hit.lock().unwrap().clone()
    }

    /// Forget names (their cells were deleted or now define something else).
    pub async fn drop_names(&mut self, names: &[String]) -> Result<()> {
        self.request(json!({"op": "drop", "names": names}), vec![])
            .await
            .map(|_| ())
    }

    /// Forget every value.
    pub async fn reset(&mut self) -> Result<()> {
        self.request(json!({"op": "reset"}), vec![])
            .await
            .map(|_| ())
    }

    /// Ask the worker to exit, killing it if it doesn't within the grace period.
    pub async fn shutdown(mut self) {
        let grace = self.config.kill_after;
        let _ = tokio::time::timeout(grace, self.request(json!({"op": "shutdown"}), vec![])).await;
        // From here the process is reaped: never the watchdog's to kill.
        *self.watch.ours.lock().unwrap() = false;
        if tokio::time::timeout(grace, self.child.wait())
            .await
            .is_err()
        {
            let _ = self.child.start_kill();
        }
    }

    /// Is the process still running? (Reaps it if it has ended.)
    pub fn is_alive(&mut self) -> bool {
        let mut ours = self.watch.ours.lock().unwrap();
        let alive = matches!(self.child.try_wait(), Ok(None));
        if !alive {
            *ours = false;
        }
        alive
    }
}

/// A name no other worker folder uses at the same time: a counter and the clock.
fn unique() -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    format!("{n}-{t:x}")
}

/// What a cell's error says, with the limit behind it when one was hit inside the cell (an
/// allocation the Job Object refused, a write past the file size).
fn explain(mut e: PyError, limits: &limits::Limits) -> PyError {
    if e.kind == "MemoryError" {
        e.message = format!("{} (a Python worker may use at most {} of memory)", e.message, limits::bytes(limits.memory)).trim_start().to_owned();
    } else if e.message.contains("[Errno 27]") {
        e.message = format!("{} (a file a Python cell writes may be at most {})", e.message, limits::bytes(limits.file_size));
    }
    limits::cut(&mut e.message, limits::MAX_ERROR, "message");
    limits::cut(&mut e.traceback, limits::MAX_ERROR, "traceback");
    e
}

fn parse_run(h: Json, mut blobs: Vec<Vec<u8>>, limits: &limits::Limits) -> Result<RunResult> {
    let bad = |e: &str| Error::Died(format!("malformed run result: {e}"));
    let status: Status =
        serde_json::from_value(h["status"].clone()).map_err(|e| bad(&e.to_string()))?;
    let defines: Vec<Defined> =
        serde_json::from_value(h.get("defines").cloned().unwrap_or(json!([])))
            .map_err(|e| bad(&e.to_string()))?;
    let error: Option<PyError> =
        serde_json::from_value(h.get("error").cloned().unwrap_or(Json::Null))
            .map_err(|e| bad(&e.to_string()))?;
    let mut outputs = Vec::new();
    for o in h
        .get("outputs")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
    {
        match o["kind"].as_str() {
            Some("image") => {
                let i = o["blob"]
                    .as_u64()
                    .ok_or_else(|| bad("image without blob"))? as usize;
                let data = blobs
                    .get_mut(i)
                    .map(std::mem::take)
                    .ok_or_else(|| bad("missing blob"))?;
                outputs.push(Output::Image {
                    mime: o["mime"].as_str().unwrap_or("image/png").to_owned(),
                    data,
                    width: o["width"].as_u64().unwrap_or(0) as u32,
                    height: o["height"].as_u64().unwrap_or(0) as u32,
                });
            }
            Some("table") => outputs.push(Output::Table {
                columns: o["columns"].as_array().cloned().unwrap_or_default(),
                rows: serde_json::from_value(o["rows"].clone()).map_err(|e| bad(&e.to_string()))?,
                total_rows: o["total_rows"].as_u64().unwrap_or(0),
            }),
            Some("text") => outputs.push(Output::Text {
                text: o["text"].as_str().unwrap_or("").to_owned(),
            }),
            Some("figure") => {
                let mime = o["mime"].as_str().unwrap_or_default();
                if !FIGURE_MIMES.contains(&mime) {
                    // Never shown: not an allowlisted figure type (and its blob isn't read).
                    outputs.push(Output::Text { text: "(figure not shown: not a figure type Cruncha draws)".into() });
                    continue;
                }
                let mut blob = |key: &str| -> Result<Option<Vec<u8>>> {
                    match o.get(key).and_then(Json::as_u64) {
                        None => Ok(None),
                        Some(i) => blobs.get_mut(i as usize).map(std::mem::take).map(Some).ok_or_else(|| bad("missing blob")),
                    }
                };
                let spec = blob("blob")?.ok_or_else(|| bad("figure without blob"))?;
                let static_image = blob("static")?.and_then(|data| {
                    let m = o["static_mime"].as_str().unwrap_or("image/png");
                    matches!(m, "image/png" | "image/svg+xml").then(|| (m.to_owned(), data))
                });
                if spec.len() > MAX_FIGURE_SPEC {
                    outputs.push(Output::Text { text: "(figure not shown: its spec is over the 8 MB limit)".into() });
                    continue;
                }
                let Ok(spec) = String::from_utf8(spec) else { return Err(bad("figure spec isn't UTF-8")) };
                if serde_json::from_str::<serde::de::IgnoredAny>(&spec).is_err() {
                    return Err(bad("figure spec isn't JSON"));
                }
                outputs.push(Output::Figure {
                    mime: mime.to_owned(),
                    spec,
                    summary: o["summary"].as_str().unwrap_or("").to_owned(),
                    ranges: o.get("ranges").cloned().unwrap_or(json!([])),
                    static_image,
                });
            }
            _ => {}
        }
    }
    // Whatever the worker's own caps were left at, the app keeps no more than its own (SBX-6).
    let s = |k: &str| {
        let mut t = h.get(k).and_then(Json::as_str).unwrap_or("").to_owned();
        limits::cut(&mut t, limits::MAX_STREAM, k);
        t
    };
    let mut defines = defines;
    for d in &mut defines {
        if d.summary.len() > limits::MAX_SUMMARY {
            let at = d.summary.floor_char_boundary(limits::MAX_SUMMARY);
            d.summary.truncate(at);
            d.summary.push('…');
        }
    }
    Ok(RunResult {
        status,
        defines,
        stdout: s("stdout"),
        stderr: s("stderr"),
        outputs: limits::check_outputs(outputs),
        error: error.map(|e| explain(e, limits)),
        ms: h["ms"].as_f64().unwrap_or(0.0),
    })
}
