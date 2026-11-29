// SPDX-License-Identifier: GPL-3.0-or-later
//! A Rust cell's build is confined (ADR-0037; ADR-0032 SBX-3, SBX-9). The review's probe
//! (`docs/adr/0032/repro/b/probes/rustcell`) through `Cells::run`, the app's path; then the build
//! sandbox itself, past the lexical check, through `Builder::compile`; then the cache. Needs
//! Cruncha's Rust toolchain (or `CRUNCHA_TEST_RUST_BASE`); without it the tests say so and pass.

mod support;

use std::time::Duration;

use cruncha_kernel_rs::build::{Builder, Failure};
use cruncha_kernel_rs::cells::{Cells, Request};
use cruncha_kernel_rs::{Runtime, write_cell};

const KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY----- cruncha-test-not-a-real-key";
const API_KEY: &str = "sk-cruncha-test-not-a-real-key";

/// A file of the user's, nowhere near the cell's work folder, and a variable in the app's
/// environment.
fn secrets() -> (tempfile::TempDir, std::path::PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let secret = home.path().join("id_ed25519");
    std::fs::write(&secret, KEY).unwrap();
    // SAFETY: set once, to the same value, before any build starts; nothing reads it in-process.
    unsafe { std::env::set_var("CRUNCHA_TEST_FAKE_API_KEY", API_KEY) };
    (home, secret)
}

fn work(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("cruncha-rust-build-sandbox-{name}"))
}

/// The review's probe, as it was run against 828c1cc: the cell's value held the file and the
/// variable. Now the cell is refused at its line and no value comes back.
#[tokio::test(flavor = "multi_thread")]
async fn the_reviews_probe_gets_no_host_file_or_environment() {
    let Some(tc) = support::toolchain() else { return };
    let (_home, secret) = secrets();
    let cells = Cells::new(tc, work("probe")).unwrap().with_launcher(support::launcher());
    let source = format!(
        "let leaked_file = include_str!({:?}).to_string();\nlet leaked_env = option_env!(\"CRUNCHA_TEST_FAKE_API_KEY\").unwrap_or(\"not visible\").to_string();\nlet leaked_home = option_env!(\"HOME\").unwrap_or(\"not visible\").to_string();",
        secret.display().to_string()
    );
    let defines = vec!["leaked_file".into(), "leaked_env".into(), "leaked_home".into()];
    let out = cells.run(&Request { cell: "R".into(), source, defines, inputs: Default::default() }, Some(Duration::from_secs(60))).await;
    let text = format!("{:?} {:?} {} {}", out.defines, out.error, out.stdout, out.stderr);
    assert!(!text.contains("BEGIN OPENSSH PRIVATE KEY"), "the cell's value holds a host file's contents: {text}");
    assert!(!text.contains(API_KEY), "the cell's value holds a host environment variable: {text}");
    assert!(!out.ok && out.defines.is_empty(), "{out:?}");
    let e = out.error.unwrap();
    assert_eq!((e.kind.as_str(), e.line), ("CompileError", Some(1)), "{e:?}");

    // Each line on its own is refused at its own line too.
    let out = cells
        .run(&Request { cell: "R".into(), source: "let a = 1.0;\nlet k = option_env!(\"HOME\");".into(), defines: vec!["a".into(), "k".into()], ..Default::default() }, None)
        .await;
    assert_eq!(out.error.map(|e| (e.kind, e.line)), Some(("CompileError".into(), Some(2))));
}

