// SPDX-License-Identifier: GPL-3.0-or-later
//! Running Rust cells (ADR-0006): a cell's source becomes the body of the `run` export of a
//! small crate, compiled for `wasm32-wasip2` and run in wasmtime.
//!
//! - Each input the cell reads is a typed `let` at the top, its type chosen from the value
//!   (`Quantity`, `f64`, `bool`, `String`, `Vec<f64>`, `Vec<Quantity>`, `Vec<Vec<f64>>`), so
//!   the code is compiled per source *and* input types.
//! - Each name the cell defines goes back as `Plain` JSON with a summary; values with no
//!   `ToPlain` go back as opaque (calcs are told what they are).
//! - Builds are confined (ADR-0037): a cell is first checked lexically ([`crate::scan::refused`]),
//!   then compiled by one sandboxed `rustc` ([`crate::build`]) that can read only the toolchain,
//!   the prelude and the cell's own folder, with no environment or network.
//! - Builds are cached: a folder per (prelude, source, input types), named by its hash, holding
//!   the `.wasm`. Machine code is compiled from it in memory once per session (about 50 ms) and
//!   never loaded from disk; an unchanged cell then loads in under a millisecond.
//! - Compile errors and panics are reported at the cell's own line numbers.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;
use sha2::{Digest, Sha256};
use wasmtime::component::Component;

use crate::build::{Builder, Failure};
use crate::{Runtime, Toolchain, prelude_id};
#[cfg(test)]
use crate::prelude_id_of;

/// Bump when the generated code, the prelude or the build invocation changes, so cached builds
/// aren't reused. 3: one confined `rustc` per cell, the prelude built on its own (ADR-0037).
pub const CELL_FORMAT: &str = "rust-cell/3";

/// A cell to run.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub cell: String,
    pub source: String,
    /// What the scan found it defines (each goes back).
    pub defines: Vec<String>,
    /// Name → `Plain` value of everything it reads.
    pub inputs: serde_json::Map<String, Value>,
}

/// An error in a cell, at its own line when known.
#[derive(Debug, Clone, PartialEq)]
pub struct CellError {
    pub kind: String,
    pub message: String,
    pub line: Option<u32>,
    pub detail: String,
}

/// What a run produced.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub ok: bool,
    /// `(name, summary, plain)` per define.
    pub defines: Vec<(String, String, Value)>,
    pub stdout: String,
    pub stderr: String,
    pub error: Option<CellError>,
    pub interrupted: bool,
    pub compile_ms: f64,
    pub run_ms: f64,
}

