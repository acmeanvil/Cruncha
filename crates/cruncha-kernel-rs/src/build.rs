// SPDX-License-Identifier: GPL-3.0-or-later
//! Building Rust cells, confined (ADR-0037), in two stages.
//!
//! 1. **The prelude** ([`Builder::prelude`]): `cargo` builds the embedded `cruncha-prelude`
//!    (Cruncha's own sources, written to `<work>/guest-<hash>/`) for `wasm32-wasip2` into
//!    `<work>/target`, `--locked --offline` against the embedded `Cargo.lock`. Crates missing
//!    from the cache are fetched first (`cargo fetch --locked`: the only step with network; it
//!    runs no crate's code). The toolchain's own `cargo` and `rustc` are named directly and
//!    the user's `CARGO*`/`RUSTC*`/`RUSTUP*` variables removed. No document's text reaches
//!    this stage. Its JSON messages give the `.rlib`, its dependency directories and the
//!    native link paths a cell links with.
//! 2. **A cell** ([`Builder::compile`]): one `rustc`, no cargo, in the build sandbox
//!    (`cruncha_kernel_py::sandbox::Rules`): it reads the toolchain, the prelude's directories
//!    and the cell's own folder; writes only that folder's `out/` and `tmp/`; runs only the
//!    toolchain's programs; has no network and an empty environment. The shared target
//!    directory is never written by a cell's build.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use cruncha_kernel_py::sandbox::{Launcher, Rules};
use serde_json::Value;

use crate::{Toolchain, no_window, prelude_dir};

/// The built prelude: what a cell's `rustc` links against.
#[derive(Debug, Clone, PartialEq)]
pub struct Prelude {
    /// The `cruncha_prelude` library.
    pub rlib: PathBuf,
    /// `-L dependency=` directories: its dependencies for the cell target, and host proc macros.
    pub deps: Vec<PathBuf>,
    /// `-L native=` directories its dependencies' build scripts declared.
    pub native: Vec<PathBuf>,
}

/// Why a cell didn't build.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// rustc's error diagnostics (its JSON, one object each), in order.
    Diagnostics(Vec<Value>),
    /// Anything else: the prelude, the sandbox, a missing tool.
    Other(String),
}

/// Builds cells with one toolchain under one work directory.
pub struct Builder {
    tc: Toolchain,
    work: PathBuf,
    launcher: Option<Launcher>,
    prelude: tokio::sync::OnceCell<Prelude>,
}

/// The variables that could change what cargo or rustc does, removed from stage 1.
fn scrub(cmd: &mut tokio::process::Command) -> &mut tokio::process::Command {
    for (k, _) in std::env::vars_os() {
        let upper = k.to_string_lossy().to_ascii_uppercase();
        if ["CARGO", "RUSTC", "RUSTDOC", "RUSTUP", "RUSTFLAGS"].iter().any(|p| upper.starts_with(p)) {
            cmd.env_remove(&k);
        }
    }
    cmd
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() }
}

fn last_line(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_owned()
}

impl Builder {
    pub fn new(tc: Toolchain, work: PathBuf) -> Builder {
        Builder { tc, work, launcher: None, prelude: tokio::sync::OnceCell::new() }
    }

    /// What starts a confined build on Windows (`cruncha-app --build-sandbox`); unused
    /// elsewhere. Without one, a Windows build fails.
    pub fn with_launcher(mut self, launcher: Option<Launcher>) -> Builder {
        self.launcher = launcher;
        self
    }

    /// Where the prelude is written and built (`<root>/guest-<hash>/`, `<root>/target`);
    /// `work` unless set. Several cell caches may share one (tests do: one prelude build, a
    /// fresh cell cache each). Only stage 1 writes it.
    pub fn with_prelude_root(mut self, root: PathBuf) -> Builder {
        self.work = root;
        self
    }

    pub fn toolchain(&self) -> &Toolchain {
        &self.tc
    }

    /// Whether stage 1 has run (successfully) for this builder.
    pub fn prelude_checked(&self) -> bool {
        self.prelude.initialized()
    }

