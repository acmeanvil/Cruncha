// SPDX-License-Identifier: GPL-3.0-or-later
//! Spike S5, with the confined build (ADR-0037): how long a Rust cell takes to compile, load
//! and call.
//!
//!     cargo run -p cruncha-kernel-rs --release --example rs_bench -- <work dir>
//!
//! Uses Cruncha's toolchain (`CRUNCHA_RUST_BASE`, or `Toolchain::default_base()`). `<work dir>`
//! is emptied first. Steps:
//! 1. the prelude (stage 1): cold (empty target directory: the prelude, wit-bindgen and
//!    serde_json compile), then fresh (a new session's no-op check);
//! 2. a cell (stage 2, one sandboxed `rustc`): the first build, then warm builds after edits;
//! 3. an unchanged cell in a new session (Cranelift from the cached `.wasm`), and in the same one;
//! 4. calls: no data, a 100k-element array, the JSON `run` with two inputs.

use std::time::Instant;

use cruncha_kernel_rs::Runtime;
use cruncha_kernel_rs::Toolchain;
use cruncha_kernel_rs::build::Builder;
use cruncha_kernel_rs::cells::{Cells, Request};
use serde_json::json;

const EXPORTS: &str = r#"
struct C;

impl Guest for C {
    fn run(inputs: String) -> Result<String, String> {
        let v: Value = serde_json::from_str(&inputs).map_err(|e| e.to_string())?;
        let w = v["w"].as_f64().ok_or("w")?;
        let l = v["L"].as_f64().ok_or("L")?;
        Ok(json!({ "M": w * l * l / 8.0 * SCALE }).to_string())
    }
    fn scalar(x: f64) -> f64 {
        x * 2.0 + SCALE
    }
    fn sum(xs: Vec<f64>) -> f64 {
        xs.iter().sum()
    }
}

const SCALE: f64 = 1.0;

cruncha_prelude::bindings::export_cell!(C with_types_in cruncha_prelude::bindings);
"#;

fn ms(d: std::time::Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn cell(source: &str) -> Request {
    Request { cell: "bench".into(), source: source.into(), defines: vec!["M".into()], ..Default::default() }
}

#[tokio::main(flavor = "multi_thread")]
async fn main() -> wasmtime::Result<()> {
    let work = std::path::PathBuf::from(std::env::args().nth(1).expect("usage: rs_bench <work dir>"));
    let _ = std::fs::remove_dir_all(&work);
    let base = std::env::var_os("CRUNCHA_RUST_BASE").map(Into::into).or_else(Toolchain::default_base).unwrap();
    let tc = Toolchain::at(&base).expect("Cruncha's Rust toolchain isn't set up");
    let launcher = cfg!(windows).then(|| cruncha_kernel_py::sandbox::Launcher {
        // `target/<profile>/examples/rs_bench.exe` → `target/<profile>/cruncha-build-sandbox.exe`.
        program: std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().join("cruncha-build-sandbox.exe"),
        args: vec![],
    });

    let t = Instant::now();
    let cells = Cells::new(tc.clone(), work.clone())?.with_launcher(launcher.clone());
    cells.prelude().await.map_err(wasmtime::Error::msg)?;
    println!("prelude, cold (deps compile):          {:.1} s", t.elapsed().as_secs_f64());
    let t = Instant::now();
    Cells::new(tc.clone(), work.clone())?.prelude().await.map_err(wasmtime::Error::msg)?;
    println!("prelude, fresh (a new session):        {:.0} ms", ms(t.elapsed()));

    let src = |i: u32| format!("let M = 1.5 * 20.0 * 20.0 / 8.0 * 1.{i};");
    let r = cells.run(&cell(&src(0)), None).await;
    assert!(r.ok, "{:?}", r.error);
    println!("first cell build, sandboxed:           {:.0} ms", r.compile_ms);
    for i in 1..=4 {
        let r = cells.run(&cell(&src(i)), None).await;
        assert!(r.ok, "{:?}", r.error);
        println!("warm build after an edit, sandboxed:   {:.0} ms (run {:.2} ms)", r.compile_ms, r.run_ms);
    }
    let next = Cells::new(tc.clone(), work.clone())?.with_launcher(launcher.clone());
    let r = next.run(&cell(&src(2)), None).await;
    println!("unchanged cell, new session (Cranelift from .wasm): {:.0} ms", r.compile_ms);
    let r = next.run(&cell(&src(2)), None).await;
    println!("unchanged cell, same session:          {:.3} ms", r.compile_ms);

    // Calls, on a hand-written cell crate built the same way.
    let dir = work.join("bench_exports");
    cruncha_kernel_rs::write_cell(&dir, EXPORTS)?;
    let builder = Builder::new(tc, work.clone()).with_launcher(launcher);
    let t = Instant::now();
    let wasm = builder.compile(&dir, "bench_exports").await.map_err(|e| wasmtime::Error::msg(format!("{e:?}")))?;
    println!("hand-written crate, sandboxed build:   {:.0} ms", ms(t.elapsed()));
    println!("component size (release):              {:.0} KB", std::fs::metadata(&wasm)?.len() as f64 / 1024.0);
    let rt = Runtime::new()?;
    let t = Instant::now();
    let component = rt.compile(&wasm)?;
    println!("Cranelift compile of the component:    {:.0} ms", ms(t.elapsed()));
    let t = Instant::now();
    let mut c = rt.instantiate(&component)?;
    println!("instantiate:                           {:.2} ms", ms(t.elapsed()));
    assert_eq!(c.scalar(3.0)?, 7.0);
    let n = 100_000;
    let t = Instant::now();
    let mut acc = 0.0;
    for i in 0..n {
        acc += c.scalar(i as f64)?;
    }
    println!("call, no data (avg of {n}):         {:.2} µs  (checksum {acc})", ms(t.elapsed()) * 1e3 / n as f64);
    let xs: Vec<f64> = (0..100_000).map(|i| i as f64).collect();
    let n = 200;
    let t = Instant::now();
    for _ in 0..n {
        assert_eq!(c.sum(&xs)?, 4_999_950_000.0);
    }
    println!("call with 100k f64 (avg of {n}):        {:.3} ms", ms(t.elapsed()) / n as f64);
    let inputs = json!({"w": 1.5, "L": 20.0}).to_string();
    assert_eq!(c.run(&inputs)?, Ok(r#"{"M":75.0}"#.into()));
    let n = 20_000;
    let t = Instant::now();
    for _ in 0..n {
        c.run(&inputs)?.unwrap();
    }
    println!("run, JSON with two inputs (avg {n}):   {:.2} µs", ms(t.elapsed()) * 1e3 / n as f64);
    Ok(())
}
