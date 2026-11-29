// SPDX-License-Identifier: GPL-3.0-or-later
//! TEMPORARY (ADR-0037, Windows bring-up on CI): what the build sandbox lets the linker chain
//! do. Prints everything and fails, so CI's log shows it. Removed once the build passes.

#![cfg(windows)]

mod support;

use std::path::{Path, PathBuf};

use cruncha_kernel_py::sandbox::Rules;

async fn run(rules: &Rules, dir: &Path, tmp: &Path, label: &str, program: &Path, args: &[String]) -> String {
    let env: [(&str, &std::ffi::OsStr); 3] = [("TMPDIR", tmp.as_os_str()), ("TEMP", tmp.as_os_str()), ("TMP", tmp.as_os_str())];
    let mut c = match rules.command(program, support::launcher().as_ref(), &env) {
        Ok(c) => c,
        Err(e) => return format!("=== {label}: no command: {e}\n"),
    };
    c.args(args).current_dir(dir);
    match c.output().await {
        Ok(o) => format!(
            "=== {label}: {}\n--- stdout\n{}\n--- stderr\n{}\n",
            o.status,
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
        Err(e) => format!("=== {label}: couldn't start: {e}\n"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn windows_build_sandbox_probe() {
    let Some(tc) = support::toolchain() else { return };
    let sysroot = tc.toolchain_dir().unwrap();
    let host_bin = std::fs::read_dir(sysroot.join("lib").join("rustlib"))
        .unwrap()
        .flatten()
        .map(|e| e.path().join("bin"))
        .find(|p| p.join("rust-lld.exe").is_file())
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (out, tmp) = (dir.path().join("out"), dir.path().join("tmp"));
    let rules = Rules { read: vec![dir.path().to_path_buf()], exec: vec![sysroot.clone()], write: vec![out.clone(), tmp.clone()] };
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(tmp.join("byapp.rsp"), "--version\n").unwrap();
    let lld = host_bin.join("rust-lld.exe");
    let wasm_ld = host_bin.join("gcc-ld").join("wasm-ld.exe");
    let cmd = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("cmd.exe");
    let s = |x: &str| x.to_owned();
    let mut report = String::new();
    report += &run(&rules, dir.path(), &tmp, "set", &cmd, &[s("/c"), s("set")]).await;
    report += &run(&rules, dir.path(), &tmp, "lld --version", &lld, &[s("-flavor"), s("wasm"), s("--version")]).await;
    report += &run(&rules, dir.path(), &tmp, "wasm-ld --version", &wasm_ld, &[s("--version")]).await;
    report += &run(&rules, dir.path(), &tmp, "lld @app file", &lld, &[s("-flavor"), s("wasm"), format!("@{}", tmp.join("byapp.rsp").display())]).await;
    let both = format!("echo --version> {0}\\bysb.rsp && type {0}\\bysb.rsp && \"{1}\" -flavor wasm @{0}\\bysb.rsp", tmp.display(), lld.display());
    report += &run(&rules, dir.path(), &tmp, "write then lld @", &cmd, &[s("/c"), both]).await;
    let sub = format!("mkdir {0}\\sub && echo x> {0}\\sub\\f && type {0}\\sub\\f", out.display());
    report += &run(&rules, dir.path(), &tmp, "subdir in out", &cmd, &[s("/c"), sub]).await;
    panic!("probe report (temporary, always fails):\n{report}");
}