    /// Stage 1: the prelude, built (or found fresh) once per builder.
    pub async fn prelude(&self) -> Result<&Prelude, String> {
        self.prelude.get_or_try_init(|| build_prelude(&self.tc, &self.work)).await
    }

    /// Stage 2: compile the cell crate in `dir` (its `src/lib.rs`) as `name`, confined. On
    /// success the module is `dir/cell.wasm` and the build's `out/` and `tmp/` are gone.
    pub async fn compile(&self, dir: &Path, name: &str) -> Result<PathBuf, Failure> {
        let prelude = self.prelude().await.map_err(Failure::Other)?.clone();
        let sysroot = self.tc.toolchain_dir().map_err(Failure::Other)?;
        let rustc = sysroot.join("bin").join(exe("rustc"));
        let (out, tmp) = (dir.join("out"), dir.join("tmp"));
        for d in [&out, &tmp] {
            let _ = std::fs::remove_dir_all(d);
        }
        let mut read = vec![dir.to_path_buf()];
        read.extend(prelude.deps.iter().cloned());
        read.extend(prelude.native.iter().cloned());
        let rules = Rules { read, exec: vec![sysroot], write: vec![out.clone(), tmp.clone()] };
        let tmp_os = tmp.as_os_str();
        let env: [(&str, &OsStr); 3] = [("TMPDIR", tmp_os), ("TEMP", tmp_os), ("TMP", tmp_os)];
        let result = async {
            let mut cmd = rules.command(&rustc, self.launcher.as_ref(), &env).map_err(Failure::Other)?;
            cmd.args(["--crate-name", name, "--edition=2024", "src/lib.rs", "--crate-type", "cdylib", "--target", crate::env::TARGET])
                .args(["-C", "opt-level=2", "-C", "embed-bitcode=no", "-C", "strip=debuginfo", "--error-format=json"])
                .arg("--out-dir")
                .arg(&out)
                .arg("--extern")
                .arg(format!("cruncha_prelude={}", prelude.rlib.display()));
            for d in &prelude.deps {
                cmd.arg("-L").arg(format!("dependency={}", d.display()));
            }
            for d in &prelude.native {
                cmd.arg("-L").arg(format!("native={}", d.display()));
            }
            cmd.current_dir(dir);
            let o = no_window(&mut cmd).output().await.map_err(|e| Failure::Other(format!("couldn't start the Rust build: {e}")))?;
            if o.status.success() {
                let wasm = out.join(format!("{name}.wasm"));
                let cell = dir.join("cell.wasm");
                std::fs::rename(&wasm, &cell).map_err(|e| Failure::Other(format!("the build made no module ({e})")))?;
                return Ok(cell);
            }
            let stderr = String::from_utf8_lossy(&o.stderr);
            let errors: Vec<Value> = stderr
                .lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .filter(|v| v["$message_type"] == "diagnostic" && v["level"] == "error")
                .filter(|v| !v["message"].as_str().unwrap_or_default().starts_with("aborting due to"))
                .collect();
            if errors.is_empty() {
                return Err(Failure::Other(format!("the build failed: {}", last_line(&o.stderr))));
            }
            Err(Failure::Diagnostics(errors))
        }
        .await;
        for d in [&out, &tmp] {
            let _ = std::fs::remove_dir_all(d);
        }
        result
    }
}

