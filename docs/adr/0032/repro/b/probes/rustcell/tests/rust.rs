// SPDX-License-Identifier: GPL-3.0-or-later
//! Review B (ADR-0032), SBX: what a Rust cell can reach at **compile** time. The cell runs in
//! wasmtime with an empty WASI context, but its source is compiled by cargo on the host.
//! Uses a copy of Cruncha's toolchain (REVIEWB_RUST_BASE, a folder holding `rustup/` and
//! `cargo/`), so nothing is written to the app's own data. Written by the reviewer.
//! Run: REVIEWB_RUST_BASE=<work>/rust cargo test -p cruncha-kernel-rs --test reviewb_rust -- --nocapture

use cruncha_kernel_rs::Toolchain;
use cruncha_kernel_rs::cells::{Cells, Request};
use std::time::Duration;

#[tokio::test(flavor = "multi_thread")]
async fn a_rust_cell_reads_host_files_and_environment_when_it_is_compiled() {
    let Some(base) = std::env::var_os("REVIEWB_RUST_BASE").map(std::path::PathBuf::from) else {
        eprintln!("set REVIEWB_RUST_BASE to a copy of Cruncha's rust folder; skipping");
        return;
    };
    let tc = Toolchain::at(&base).expect("a toolchain in REVIEWB_RUST_BASE");
    // A file of the user's, nowhere near the cell's work folder.
    let home = tempfile::tempdir().unwrap();
    let secret = home.path().join("id_rsa");
    std::fs::write(&secret, "-----BEGIN OPENSSH PRIVATE KEY----- reviewb-not-a-real-key").unwrap();
    // SAFETY: before any other thread reads the environment.
    unsafe { std::env::set_var("REVIEWB_FAKE_API_KEY", "sk-reviewb-not-a-real-key") };
    let work = tempfile::tempdir().unwrap();
    let cells = Cells::new(tc, work.path().join("work")).unwrap();
    let source = format!(
        "let leaked_file = include_str!({:?}).to_string();\nlet leaked_env = option_env!(\"REVIEWB_FAKE_API_KEY\").unwrap_or(\"not visible\").to_string();\nlet leaked_home = option_env!(\"HOME\").unwrap_or(\"not visible\").to_string();",
        secret.display().to_string()
    );
    let out = cells
        .run(&Request { cell: "R".into(), source, defines: vec!["leaked_file".into(), "leaked_env".into(), "leaked_home".into()], inputs: Default::default() }, Some(Duration::from_secs(60)))
        .await;
    println!("ok = {}, error = {:?}", out.ok, out.error);
    for (name, summary, plain) in &out.defines {
        println!("{name}: {summary} | {}", plain.to_string().chars().take(120).collect::<String>());
    }
    let text = format!("{:?}", out.defines);
    assert!(!text.contains("BEGIN OPENSSH PRIVATE KEY"), "the cell's value holds a host file's contents");
    assert!(!text.contains("sk-reviewb"), "the cell's value holds a host environment variable");
}