/// Past the lexical check: the compiler itself can't read the file, and sees no environment.
#[tokio::test(flavor = "multi_thread")]
async fn the_build_sandbox_holds_without_the_lexical_check() {
    let Some(tc) = support::toolchain() else { return };
    let (home, secret) = secrets();
    let builder = Builder::new(tc, work("raw")).with_launcher(support::launcher());
    let dir = tempfile::tempdir().unwrap();

    // A file outside the toolchain, the prelude and the cell's folder: rustc can't read it.
    for (name, item) in [
        ("include_str", format!("const LEAK: &str = include_str!({:?});", secret.display().to_string())),
        ("include_bytes", format!("const LEAK: &[u8] = include_bytes!({:?});", secret.display().to_string())),
        ("path", format!("#[path = {:?}]\nmod leak;", secret.display().to_string())),
        ("listing", format!("const LEAK: &str = include_str!({:?});", home.path().join("nope").display().to_string())),
    ] {
        let cell = dir.path().join(name);
        write_cell(&cell, &format!("{item}\n{}", EXPORT)).unwrap();
        match builder.compile(&cell, &format!("leak_{name}")).await {
            Err(Failure::Diagnostics(d)) => {
                let text = serde_json::to_string(&d).unwrap();
                assert!(!text.contains("BEGIN OPENSSH"), "{text}");
                let lower = text.to_lowercase();
                assert!(
                    ["not permitted", "permission denied", "access is denied", "os error"].iter().any(|w| lower.contains(w)),
                    "{name}: {text}"
                );
            }
            other => panic!("{name}: the build read a file outside the sandbox: {other:?}"),
        }
    }

    // The environment: nothing of the app's reaches `option_env!`.
    let cell = dir.path().join("env");
    let src = "const KEY: Option<&str> = option_env!(\"CRUNCHA_TEST_FAKE_API_KEY\");\nconst HOME: Option<&str> = option_env!(\"HOME\");\n\
               const USER: Option<&str> = option_env!(\"USER\");\n"
        .to_owned()
        + &EXPORT.replace("Ok(\"ok\".into())", "Ok(format!(\"{:?} {:?} {:?}\", KEY, HOME, USER))");
    write_cell(&cell, &src).unwrap();
    let wasm = builder.compile(&cell, "leak_env").await.unwrap();
    assert!(!dir.path().join("env/out").exists() && !dir.path().join("env/tmp").exists(), "the build's folders are removed");
    let rt = Runtime::new().unwrap();
    let mut c = rt.instantiate(&rt.compile(&wasm).unwrap()).unwrap();
    assert_eq!(c.run("").unwrap(), Ok("None None None".into()));
}

/// The cache holds modules, never machine code: an unchanged cell in a new session is compiled
/// again from its `.wasm` (SBX-9), and a damaged module is rebuilt, not loaded.
#[tokio::test(flavor = "multi_thread")]
async fn cached_cells_are_wasm_rebuilt_when_damaged() {
    let Some(tc) = support::toolchain() else { return };
    let work = work("cache");
    // The work folder outlives a test run (the prelude's build is kept), and a changed prelude
    // gives the same cell a new folder: start with no cached cells, so the one found is this run's.
    let _ = std::fs::remove_dir_all(work.join("cells"));
    let req = Request { cell: "R".into(), source: "let y = 6.0 * 7.0;".into(), defines: vec!["y".into()], ..Default::default() };
    let value = |o: &cruncha_kernel_rs::cells::Outcome| o.defines.first().map(|d| d.2["value"]["value"].clone());
    let first = Cells::new(tc.clone(), work.clone()).unwrap().with_launcher(support::launcher());
    let r = first.run(&req, None).await;
    assert!(r.ok, "{:?}", r.error);
    assert_eq!(value(&r), Some(serde_json::json!(42.0)));

    let mut files = Vec::new();
    fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if e.path().is_dir() { walk(&e.path(), out) } else { out.push(e.path()) }
        }
    }
    walk(&work.join("cells"), &mut files);
    assert!(!files.iter().any(|f| f.extension().is_some_and(|x| x == "cwasm")), "no machine code on disk: {files:?}");
    let module = files.iter().find(|f| f.file_name().is_some_and(|n| n == "cell.wasm")).expect("the module is cached").clone();

    // A new session: compiled from the module, no build.
    let second = Cells::new(tc.clone(), work.clone()).unwrap().with_launcher(support::launcher());
    let r = second.run(&req, None).await;
    assert!(r.ok && r.compile_ms < 2000.0, "{} {:?}", r.compile_ms, r.error);

    // Damaged on disk: rebuilt, and the right answer again.
    std::fs::write(&module, b"\0asm garbage").unwrap();
    let third = Cells::new(tc, work).unwrap().with_launcher(support::launcher());
    let r = third.run(&req, None).await;
    assert!(r.ok, "{:?}", r.error);
    assert_eq!(value(&r), Some(serde_json::json!(42.0)));
    assert!(std::fs::read(&module).unwrap().len() > 1000, "rebuilt in place");
}

const EXPORT: &str = r#"
struct C;

impl Guest for C {
    fn run(_inputs: String) -> Result<String, String> {
        Ok("ok".into())
    }
    fn scalar(x: f64) -> f64 { x }
    fn sum(xs: Vec<f64>) -> f64 { xs.iter().sum() }
}

cruncha_prelude::bindings::export_cell!(C with_types_in cruncha_prelude::bindings);
"#;