/// Stage 1 (see the module docs).
async fn build_prelude(tc: &Toolchain, work: &Path) -> Result<Prelude, String> {
    let guest = prelude_dir(work).map_err(|e| format!("the Rust prelude: {e}"))?;
    let sysroot = tc.toolchain_dir()?;
    let cargo = sysroot.join("bin").join(exe("cargo"));
    let manifest = guest.join("Cargo.toml");
    let command = |args: &[&str]| {
        let mut c = tokio::process::Command::new(&cargo);
        scrub(&mut c);
        c.args(args)
            .arg("--manifest-path")
            .arg(&manifest)
            .env("CARGO_HOME", &tc.cargo_home)
            .env("RUSTC", sysroot.join("bin").join(exe("rustc")))
            .env("CARGO_TARGET_DIR", work.join("target"));
        no_window(&mut c);
        c
    };
    let run = |args: &'static [&'static str]| {
        let mut c = command(args);
        async move { c.output().await.map_err(|e| format!("couldn't start cargo: {e}")) }
    };
    if !run(&["fetch", "--locked", "--offline"]).await?.status.success() {
        let o = run(&["fetch", "--locked"]).await?;
        if !o.status.success() {
            return Err(format!("downloading the Rust prelude's crates failed: {}", last_line(&o.stderr)));
        }
    }
    let o = run(&[
        "build", "--release", "--locked", "--offline", "--message-format=json", "--target", crate::env::TARGET,
        "--config", "profile.release.opt-level=2", "--config", "profile.release.debug=false",
    ])
    .await?;
    let stdout = String::from_utf8_lossy(&o.stdout);
    if !o.status.success() {
        let first = stdout
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|v| v["reason"] == "compiler-message" && v["message"]["level"] == "error")
            .and_then(|v| v["message"]["message"].as_str().map(str::to_owned));
        return Err(format!("the Rust prelude didn't build: {}", first.unwrap_or_else(|| last_line(&o.stderr))));
    }
    prelude_from_messages(&stdout)
}

/// The prelude's artifacts from `cargo build --message-format=json`.
fn prelude_from_messages(stdout: &str) -> Result<Prelude, String> {
    let (mut rlib, mut deps, mut native) = (None, BTreeSet::new(), BTreeSet::new());
    for v in stdout.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        match v["reason"].as_str() {
            Some("compiler-artifact") => {
                let kinds = v["target"]["kind"].as_array().cloned().unwrap_or_default();
                if kinds.iter().any(|k| k == "custom-build") {
                    continue;
                }
                for f in v["filenames"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    let f = PathBuf::from(f);
                    if v["target"]["name"] == "cruncha_prelude" && f.extension().is_some_and(|x| x == "rlib") {
                        rlib = Some(f.clone());
                    }
                    if let Some(p) = f.parent() {
                        deps.insert(p.to_path_buf());
                    }
                }
            }
            Some("build-script-executed") => {
                for p in v["linked_paths"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    let path = match p.split_once('=') {
                        Some((kind, rest)) if ["native", "all", "dependency", "crate", "framework"].contains(&kind) => rest,
                        _ => p,
                    };
                    native.insert(PathBuf::from(path));
                }
            }
            _ => {}
        }
    }
    let rlib = rlib.ok_or("the Rust prelude's build named no cruncha_prelude library")?;
    Ok(Prelude { rlib, deps: deps.into_iter().collect(), native: native.into_iter().collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preludes_artifacts_come_from_cargos_messages() {
        let msgs = [
            r#"{"reason":"compiler-artifact","target":{"name":"build_script_build","kind":["custom-build"]},"filenames":["/t/release/build/x/build-script-build"]}"#,
            r#"{"reason":"build-script-executed","linked_paths":["native=/t/w/release/build/wit-bindgen-1/out","/t/plain"]}"#,
            r#"{"reason":"compiler-artifact","target":{"name":"serde_derive","kind":["proc-macro"]},"filenames":["/t/release/deps/libserde_derive-1.dylib"]}"#,
            r#"{"reason":"compiler-artifact","target":{"name":"cruncha_prelude","kind":["lib"]},"filenames":["/t/w/release/deps/libcruncha_prelude-2.rlib","/t/w/release/deps/libcruncha_prelude-2.rmeta"]}"#,
            r#"{"reason":"build-finished","success":true}"#,
        ]
        .join("\n");
        let p = prelude_from_messages(&msgs).unwrap();
        assert_eq!(p.rlib, PathBuf::from("/t/w/release/deps/libcruncha_prelude-2.rlib"));
        assert_eq!(p.deps, [PathBuf::from("/t/release/deps"), PathBuf::from("/t/w/release/deps")]);
        assert_eq!(p.native, [PathBuf::from("/t/plain"), PathBuf::from("/t/w/release/build/wit-bindgen-1/out")]);
        assert!(prelude_from_messages(r#"{"reason":"build-finished"}"#).is_err());
    }
}
