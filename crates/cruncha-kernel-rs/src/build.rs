// SPDX-License-Identifier: GPL-3.0-or-later
//! Building Rust cells, confined (ADR-0037), in two stages.
//!
//! 1. **The prelude** ([`Builder::prelude`]): `cargo` builds the embedded `cruncha-prelude`
//!    (Cruncha's own sources, written to `<work>/guest-<hash>/`) for `wasm32-wasip2` into
//!    `<work>/target`, `--locked --offline` against the embedded `Cargo.lock`. Crates missing
//!    from the cache are fetched first (`cargo fetch --locked`: the only step with network; it
//!    runs no crate's code). The toolchain's own `cargo` and `rustc` are named directly, with
//!    only the variables [`stage_one_environment`] lists (ADR-0032 SBX-4). No document's text
//!    reaches this stage. Its JSON messages give the `.rlib`, its dependency directories and
//!    the native link paths a cell links with.
//!
//!    One prelude build at a time per prelude root, however many runners share it: in this
//!    process every [`Builder`] over one root shares one result, and across processes the
//!    build holds `<root>/prelude.lock` exclusively while each cell's build holds it shared,
//!    so cargo never rewrites the prelude's files while a cell's `rustc` reads them.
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
}

/// The prelude built under each root in this process (by root and prelude id).
type Preludes = std::collections::HashMap<(PathBuf, String), std::sync::Arc<tokio::sync::OnceCell<Prelude>>>;

fn prelude_cell(root: &Path) -> std::sync::Arc<tokio::sync::OnceCell<Prelude>> {
    static ALL: std::sync::Mutex<Option<Preludes>> = std::sync::Mutex::new(None);
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    all.get_or_insert_default().entry((root.to_path_buf(), crate::prelude_id())).or_default().clone()
}

/// The names stage 1 passes on from this process (ADR-0032 SBX-4): where the system and the
/// user's temporary folder are, and a proxy, for the one download. Nothing else of the app's
/// environment (API keys, `CARGO_*`, `RUSTFLAGS`) reaches cargo or the build scripts it runs.
pub const STAGE_ONE_ENVIRONMENT: &[&str] = &[
    "TMPDIR", "TEMP", "TMP", "SystemRoot", "windir", "SystemDrive", "USERPROFILE", "LOCALAPPDATA", "APPDATA",
    "HTTP_PROXY", "HTTPS_PROXY", "NO_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "no_proxy", "all_proxy",
    "SSL_CERT_FILE", "SSL_CERT_DIR",
];

/// Stage 1's environment from `vars`: the names above (Windows compares them ignoring case),
/// and `PATH` set to the system's own folders.
pub fn stage_one_environment(vars: impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)>) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let same = |a: &str, b: &str| if cfg!(windows) { a.eq_ignore_ascii_case(b) } else { a == b };
    let mut out: Vec<(std::ffi::OsString, std::ffi::OsString)> =
        vars.filter(|(k, _)| STAGE_ONE_ENVIRONMENT.iter().any(|n| same(&k.to_string_lossy(), n))).collect();
    let path: std::ffi::OsString = if cfg!(windows) {
        out.iter()
            .find(|(k, _)| k.to_string_lossy().eq_ignore_ascii_case("SystemRoot"))
            .map(|(_, v)| Path::new(v).join("System32").into_os_string())
            .unwrap_or_default()
    } else {
        "/usr/bin:/bin".into()
    };
    out.push(("PATH".into(), path));
    out
}

