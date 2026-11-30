// SPDX-License-Identifier: GPL-3.0-or-later
//! A Rust cell's build is confined (ADR-0037; ADR-0032 SBX-3, SBX-9). The review's probe
//! (`docs/adr/0032/repro/b/probes/rustcell`) through `Cells::run`, the app's path; then the build
//! sandbox itself, past the lexical check, through `Builder::compile`; then the cache, damaged
//! and shared. Needs Cruncha's Rust toolchain (or `CRUNCHA_TEST_RUST_BASE`); without it the tests
//! say so and pass. Every test has a fresh cell cache; the prelude's build is shared.

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use cruncha_kernel_rs::build::{Builder, Failure};
use cruncha_kernel_rs::cells::{Outcome, Request};
use cruncha_kernel_rs::{Runtime, write_cell};

const KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY----- cruncha-test-not-a-real-key";
const API_KEY: &str = "sk-cruncha-test-not-a-real-key";

/// A file of the user's, nowhere near the cell's work folder, and a variable in the app's
/// environment.
fn secrets() -> (tempfile::TempDir, PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let secret = home.path().join("id_ed25519");
    std::fs::write(&secret, KEY).unwrap();
    // SAFETY: set once, to the same value, before any build starts; nothing reads it in-process.
    unsafe { std::env::set_var("CRUNCHA_TEST_FAKE_API_KEY", API_KEY) };
    (home, secret)
}

/// The review's probe, as it was run against 828c1cc: the cell's value held the file and the
/// variable. Now the cell is refused at its line and no value comes back.
#[tokio::test(flavor = "multi_thread")]
async fn the_reviews_probe_gets_no_host_file_or_environment() {
    let Some(tc) = support::toolchain() else { return };
    let (_home, secret) = secrets();
    let (_cache, cells) = support::cells(&tc).await;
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
    let builder = Builder::new(tc, support::prelude_root()).with_launcher(support::launcher());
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

fn req() -> Request {
    Request { cell: "R".into(), source: "let y = 6.0 * 7.0;".into(), defines: vec!["y".into()], ..Default::default() }
}

fn value(o: &Outcome) -> Option<serde_json::Value> {
    o.defines.first().map(|d| d.2["value"]["value"].clone())
}

fn files(d: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        if e.path().is_dir() { files(&e.path(), out) } else { out.push(e.path()) }
    }
}

/// A valid module: wasmtime compiles it.
fn valid(module: &Path) -> bool {
    Runtime::new().unwrap().compile(module).is_ok()
}

/// The cell's folder in a cache that holds only it.
fn only_cell(work: &Path) -> PathBuf {
    let dirs: Vec<PathBuf> = std::fs::read_dir(work.join("cells")).unwrap().flatten().map(|e| e.path()).collect();
    assert_eq!(dirs.len(), 1, "{dirs:?}");
    dirs[0].clone()
}

/// The cache holds modules, never machine code: an unchanged cell in a new session is compiled
/// again from its `.wasm` (SBX-9), and a damaged module is rebuilt and replaced, not loaded.
/// Each damaged state is set up in a fresh cache before its first session.
#[tokio::test(flavor = "multi_thread")]
async fn cached_cells_are_wasm_rebuilt_when_damaged() {
    let Some(tc) = support::toolchain() else { return };
    let (cache, first) = support::cells(&tc).await;
    let r = first.run(&req(), None).await;
    assert!(r.ok, "{:?}", r.error);
    assert_eq!(value(&r), Some(serde_json::json!(42.0)));
    let dir = only_cell(cache.path());
    let mut all = Vec::new();
    files(&cache.path().join("cells"), &mut all);
    assert!(!all.iter().any(|f| f.extension().is_some_and(|x| x == "cwasm")), "no machine code on disk: {all:?}");
    assert_eq!(all, [dir.join("cell.wasm")], "only the module is kept: {all:?}");
    let good = std::fs::read(dir.join("cell.wasm")).unwrap();

    // A new session: compiled from the module, no build.
    let r = support::fresh(&tc, cache.path()).run(&req(), None).await;
    assert!(r.ok && r.compile_ms < 2000.0, "{} {:?}", r.compile_ms, r.error);

    let name = dir.file_name().unwrap().to_owned();
    type Damage<'a> = Box<dyn Fn(&Path) + 'a>;
    let damaged: [(&str, Damage); 3] = [
        ("garbage", Box::new(|d: &Path| std::fs::write(d.join("cell.wasm"), b"\0asm garbage").unwrap())),
        ("truncated", Box::new(|d: &Path| std::fs::write(d.join("cell.wasm"), &good[..good.len() / 2]).unwrap())),
        (
            "missing, other files left",
            Box::new(|d: &Path| {
                for sub in ["src", "out", "tmp", ".build-1-2-3/src", ".build-1-2-3/out"] {
                    std::fs::create_dir_all(d.join(sub)).unwrap();
                }
                std::fs::write(d.join("src/lib.rs"), "not the cell").unwrap();
                std::fs::write(d.join("out/cell_x.wasm"), b"stale").unwrap();
                std::fs::write(d.join(".build-1-2-3/src/lib.rs"), "fn broken(").unwrap();
            }),
        ),
    ];
    for (what, damage) in damaged {
        let cache = tempfile::tempdir().unwrap();
        let d = cache.path().join("cells").join(&name);
        std::fs::create_dir_all(&d).unwrap();
        damage(&d);
        let r = support::fresh(&tc, cache.path()).run(&req(), None).await;
        assert!(r.ok, "{what}: {:?}", r.error);
        assert_eq!(value(&r), Some(serde_json::json!(42.0)), "{what}");
        assert!(valid(&d.join("cell.wasm")), "{what}: the module on disk is rebuilt and valid");
        // A later session loads it.
        let again = support::fresh(&tc, cache.path()).run(&req(), None).await;
        assert!(again.ok && value(&again) == Some(serde_json::json!(42.0)), "{what}: {:?}", again.error);
    }
}

