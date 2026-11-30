// SPDX-License-Identifier: GPL-3.0-or-later
//! What the sandbox and limit tests share: the interpreter (`CRUNCHA_TEST_PYTHON`, or the app's
//! environment), and a worker configured as the app configures it (`app/src-tauri/src/python.rs`
//! `ensure`): readable = the environment and the worker package, one scratch folder; on Windows
//! started by this crate's `cruncha-sandbox` launcher. Without an environment, or without a
//! sandbox on this system, the tests say so and pass.

#![allow(dead_code)]

use cruncha_kernel_py::limits::Limits;
use cruncha_kernel_py::sandbox::{self, Launcher, Sandbox};
use cruncha_kernel_py::{Config, Kernel, RunRequest, Status, env};
use std::path::{Path, PathBuf};
use std::time::Duration;

const LOCK: &str = include_str!("../../../../python/requirements.lock");

pub fn worker_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../python").canonicalize().unwrap()
}

pub fn python() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CRUNCHA_TEST_PYTHON") {
        return Some(p.into());
    }
    env::ready(&env::test_base()?, LOCK)
}

/// The tree the interpreter's environment lives in: the app's layout (`…/python/env-*/…`), or
/// a venv elsewhere (CI's `.venv`).
pub fn base(py: &Path) -> PathBuf {
    py.ancestors()
        .find(|p| p.is_dir() && p.file_name().is_some_and(|n| n == "python"))
        .unwrap_or_else(|| py.parent().and_then(Path::parent).expect("the interpreter is in an environment"))
        .to_path_buf()
}

/// Whether this system confines the worker (macOS, Windows, Linux with Landlock: ADR-0040); if
/// not, the test says so (and fails where `CRUNCHA_TEST_REQUIRE_CELLS` is set).
pub fn sandboxed() -> bool {
    match sandbox::available() {
        Ok(()) => true,
        Err(why) => {
            env::test_skip(&format!("no sandbox on this system ({why})"));
            false
        }
    }
}

/// The config of a sandboxed worker with these limits, its scratch folder under `scratch`.
pub fn config(scratch: &Path, limits: Limits) -> Option<Config> {
    let Some(py) = python() else {
        env::test_skip("no Python environment");
        return None;
    };
    if !sandboxed() {
        return None;
    }
    let mut c = Config::new(py.clone(), worker_dir());
    c.kill_after = Duration::from_millis(1500);
    c.limits = limits;
    let launcher = Launcher { program: env!("CARGO_BIN_EXE_cruncha-sandbox").into(), args: vec![] };
    c.sandbox = Some(Sandbox { read: vec![base(&py), worker_dir()], scratch: scratch.to_path_buf(), launcher: Some(launcher) });
    Some(c)
}

pub async fn kernel(scratch: &Path, limits: Limits) -> Option<Kernel> {
    let c = config(scratch, limits)?;
    Some(Kernel::start(c).await.expect("the sandboxed worker starts"))
}

pub fn req(src: &str) -> RunRequest {
    RunRequest { cell: "S".into(), source: src.into(), defines: vec!["r".into()], ..Default::default() }
}

/// Run `src` (which sets `r`): its status and `r`'s summary, or its error.
pub async fn probe(k: &mut Kernel, src: &str) -> (Status, String) {
    let r = k.run(&req(src), Some(Duration::from_secs(60))).await.unwrap();
    let v = r.defines.first().map(|d| d.summary.clone()).unwrap_or_default();
    let e = r.error.map(|e| format!("{}: {}", e.kind, e.message)).unwrap_or_default();
    (r.status, if v.is_empty() { e } else { v })
}

/// Limits for tests: the defaults, sampled often.
pub fn limits() -> Limits {
    Limits { every: Duration::from_millis(20), ..Limits::default() }
}