/// `<root>/prelude.lock`, held `exclusive`ly by the prelude's build and shared by cells'.
async fn lock_prelude(root: &Path, exclusive: bool) -> Result<std::fs::File, String> {
    std::fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let path = root.join("prelude.lock");
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    tokio::task::spawn_blocking(move || {
        if exclusive { f.lock() } else { f.lock_shared() }.map(|()| f).map_err(|e| format!("{}: {e}", path.display()))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() }
}

fn last_line(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_owned()
}

impl Builder {
    pub fn new(tc: Toolchain, work: PathBuf) -> Builder {
        Builder { tc, work, launcher: None }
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

    /// Whether stage 1 has run (successfully) for this prelude root in this process.
    pub fn prelude_checked(&self) -> bool {
        prelude_cell(&self.work).initialized()
    }

    /// Stage 1: the prelude, built (or found fresh) once per prelude root and process, under
    /// the root's lock.
    pub async fn prelude(&self) -> Result<Prelude, String> {
        let cell = prelude_cell(&self.work);
        cell.get_or_try_init(|| async {
            let _held = lock_prelude(&self.work, true).await?;
            build_prelude(&self.tc, &self.work).await
        })
        .await
        .cloned()
    }

    /// Stage 2: compile the cell crate in `dir` (its `src/lib.rs`) as `name`, confined. On
    /// success the module is `dir/cell.wasm` and the build's `out/` and `tmp/` are gone.
    pub async fn compile(&self, dir: &Path, name: &str) -> Result<PathBuf, Failure> {
        let prelude = self.prelude().await.map_err(Failure::Other)?;
        // The prelude's files stay as they are while this build reads them.
        let _reading = lock_prelude(&self.work, false).await.map_err(Failure::Other)?;
        let sysroot = self.tc.toolchain_dir().map_err(Failure::Other)?;
        let rustc = sysroot.join("bin").join(exe("rustc"));
        let (out, tmp) = (dir.join("out"), dir.join("tmp"));
        for d in [&out, &tmp] {
            let _ = std::fs::remove_dir_all(d);
        }
        let mut read = vec![dir.to_path_buf()];
        read.extend(prelude.deps.iter().cloned());
        read.extend(prelude.native.iter().cloned());
        let rules = Rules { read, exec: vec![sysroot.clone()], write: vec![out.clone(), tmp.clone()] };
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
            // Linux (ADR-0040): the linker by its path. Found by name, rustc looks it up along
            // PATH itself and stops at the first folder the sandbox doesn't let it read.
            #[cfg(target_os = "linux")]
            if let Some(linker) = linker_in(&sysroot) {
                cmd.arg("-C").arg(format!("linker={}", linker.display()));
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

/// The toolchain's own cell linker, `lib/rustlib/<host>/bin/wasm-component-ld`.
#[cfg(target_os = "linux")]
fn linker_in(sysroot: &Path) -> Option<PathBuf> {
    std::fs::read_dir(sysroot.join("lib/rustlib")).ok()?.flatten().map(|e| e.path().join("bin/wasm-component-ld")).find(|p| p.is_file())
}

/// Stage 1 (see the module docs).
async fn build_prelude(tc: &Toolchain, work: &Path) -> Result<Prelude, String> {
    let guest = prelude_dir(work).map_err(|e| format!("the Rust prelude: {e}"))?;
    let sysroot = tc.toolchain_dir()?;
    let cargo = sysroot.join("bin").join(exe("cargo"));
    let manifest = guest.join("Cargo.toml");
    let command = |args: &[&str]| {
        let mut c = tokio::process::Command::new(&cargo);
        c.env_clear().envs(stage_one_environment(std::env::vars_os()));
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

    /// ADR-0032 SBX-4: stage 1 gets the system's folders, the temporary folder and a proxy,
    /// and nothing else of the app's environment.
    #[test]
    fn stage_one_gets_only_its_variables() {
        let vars = [("ANTHROPIC_API_KEY", "sk-x"), ("TMPDIR", "/t"), ("RUSTFLAGS", "-Zx"), ("CARGO_HOME", "/c"), ("HTTPS_PROXY", "http://p"), ("PATH", "/evil")]
            .map(|(k, v)| (std::ffi::OsString::from(k), std::ffi::OsString::from(v)));
        let env = stage_one_environment(vars.into_iter());
        let names: Vec<String> = env.iter().map(|(k, _)| k.to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["TMPDIR", "HTTPS_PROXY", "PATH"]);
        assert_ne!(env[2].1, "/evil");
    }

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