/// The Rust type a `Plain` value arrives as, if it can.
pub fn rust_type(plain: &Value) -> Option<&'static str> {
    let has_unit = |v: &Value| {
        v.get("unit").is_some_and(|u| {
            !u.is_null() && (u["name"].is_string() || u["dims"].as_array().is_some_and(|d| d.iter().any(|x| x.as_f64() != Some(0.0))))
        })
    };
    match plain["type"].as_str()? {
        "number" => Some(if has_unit(plain) { "Quantity" } else { "f64" }),
        "bool" => Some("bool"),
        "text" => Some("String"),
        "array" => match plain["shape"].as_array().map(Vec::len) {
            Some(1) => Some(if has_unit(plain) { "Vec<Quantity>" } else { "Vec<f64>" }),
            Some(2) if !has_unit(plain) => Some("Vec<Vec<f64>>"),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `name` can be pasted into generated code as a plain identifier.
fn is_ident(name: &str) -> bool {
    syn::parse_str::<syn::Ident>(name).is_ok() && !name.starts_with("r#")
}

/// The crate's `lib.rs` for a cell, and the line where the cell's own source starts.
pub fn generate(req: &Request) -> Result<(String, usize), String> {
    // Names go into the code as they are: anything but an identifier is refused, so a name
    // can't carry code past the cell's checks.
    if let Some(bad) = req.inputs.keys().chain(&req.defines).find(|n| !is_ident(n)) {
        return Err(format!("{bad:?} isn't a Rust name"));
    }
    let mut head = String::from(
        "#![allow(non_snake_case, unused_imports, unused_mut, unused_variables, dead_code, unused_parens, clippy::all)]\n\
         use cruncha_prelude::*;\n\
         use cruncha_prelude::__private::{Wrap, ViaPlain as _, ViaOpaque as _, inputs as __inputs, Outputs as __Outputs};\n\
         struct __Cell;\n\
         impl Guest for __Cell {\n\
         fn run(__json: String) -> Result<String, String> {\n\
         let __in = __inputs(&__json)?;\n",
    );
    let mut names: Vec<&String> = req.inputs.keys().collect();
    names.sort();
    for name in names {
        let ty = rust_type(&req.inputs[name]).ok_or_else(|| format!("{name} can't be passed to a Rust cell"))?;
        head.push_str(&format!("let {name}: {ty} = __in.get({name:?})?;\n"));
    }
    let start = head.lines().count() + 1;
    let mut code = head;
    code.push_str(&req.source);
    code.push_str("\n;\nlet mut __out = __Outputs::new();\n");
    for d in &req.defines {
        code.push_str(&format!("__out.put({d:?}, (&&Wrap(&{d})).out());\n"));
    }
    code.push_str(
        "Ok(__out.finish())\n}\n\
         fn scalar(x: f64) -> f64 { x }\n\
         fn sum(xs: Vec<f64>) -> f64 { xs.iter().sum() }\n\
         }\n\
         cruncha_prelude::bindings::export_cell!(__Cell with_types_in cruncha_prelude::bindings);\n",
    );
    Ok((code, start))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Builds, caches and runs cells. One build at a time; runs are independent.
pub struct Cells {
    toolchain: Toolchain,
    builder: Builder,
    runtime: Runtime,
    /// `<base>/cells/<hash>/` per build, `<base>/target` shared (the prelude's, written only
    /// by its own build).
    work: PathBuf,
    loaded: Mutex<HashMap<String, Component>>,
    building: tokio::sync::Mutex<()>,
    /// How many times [`Cells::stop`] was called: a run that sees it change while it builds
    /// doesn't start the cell (the epoch it advanced came before the cell's deadline).
    stops: std::sync::atomic::AtomicU64,
}

impl Cells {
    /// Cells built with `toolchain`, kept under `work`.
    pub fn new(toolchain: Toolchain, work: PathBuf) -> wasmtime::Result<Cells> {
        Ok(Cells {
            builder: Builder::new(toolchain.clone(), work.clone()),
            toolchain,
            runtime: Runtime::new()?,
            work,
            loaded: Mutex::default(),
            building: tokio::sync::Mutex::new(()),
            stops: Default::default(),
        })
    }

    /// What starts a confined build on Windows (the app's `--build-sandbox`); without one a
    /// Windows build fails (ADR-0037). Unused elsewhere.
    pub fn with_launcher(mut self, launcher: Option<cruncha_kernel_py::sandbox::Launcher>) -> Cells {
        self.builder = self.builder.with_launcher(launcher);
        self
    }

    /// Build the prelude under `root` instead of the work directory (see
    /// [`Builder::with_prelude_root`]); the cells' own cache stays under the work directory.
    pub fn with_prelude_root(mut self, root: PathBuf) -> Cells {
        self.builder = self.builder.with_prelude_root(root);
        self
    }

    /// Stops the running cell (it traps at its next check).
    pub fn interrupter(&self) -> wasmtime::Engine {
        self.runtime.engine.clone()
    }

    /// ■ Stop (ADR-0038): the running cell traps at its next epoch check, and a cell still
    /// being built doesn't start when its build ends.
    pub fn stop(&self) {
        self.stops.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.runtime.stop();
    }

    /// How many times [`Cells::stop`] was called: read it before deciding to run a cell and
    /// pass it to [`Cells::run_since`], so a Stop in between is never lost.
    pub fn stops(&self) -> u64 {
        self.stops.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// A label for what Rust results depend on (part of a stored result's input hash): the
    /// toolchain, the cell format, the prelude's sources and the code generated around a cell,
    /// so a change to the prelude or the generator makes old stored results not current even
    /// when nobody bumped [`CELL_FORMAT`] (ADR-0032 ENG-7's Rust sibling).
    pub fn env_label(&self) -> String {
        let rustc = self
            .toolchain
            .toolchain_dir()
            .ok()
            .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        env_label_of(&rustc, &prelude_id(), &generator_id())
    }

    /// The runtime cells run in (tests lower its memory limit).
    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    /// Compile (or load) a cell's code. `Err` is a compile error at the cell's lines.
    async fn component(&self, code: &str, start: usize) -> Result<(Component, f64), CellError> {
        let hash = build_key(code);
        if let Some(c) = self.loaded.lock().unwrap().get(&hash) {
            return Ok((c.clone(), 0.0));
        }
        let _guard = self.building.lock().await;
        let dir = self.work.join("cells").join(&hash);
        let cached = dir.join("cell.wasm");
        let t = Instant::now();
        // A module built before (this session or another) is compiled again here: wasmtime
        // validates it and runs it sandboxed whatever its bytes, so only machine code made in
        // this process is ever run (ADR-0037 §5).
        let from_cache = if cached.is_file() { tokio::task::block_in_place(|| self.runtime.compile(&cached)).ok() } else { None };
        let component = match from_cache {
            Some(c) => c,
            None => {
                // Each build has a folder of its own (source, out/, tmp/), so builds of the same
                // cell by other sessions or processes sharing this work directory never touch
                // its files; the module is then renamed over `cell.wasm` in one step, replacing
                // a damaged one.
                let staging = dir.join(format!(".build-{}", unique()));
                let built = async {
                    std::fs::create_dir_all(staging.join("src")).map_err(|e| internal(e.to_string()))?;
                    std::fs::write(staging.join("src/lib.rs"), code).map_err(|e| internal(e.to_string()))?;
                    let wasm = match self.builder.compile(&staging, &format!("cell_{hash}")).await {
                        Ok(w) => w,
                        Err(Failure::Diagnostics(d)) => return Err(compile_error(&d, start)),
                        Err(Failure::Other(m)) => return Err(internal(m)),
                    };
                    let component = tokio::task::block_in_place(|| self.runtime.compile(&wasm)).map_err(|e| internal(e.to_string()))?;
                    std::fs::rename(&wasm, &cached).map_err(|e| internal(format!("caching the module: {e}")))?;
                    Ok(component)
                }
                .await;
                let _ = std::fs::remove_dir_all(&staging);
                built?
            }
        };
        self.loaded.lock().unwrap().insert(hash, component.clone());
        Ok((component, t.elapsed().as_secs_f64() * 1e3))
    }

    /// Whether the prelude was built (or found fresh) by this runner; until then the first
    /// cell's build waits for it (setup, not the cell's run; ADR-0037).
    pub fn prelude_checked(&self) -> bool {
        self.builder.prelude_checked()
    }

    /// Build the prelude now if it isn't (setup's warm step, ADR-0037).
    pub async fn prelude(&self) -> Result<(), String> {
        self.builder.prelude().await.map(|_| ())
    }

    /// Compile and run a cell, stopping it after `timeout`.
    pub async fn run(&self, req: &Request, timeout: Option<Duration>) -> Outcome {
        self.run_since(req, timeout, self.stops()).await
    }

    /// [`Cells::run`], unless [`Cells::stop`] was called since [`Cells::stops`] read `since`
    /// (ADR-0038): then the cell doesn't start, whether the Stop came before its build, during
    /// it, or just before its first instruction.
    pub async fn run_since(&self, req: &Request, timeout: Option<Duration>, since: u64) -> Outcome {
        let mut out = Outcome {
            ok: false,
            defines: vec![],
            stdout: String::new(),
            stderr: String::new(),
            error: None,
            interrupted: false,
            compile_ms: 0.0,
            run_ms: 0.0,
        };
        let (code, start) = match generate(req) {
            Ok(g) => g,
            Err(e) => {
                out.error = Some(CellError { kind: "TypeError".into(), message: e, line: None, detail: String::new() });
                return out;
            }
        };
        // The lexical line before the sandbox (ADR-0037 §6): compile-time I/O, closing the
        // function early, `extern`, attributes and macros outside the allowlists.
        if let Some((message, line)) = crate::scan::refused(&req.source) {
            out.error = Some(CellError { kind: "CompileError".into(), message, line, detail: String::new() });
            return out;
        }
        let stopped = || self.stops() != since;
        let interrupted = |mut out: Outcome| {
            out.interrupted = true;
            out.error = Some(CellError { kind: "interrupted".into(), message: "stopped".into(), line: None, detail: String::new() });
            out
        };
        if stopped() {
            return interrupted(out);
        }
        let (component, compile_ms) = match self.component(&code, start).await {
            Ok(c) => c,
            Err(e) => {
                out.error = Some(e);
                return out;
            }
        };
        out.compile_ms = compile_ms;
        if stopped() {
            return interrupted(out);
        }
        let inputs = Value::Object(req.inputs.clone()).to_string();
        let runtime = &self.runtime;
        let t = Instant::now();
        let result = tokio::task::block_in_place(|| {
            let mut cell = runtime.instantiate(&component)?;
            let r = cell.run_unless(&inputs, timeout.unwrap_or(Duration::from_secs(3600)), &stopped);
            Ok::<_, wasmtime::Error>((r, cell.stdout(), cell.stderr(), cell.hit_memory_limit()))
        });
        out.run_ms = t.elapsed().as_secs_f64() * 1e3;
        match result {
            Err(e) => out.error = Some(internal(e.to_string())),
            Ok((r, stdout, stderr, memory)) => {
                out.stdout = stdout;
                out.stderr = stderr;
                // Past its memory limit, a cell's allocation fails and it aborts: say why.
                let r = match r {
                    Err(_) | Ok(Err(_)) if memory => {
                        let m = cruncha_kernel_py::limits::bytes(self.runtime.memory_limit() as u64);
                        out.error = Some(CellError { kind: "MemoryError".into(), message: format!("the cell asked for more memory than a Rust cell may use ({m})"), line: None, detail: String::new() });
                        return out;
                    }
                    r => r,
                };
                match r {
                    Ok(Ok(json)) => match serde_json::from_str::<Vec<Value>>(&json) {
                        Ok(list) => {
                            out.defines = list
                                .into_iter()
                                .map(|v| {
                                    (
                                        v["name"].as_str().unwrap_or_default().to_owned(),
                                        v["summary"].as_str().unwrap_or_default().to_owned(),
                                        v["plain"].clone(),
                                    )
                                })
                                .collect();
                            out.ok = true;
                        }
                        Err(e) => out.error = Some(internal(format!("unreadable outputs: {e}"))),
                    },
                    Ok(Err(message)) => {
                        out.error = Some(CellError { kind: "Error".into(), message, line: None, detail: String::new() })
                    }
                    Err(trap) => {
                        let (message, line) = panic_of(&out.stderr, start);
                        let interrupted = trap.downcast_ref::<wasmtime::Trap>() == Some(&wasmtime::Trap::Interrupt);
                        out.interrupted = interrupted && message.is_none();
                        out.error = Some(match message {
                            Some(m) => CellError { kind: "panic".into(), message: m, line, detail: String::new() },
                            None if out.interrupted => CellError { kind: "interrupted".into(), message: "stopped".into(), line: None, detail: String::new() },
                            None => CellError { kind: "trap".into(), message: format!("{trap:#}"), line: None, detail: String::new() },
                        });
                    }
                }
            }
        }
        out
    }
}

/// [`Cells::env_label`] from its parts.
fn env_label_of(rustc: &str, prelude: &str, generator: &str) -> String {
    format!("{rustc}+{CELL_FORMAT}+prelude-{prelude}+gen-{generator}")
}

/// The code [`generate`] writes around a cell, as a hash: generated for one cell that reads a
/// value of every input type and defines one name, so any change to the template shows.
pub fn generator_id() -> String {
    let num = |unit: Value| serde_json::json!({"type": "number", "value": {"type": "float", "value": 1.0}, "unit": unit});
    let ft = serde_json::json!({"name": "ft", "factor": 0.3048, "gauge": 0.0, "dims": [1, 0, 0, 0, 0, 0, 0, 0]});
    let mut inputs = serde_json::Map::new();
    inputs.insert("a".into(), num(Value::Null));
    inputs.insert("q".into(), num(ft.clone()));
    inputs.insert("b".into(), serde_json::json!({"type": "bool", "value": true}));
    inputs.insert("s".into(), serde_json::json!({"type": "text", "value": "x"}));
    inputs.insert("v".into(), serde_json::json!({"type": "array", "shape": [1], "values": [1.0], "unit": null}));
    inputs.insert("vq".into(), serde_json::json!({"type": "array", "shape": [1], "values": [1.0], "unit": ft}));
    inputs.insert("m".into(), serde_json::json!({"type": "array", "shape": [1, 1], "values": [1.0], "unit": null}));
    let req = Request { cell: "R".into(), source: "let y = a;".into(), defines: vec!["y".into()], inputs };
    let code = generate(&req).map(|(c, _)| c).unwrap_or_default();
    hex(&Sha256::digest(code.as_bytes()))[..12].to_owned()
}

fn internal(message: String) -> CellError {
    CellError { kind: "internal".into(), message, line: None, detail: String::new() }
}

/// A cell's build folder name: SHA-256 over the cell format, the prelude and the generated code,
/// 128 bits of it, so one cell can't take the name of another's build (ADR-0037 §4).
fn build_key(code: &str) -> String {
    build_key_with(&prelude_id(), code)
}

fn build_key_with(prelude: &str, code: &str) -> String {
    let h = Sha256::new()
        .chain_update(CELL_FORMAT)
        .chain_update([0])
        .chain_update(prelude)
        .chain_update([0])
        .chain_update(code)
        .finalize();
    hex(&h)[..32].to_owned()
}

/// A name no other writer (this process or another) uses at the same time: process id, a
/// counter, and the clock.
pub(crate) fn unique() -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{}-{n}-{t}", std::process::id())
}

/// rustc's error diagnostics as a cell error at the cell's lines.
fn compile_error(diagnostics: &[Value], start: usize) -> CellError {
    let mut errors = Vec::new();
    for m in diagnostics {
        let span = m["spans"].as_array().and_then(|s| s.iter().find(|s| s["is_primary"] == true));
        let line = span
            .filter(|s| s["file_name"].as_str().is_some_and(|f| f.ends_with("src/lib.rs")))
            .and_then(|s| s["line_start"].as_u64())
            .and_then(|l| (l as usize).checked_sub(start - 1))
            .filter(|l| *l >= 1)
            .map(|l| l as u32);
        let label = span.and_then(|s| s["label"].as_str()).filter(|l| !l.is_empty());
        let text = match label {
            Some(l) => format!("{}: {l}", m["message"].as_str().unwrap_or("error")),
            None => m["message"].as_str().unwrap_or("error").to_owned(),
        };
        errors.push((text, line));
    }
    let Some((first, line)) = errors.first().cloned() else {
        return internal("the build failed with no message".into());
    };
    let detail = errors
        .iter()
        .map(|(m, l)| match l {
            Some(l) => format!("  line {l}: {m}"),
            None => format!("  {m}"),
        })
        .collect::<Vec<_>>()
        .join("\n");
    CellError { kind: "CompileError".into(), message: first, line, detail }
}

/// A panic's message and cell line, from what the cell wrote to stderr.
fn panic_of(stderr: &str, start: usize) -> (Option<String>, Option<u32>) {
    let mut lines = stderr.lines();
    while let Some(l) = lines.next() {
        if let Some(rest) = l.split("panicked at ").nth(1) {
            let line = rest
                .split(':')
                .nth(1)
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|_| rest.starts_with("src/lib.rs"))
                .and_then(|n| n.checked_sub(start - 1))
                .filter(|n| *n >= 1)
                .map(|n| n as u32);
            let message = lines.next().unwrap_or("panicked").trim().to_owned();
            return (Some(message), line);
        }
    }
    (None, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn input_types_follow_the_values() {
        let num = |unit: Value| json!({"type": "number", "value": {"type": "float", "value": 1.0}, "unit": unit});
        assert_eq!(rust_type(&num(Value::Null)), Some("f64"));
        assert_eq!(rust_type(&num(json!({"name": "ft", "factor": 0.3048, "gauge": 0.0, "dims": [1,0,0,0,0,0,0,0]}))), Some("Quantity"));
        assert_eq!(rust_type(&json!({"type": "array", "shape": [3], "values": [1,2,3], "unit": null})), Some("Vec<f64>"));
        assert_eq!(rust_type(&json!({"type": "frame", "columns": []})), None);
    }

    #[test]
    fn generated_code_puts_the_cell_at_a_known_line() {
        let mut inputs = serde_json::Map::new();
        inputs.insert("w".into(), json!({"type": "number", "value": {"type": "float", "value": 1.0}, "unit": null}));
        let (code, start) = generate(&Request { cell: "R".into(), source: "let y = w * 2.0;".into(), defines: vec!["y".into()], inputs }).unwrap();
        assert_eq!(code.lines().nth(start - 1), Some("let y = w * 2.0;"));
        assert!(code.contains("let w: f64 = __in.get(\"w\")?;"));
        assert!(code.contains("__out.put(\"y\", (&&Wrap(&y)).out());"));
    }

    /// ADR-0032 ENG-7's Rust sibling: one byte changed in one prelude source gives another
    /// prelude id, so another build key for every cell and another environment label for
    /// every stored Rust result, with no hand bump of `CELL_FORMAT`.
    #[test]
    fn a_prelude_or_generator_change_shows_in_build_keys_and_labels() {
        let guest = crate::guest_files();
        let changed: Vec<(&str, &'static str)> = guest
            .iter()
            .map(|(p, t)| {
                if *p == "cruncha-prelude/src/lib.rs" {
                    // One byte: the first space turned into a tab.
                    let s: &'static str = Box::leak(t.replacen(' ', "\t", 1).into_boxed_str());
                    (*p, s)
                } else {
                    (*p, *t)
                }
            })
            .collect();
        let (a, b) = (prelude_id_of(guest), prelude_id_of(&changed));
        assert_eq!(a, prelude_id());
        assert_ne!(a, b);
        assert_ne!(build_key_with(&a, "code"), build_key_with(&b, "code"));
        assert_ne!(env_label_of("1.99", &a, "g"), env_label_of("1.99", &b, "g"));
        // The generated code around a cell is in the label too.
        assert_ne!(env_label_of("1.99", &a, &generator_id()), env_label_of("1.99", &a, "another generator"));
        assert_eq!(generator_id(), generator_id(), "deterministic");
        assert!(env_label_of("1.99", &a, "g").contains(CELL_FORMAT));
    }

    #[test]
    fn panics_are_found_at_cell_lines() {
        let err = "thread '<unnamed>' panicked at src/lib.rs:12:5:\n+: length and mass have different dimensions\nnote: …";
        assert_eq!(panic_of(err, 10), (Some("+: length and mass have different dimensions".into()), Some(3)));
    }
}