/// Sessions sharing a cache build the same cell at once (as the app's sessions and the app's
/// tests do): every run succeeds, and the cache ends with one valid module and no build folder.
#[tokio::test(flavor = "multi_thread")]
async fn sessions_build_the_same_cell_at_once() {
    let Some(tc) = support::toolchain() else { return };
    let (cache, a) = support::cells(&tc).await;
    let b = support::fresh(&tc, cache.path());
    let c = support::fresh(&tc, cache.path());
    let req = Request { source: "let y = 6.0 * 7.0 + 0.0;".into(), ..req() };
    let (ra, rb, rc) = tokio::join!(a.run(&req, None), b.run(&req, None), c.run(&req, None));
    for r in [&ra, &rb, &rc] {
        assert!(r.ok, "{:?}", r.error);
        assert_eq!(value(r), Some(serde_json::json!(42.0)));
    }
    let dir = only_cell(cache.path());
    let mut all = Vec::new();
    files(&dir, &mut all);
    assert_eq!(all, [dir.join("cell.wasm")], "no build folder is left: {all:?}");
    assert!(valid(&dir.join("cell.wasm")));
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

/// Linux (ADR-0040): the toolchain's linker starts inside the build sandbox, as rustc starts it.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn the_linker_starts_in_the_build_sandbox() {
    use cruncha_kernel_py::sandbox::{Rules, linux::elf_interpreter};
    let Some(tc) = support::toolchain() else { return };
    let sysroot = tc.toolchain_dir().unwrap();
    let bin = sysroot.join("lib/rustlib/x86_64-unknown-linux-gnu/bin");
    let linker = bin.join("wasm-component-ld");
    let rustc = sysroot.join("bin/rustc");
    println!("rustc {:?} loader {:?}", std::fs::canonicalize(&rustc), elf_interpreter(&rustc));
    println!("linker {:?} loader {:?}", std::fs::canonicalize(&linker), elf_interpreter(&linker));
    for e in std::fs::read_dir(&bin).unwrap().flatten() {
        println!("  {:?} {:?}", e.path(), e.metadata().map(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions())));
    }
    let out = tempfile::tempdir().unwrap();
    let rules = Rules { read: vec![], exec: vec![sysroot.clone(), "/bin".into(), "/usr/bin".into()], write: vec![out.path().join("w")] };
    // First hop: the linker is the program.
    let o = rules.command(&linker, None, &[]).unwrap().arg("--version").output().await.unwrap();
    println!("first hop: {o:?}");
    // Second hop: started by a program in the sandbox, as rustc starts it.
    let o = rules.command(std::path::Path::new("/bin/sh"), None, &[]).unwrap().arg("-c").arg(format!("{} --version; echo rc=$?", linker.display())).output().await.unwrap();
    println!("second hop: {o:?}");
    assert!(String::from_utf8_lossy(&o.stdout).contains("rc=0"), "{o:?}");
    // By PATH, as rustc names it.
    let path = format!("PATH={}:/usr/bin:/bin", bin.display());
    let o = rules.command(std::path::Path::new("/usr/bin/env"), None, &[]).unwrap().args([path.as_str(), "wasm-component-ld", "--version"]).output().await.unwrap();
    println!("env by PATH: {o:?}");
    // rustc itself, linking a tiny module, with the linker by name and by path.
    let src = out.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("lib.rs"), "#[unsafe(no_mangle)] pub extern \"C\" fn f() -> i32 { 1 }\n").unwrap();
    for linker_arg in [None, Some(format!("linker={}", linker.display()))] {
        let rules = Rules { read: vec![src.clone()], exec: vec![sysroot.clone()], write: vec![out.path().join("o"), out.path().join("t")] };
        let t = out.path().join("t");
        let mut c = rules.command(&rustc, None, &[("TMPDIR", t.as_os_str())]).unwrap();
        c.args(["--crate-type", "cdylib", "--target", "wasm32-wasip2", "--out-dir"]).arg(out.path().join("o")).arg(src.join("lib.rs"));
        if let Some(l) = &linker_arg {
            c.args(["-C", l]);
        }
        let o = c.output().await.unwrap();
        println!("rustc ({linker_arg:?}): {} {}", o.status, String::from_utf8_lossy(&o.stderr).chars().take(1500).collect::<String>());
    }
}
