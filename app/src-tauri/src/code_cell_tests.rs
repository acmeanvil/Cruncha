// SPDX-License-Identifier: GPL-3.0-or-later
//! Code cells compute from what the document shows (ADR-0032, package 6): a Python cell gets
//! the upstream values whose hashes are in its input hash (ENG-1), runs after a reopen
//! (ENG-2), Run runs it (ENG-3), and "not run on this computer" doesn't rest on a host name
//! (AGENT-3). Started from reviewer A's `review_a` tests (`docs/adr/0032/repro/a/in-tree`).
//! The Python tests need the environment and the Rust ones Cruncha's toolchain; each skips
//! without it.

use std::collections::HashMap;
use std::path::PathBuf;

use cruncha_store::{Cell, CellKind, RunRecord, RunStatus, Store};

use crate::engine::{CellResult, PyState};
use crate::session::{At, ChangeView, Session};

fn python_base() -> Option<PathBuf> {
    let base = cruncha_kernel_py::env::test_base()?;
    cruncha_kernel_py::env::ready(&base, crate::python::LOCK).map(|_| base)
}
fn rust_base() -> Option<PathBuf> {
    crate::session::test_rust_base()
}
fn worker() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../python"))
}
fn cell(kind: CellKind, id: &str, key: &str, src: &str) -> Cell {
    let mut c = Cell::new(kind, key, src);
    c.id = id.into();
    c
}
fn up(c: Cell) -> ChangeView {
    ChangeView::Upsert { cell: c }
}
fn state(r: &HashMap<String, CellResult>, id: &str) -> Option<PyState> {
    r.get(id).and_then(|c| c.python.as_ref()).map(|p| p.state)
}
fn stored(r: &HashMap<String, CellResult>, id: &str) -> bool {
    r[id].python.as_ref().is_some_and(|p| p.stored.is_some())
}
fn value(r: &HashMap<String, CellResult>, id: &str, name: &str) -> String {
    r[id].values.iter().find(|v| v.name == name).map(|v| v.tex.clone()).unwrap_or_default()
}
/// Poll until every code cell in `ids` is in a final state (as the window would see it).
async fn settle(session: &mut Session, ids: &[&str]) -> HashMap<String, CellResult> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
    loop {
        let r = session.results(&At::default()).await.unwrap();
        let fin = ids.iter().all(|id| !matches!(state(&r, id), Some(PyState::Queued | PyState::Starting | PyState::Running) | None));
        if fin {
            return r;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "cells never settled: {:?}",
            ids.iter().map(|i| state(&r, i)).collect::<Vec<_>>()
        );
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
}
/// Open `path` again in `session`; on failure, say which processes hold its `.lock`.
async fn reopen(session: &mut Session, path: &std::path::Path) {
    if let Err(e) = session.open(path).await {
        let holders = std::process::Command::new("lsof").arg(path.join(".lock")).output();
        let holders = holders.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        panic!("reopening {} failed: {e}\nholders of .lock: {holders:?}", path.display());
    }
}

/// ENG-1: a Python cell that reads another Python cell's value computes with the value the
/// document shows for it. Here A's shown outcome comes from the stored results (ADR-0018)
/// while the worker still holds A's value from a later run with other inputs.
#[tokio::test(flavor = "multi_thread")]
async fn a_python_cell_reads_the_upstream_value_the_document_shows() {
    let Some(base) = python_base() else {
        cruncha_kernel_py::env::test_skip("no Python environment");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::new(None).with_python(base, worker());
    session.create(&dir.path().join("stale.cruncha")).await.unwrap();
    session
        .commit(
            vec![
                up(cell(CellKind::Calc, "X", "a0", "x = 1")),
                up(cell(CellKind::Python, "A", "a1", "a = x * 2")),
                up(cell(CellKind::Python, "B", "a2", "b = a + 1")),
            ],
            "start",
        )
        .await
        .unwrap();
    session.run_python(None).await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    assert_eq!((state(&r, "A"), state(&r, "B")), (Some(PyState::Done), Some(PyState::Done)), "{:?}", r["B"]);
    assert_eq!(value(&r, "B", "b"), "3", "x = 1: b = 1·2 + 1");

    // x = 2: both re-run on their own (approved sources, inputs changed). The worker now holds a = 4.
    session.commit(vec![up(cell(CellKind::Calc, "X", "a0", "x = 2"))], "x = 2").await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    assert_eq!(value(&r, "B", "b"), "5", "x = 2: b = 2·2 + 1");

    // Back to x = 1: A and B are shown from their stored runs (a = 2, b = 3); nothing runs.
    session.commit(vec![up(cell(CellKind::Calc, "X", "a0", "x = 1"))], "x = 1 again").await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    assert_eq!(value(&r, "A", "a"), "2");
    assert!(stored(&r, "A") && stored(&r, "B"), "both from the stored results");

    // The user edits B and runs it. The document shows a = 2, so b must be 2 + 10 = 12.
    session.commit(vec![up(cell(CellKind::Python, "B", "a2", "b = a + 10"))], "edit B").await.unwrap();
    session.run_python(Some(vec!["B".into()])).await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    let (a, b) = (value(&r, "A", "a"), value(&r, "B", "b"));
    assert_eq!(state(&r, "B"), Some(PyState::Done), "{:?}", r["B"]);
    assert_eq!((a.as_str(), b.as_str()), ("2", "12"), "B was computed from a value the document doesn't show");

    // What was stored for B is right too: reopened elsewhere, it shows 12.
    session.close_all().await;
    let mut session = Session::new(None).with_python(python_base().unwrap(), worker());
    session.open(&dir.path().join("stale.cruncha")).await.unwrap();
    let r = session.results(&At::default()).await.unwrap();
    assert_eq!(value(&r, "B", "b"), "12");
    session.close_all().await;
}

/// ENG-2: after reopening, an upstream Python cell is shown from stored results and the
/// worker is fresh. Editing and running a downstream Python cell works: the upstream cell
/// runs again first, in the worker.
#[tokio::test(flavor = "multi_thread")]
async fn a_downstream_python_cell_runs_after_reopening() {
    let Some(base) = python_base() else {
        cruncha_kernel_py::env::test_skip("no Python environment");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reopen.cruncha");
    let mut session = Session::new(None).with_python(base.clone(), worker());
    session.create(&path).await.unwrap();
    session
        .commit(
            vec![
                up(cell(CellKind::Calc, "X", "a0", "x = 1")),
                up(cell(CellKind::Python, "A", "a1", "a = x * 2")),
                up(cell(CellKind::Python, "B", "a2", "b = a + 1")),
            ],
            "start",
        )
        .await
        .unwrap();
    session.run_python(None).await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    assert_eq!(state(&r, "B"), Some(PyState::Done), "{:?}", r["B"]);
    session.close_all().await;

    let mut session = Session::new(None).with_python(base, worker());
    reopen(&mut session, &path).await;
    session.trust_document(true).await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    assert!(stored(&r, "A") && stored(&r, "B"), "reopened: both from the stored results, nothing ran");
    session.commit(vec![up(cell(CellKind::Python, "B", "a2", "b = a + 10"))], "edit B").await.unwrap();
    session.run_python(Some(vec!["B".into()])).await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    assert_eq!(state(&r, "B"), Some(PyState::Done), "B after edit + Run: {:?} {:?}", r["B"].error, r["B"].python);
    assert_eq!(value(&r, "B", "b"), "12");
    assert!(!stored(&r, "A"), "A ran again in the worker, for B");
    session.close_all().await;
}

/// ENG-3: "Run" on a cell that already ran runs it again (`run_python`: "They run even if
/// nothing changed"), even when a stored result matches its inputs.
#[tokio::test(flavor = "multi_thread")]
async fn run_runs_a_cell_again() {
    let Some(base) = python_base() else {
        cruncha_kernel_py::env::test_skip("no Python environment");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::new(None).with_python(base, worker());
    session.create(&dir.path().join("rerun.cruncha")).await.unwrap();
    session
        .commit(vec![up(cell(CellKind::Python, "R", "a0", "import random\nr = random.random()"))], "start")
        .await
        .unwrap();
    session.run_python(None).await.unwrap();
    let r1 = settle(&mut session, &["R"]).await;
    assert_eq!(state(&r1, "R"), Some(PyState::Done), "{:?}", r1["R"]);
    let first = value(&r1, "R", "r");
    session.run_python(Some(vec!["R".into()])).await.unwrap();
    let r2 = settle(&mut session, &["R"]).await;
    let second = value(&r2, "R", "r");
    assert!(
        !stored(&r2, "R") && first != second,
        "Run did not run the cell: the stored result of the first run was shown again ({first})"
    );
    session.close_all().await;
}

/// ENG-3 for Rust cells, which share the run path: Run runs a Rust cell again even though
/// its stored result matches.
#[tokio::test(flavor = "multi_thread")]
async fn run_runs_a_rust_cell_again() {
    let Some(base) = rust_base() else {
        cruncha_kernel_py::env::test_skip("no Rust toolchain");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::new(None).with_test_rust(base).await;
    session.create(&dir.path().join("rust.cruncha")).await.unwrap();
    session
        .commit(vec![up(cell(CellKind::Calc, "L", "a0", "L = 2")), up(cell(CellKind::Rust, "R", "a1", "let y = L * 3.0;"))], "start")
        .await
        .unwrap();
    session.run_python(None).await.unwrap();
    let r = settle(&mut session, &["R"]).await;
    assert_eq!(state(&r, "R"), Some(PyState::Done), "{:?}", r["R"]);
    session.flush_results().await.unwrap();
    assert!(session.info().await.unwrap().results_bytes > 0, "its run is stored");
    session.run_python(Some(vec!["R".into()])).await.unwrap();
    let r = settle(&mut session, &["R"]).await;
    assert_eq!(state(&r, "R"), Some(PyState::Done));
    assert!(!stored(&r, "R"), "it ran; its stored result wasn't shown instead");
    assert_eq!(value(&r, "R", "y"), "6");
    session.close_all().await;
}

/// ENG-1's sibling between languages: a Rust cell reading a Python cell's value gets the
/// value the document shows (sent as `Plain`), also when that comes from the stored results.
#[tokio::test(flavor = "multi_thread")]
async fn a_rust_cell_reads_the_python_value_the_document_shows() {
    let (Some(py), Some(rs)) = (python_base(), rust_base()) else {
        cruncha_kernel_py::env::test_skip("no Python environment or Rust toolchain");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::new(None).with_python(py, worker()).with_test_rust(rs).await;
    session.create(&dir.path().join("mixed.cruncha")).await.unwrap();
    session
        .commit(
            vec![
                up(cell(CellKind::Calc, "X", "a0", "x = 1")),
                up(cell(CellKind::Python, "A", "a1", "a = x * 2")),
                up(cell(CellKind::Rust, "R", "a2", "let r = a + 1.0;")),
            ],
            "start",
        )
        .await
        .unwrap();
    session.run_python(None).await.unwrap();
    settle(&mut session, &["A", "R"]).await;
    session.commit(vec![up(cell(CellKind::Calc, "X", "a0", "x = 2"))], "x = 2").await.unwrap();
    settle(&mut session, &["A", "R"]).await;
    session.commit(vec![up(cell(CellKind::Calc, "X", "a0", "x = 1"))], "x = 1").await.unwrap();
    let r = settle(&mut session, &["A", "R"]).await;
    assert!(stored(&r, "A"));
    session.commit(vec![up(cell(CellKind::Rust, "R", "a2", "let r = a + 10.0;"))], "edit R").await.unwrap();
    session.run_python(Some(vec!["R".into()])).await.unwrap();
    let r = settle(&mut session, &["A", "R"]).await;
    assert_eq!(state(&r, "R"), Some(PyState::Done), "{:?}", r["R"]);
    assert_eq!((value(&r, "A", "a"), value(&r, "R", "r")), ("2".into(), "12".into()));
    session.close_all().await;
}

/// AGENT-3: a row someone wrote into the document's results, naming this computer, is "not
/// run on this computer"; a row this installation stored is not.
#[tokio::test(flavor = "multi_thread")]
async fn a_stored_result_this_installation_did_not_store_is_not_run_here() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("returned.cruncha");
    let prefs = dir.path().join("prefs").join("preferences.json");
    let mut session = Session::new(Some(prefs.clone()));
    session.create(&path).await.unwrap();
    session
        .commit(vec![up(cell(CellKind::Calc, "L", "a0", "L = 2")), up(cell(CellKind::Python, "PY", "a1", "M_max = L * 3"))], "start")
        .await
        .unwrap();
    // Python isn't set up here, so the cell's names are the ones the editor gave: none.
    // Give the engine the scan and read the key it looks up.
    let key = {
        let doc = session.engine_for_tests();
        let mut e = doc.lock().unwrap();
        e.set_py_names("M_max = L * 3", crate::engine::PyNames { defines: vec!["M_max".into()], reads: vec!["L".into()], ..Default::default() });
        let cells = vec![cell(CellKind::Calc, "L", "a0", "L = 2"), cell(CellKind::Python, "PY", "a1", "M_max = L * 3")];
        e.evaluate(&cells).keys["PY"].clone()
    };
    let me = crate::stored::this_computer(&crate::session::local_actor());
    let row = |at_us: i64, summary: &str| RunRecord {
        cell_id: "PY".into(),
        input_hash: key.key.clone(),
        base_hash: Some(key.base.clone()),
        status: RunStatus::Done,
        values: serde_json::json!([{ "name": "M_max", "summary": summary, "plain": {"type": "unsupported", "kind": "x", "summary": summary} }]),
        outputs: serde_json::json!([]),
        stdout: String::new(),
        stderr: String::new(),
        error: None,
        duration_ms: 1,
        env: String::new(),
        computed_at_us: at_us,
        computed_by: me.clone(),
        doc_version: 1,
    };
    session.close_all().await;

    // Someone else writes a row naming this computer.
    {
        let mut store = Store::open(&path).await.unwrap();
        store.put_results(vec![row(1, "126.75 kip·ft")], "user:forger").await.unwrap();
        drop(store);
    }
    let mut session = Session::new(Some(prefs.clone()));
    reopen(&mut session, &path).await;
    session.engine_for_tests().lock().unwrap().set_py_names(
        "M_max = L * 3",
        crate::engine::PyNames { defines: vec!["M_max".into()], reads: vec!["L".into()], ..Default::default() },
    );
    let r = session.results(&At::default()).await.unwrap();
    let from = r["PY"].python.as_ref().unwrap().stored.clone().expect("shown from the stored results");
    assert_eq!(from.by, me, "the row names this computer");
    assert!(from.elsewhere, "but this installation didn't store it");
    session.close_all().await;

    // A row this installation stored (through the engine, as a run is) is run here, also
    // after a restart, which reads the list from beside the preferences.
    let mut session = Session::new(Some(prefs.clone()));
    reopen(&mut session, &path).await;
    {
        let doc = session.engine_for_tests();
        let mut e = doc.lock().unwrap();
        e.set_py_names("M_max = L * 3", crate::engine::PyNames { defines: vec!["M_max".into()], reads: vec!["L".into()], ..Default::default() });
        e.push_unstored_for_tests(row(2, "6"));
    }
    assert_eq!(session.flush_results().await.unwrap(), 1);
    session.close_all().await;
    let mut session = Session::new(Some(prefs));
    reopen(&mut session, &path).await;
    session.engine_for_tests().lock().unwrap().set_py_names(
        "M_max = L * 3",
        crate::engine::PyNames { defines: vec!["M_max".into()], reads: vec!["L".into()], ..Default::default() },
    );
    let r = session.results(&At::default()).await.unwrap();
    let from = r["PY"].python.as_ref().unwrap().stored.clone().unwrap();
    assert_eq!(from.at_us, 2, "the newer row");
    assert!(!from.elsewhere, "stored by this installation");
    session.close_all().await;
}

/// ENG-7: the environment label, part of every Python input hash, follows the worker's own
/// code, so a change to how values are passed can't be shown with results from before it.
#[test]
fn the_environment_label_covers_the_worker_code() {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("python");
    for pkg in ["cruncha_worker", "cruncha"] {
        std::fs::create_dir_all(copy.join(pkg)).unwrap();
        for entry in std::fs::read_dir(worker().join(pkg)).unwrap().flatten() {
            if entry.path().extension().is_some_and(|e| e == "py") {
                std::fs::copy(entry.path(), copy.join(pkg).join(entry.file_name())).unwrap();
            }
        }
    }
    let base = dir.path().join("envs");
    let label = crate::python::env_label(&base, &copy);
    assert_eq!(label, crate::python::env_label(&base, &worker()), "the same code, the same label");
    assert!(label.starts_with("env-") && label.contains("+worker-"), "{label}");
    let values = copy.join("cruncha_worker").join("values.py");
    let mut text = std::fs::read_to_string(&values).unwrap();
    text.push_str("\n# a change to how a quantity is passed\n");
    std::fs::write(&values, text).unwrap();
    assert_ne!(label, crate::python::env_label(&base, &copy), "changed worker code, another label");
    let unit_registry = copy.join("cruncha").join("__init__.py");
    let before = crate::python::env_label(&base, &copy);
    std::fs::write(&unit_registry, "# another registry\n").unwrap();
    assert_ne!(before, crate::python::env_label(&base, &copy), "the `cruncha` module counts too");
    assert!(crate::python::env_label(&base, dir.path()).ends_with("+worker-missing"));
}

/// Closing a document releases it: a document closed while its Python cells ran (or just
/// after) opens again at once, in a new session, every time (a user closing a tab and
/// reopening the document). Many rounds, since the failure was intermittent.
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_document_opens_again_at_once() {
    let Some(base) = python_base() else {
        cruncha_kernel_py::env::test_skip("no Python environment");
        return;
    };
    let rounds: usize = std::env::var("CRUNCHA_REOPEN_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(30);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reopen-race.cruncha");
    let mut session = Session::new(None).with_python(base.clone(), worker());
    session.create(&path).await.unwrap();
    for round in 0..rounds {
        session
            .commit(
                vec![
                    up(cell(CellKind::Calc, "X", "a0", &format!("x = {round}"))),
                    up(cell(CellKind::Python, "A", "a1", "a = x * 2")),
                ],
                "round",
            )
            .await
            .unwrap();
        session.run_python(None).await.unwrap();
        if round % 2 == 0 {
            settle(&mut session, &["A"]).await;
        }
        session.close_all().await;
        session = Session::new(None).with_python(base.clone(), worker());
        if let Err(e) = session.open(&path).await {
            let holders = std::process::Command::new("lsof").arg(path.join(".lock")).output();
            let holders = holders.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
            panic!("round {round}: reopening failed: {e}\nholders of .lock: {holders:?}");
        }
        session.trust_document(true).await.unwrap();
    }
    session.close_all().await;
}

/// Poll until no calc in `ids` is waiting for a symbolic answer.
async fn settle_symbolic(session: &mut Session, ids: &[&str]) -> HashMap<String, CellResult> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    loop {
        let r = session.results(&At::default()).await.unwrap();
        if ids.iter().all(|id| !r[*id].pending) {
            return r;
        }
        assert!(std::time::Instant::now() < deadline, "symbolic answers never came: {:?}", ids.iter().map(|i| &r[*i].error).collect::<Vec<_>>());
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
}

/// ADR-0046 §2, §3 and ADR-0047 §1 end to end, with the real worker and SymPy: a symbolic
/// derivative defines a function, a definite integral a value; the answers are calcs that
/// evaluate with the document's values, are checked numerically, are stored with the
/// document, and are used from there after reopening, with no Python run at all.
#[tokio::test(flavor = "multi_thread")]
async fn symbolic_results_are_worked_out_stored_and_reused() {
    let Some(base) = python_base() else {
        cruncha_kernel_py::env::test_skip("no Python environment");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sym.cruncha");
    let mut session = Session::new(None).with_python(base, worker());
    session.create(&path).await.unwrap();
    session
        .commit(
            vec![
                up(cell(CellKind::Calc, "M", "a0", "M(x, w) = w × x^2 / 2")),
                up(cell(CellKind::Calc, "V", "a1", "V(x, w) = symbolic(derivative(M(x, w), x))")),
                up(cell(CellKind::Calc, "VV", "a2", "v = V(3, 2) = ?")),
                up(cell(CellKind::Calc, "B", "a3", "b = 2 'm'")),
                up(cell(CellKind::Calc, "H", "a4", "h = 3 'm'")),
                up(cell(CellKind::Calc, "A", "a5", "A = symbolic(integral(b × y, y, 0 'm', h)) = ?? m³")),
                up(cell(CellKind::Calc, "E", "a6", "E = symbolic(integral(exp(-x^2), x)) = ?")),
                up(cell(CellKind::Calc, "S", "a7", "s = symbolic(solve(x^2 - 4 == 0, x)) = ?")),
            ],
            "symbolic",
        )
        .await
        .unwrap();
    // No approval and no Run: a symbolic result is Cruncha's bridge, not document code.
    let r = settle_symbolic(&mut session, &["V", "A", "E", "S"]).await;
    // A literal answer is shown once: s = solve(…) = [−2; 2], not its echo and then itself.
    assert_eq!(r["S"].tex.matches("\\begin").count(), 1, "{}", r["S"].tex);
    assert!(r["S"].tex.contains("solve"), "{}", r["S"].tex);
    // The open editor's preview shows the answer it knows (the owner saw "isn't available"),
    // and says when an unknown one is worked out instead of failing.
    let p = session.preview_calc("A = symbolic(integral(b × y, y, 0 'm', h)) = ?? m³").unwrap();
    assert!(p.error.is_none() && p.text.ends_with("9 m³"), "{:?} {}", p.error, p.text);
    let p = session.preview_calc("A = symbolic(integral(b × y^3, y, 0 'm', h)) = ?? m⁵").unwrap();
    assert!(p.pending && p.error.is_none(), "{p:?}");
    assert!(r["V"].error.is_none(), "{:?}", r["V"].error);
    assert!(r["V"].tex.contains("\\dfrac{\\mathrm{d}}") && r["V"].tex.contains("w × x"), "{}", r["V"].tex);
    assert!(r["V"].warnings.is_empty(), "the check agrees: {:?}", r["V"].warnings);
    // V(3, 2) = 2 × 3 = 6.
    assert!(r["VV"].text.ends_with("= 6"), "{}", r["VV"].text);
    // ∫₀ʰ b y dy = b h²/2 = 2 m × 9 m² / 2 = 9 m³ (the zero limit leaves no term).
    assert!(r["A"].text.ends_with("9 m³"), "{} {:?}", r["A"].text, r["A"].error);
    assert!(!r["A"].text.contains("0 'm'"), "{}", r["A"].text);
    assert!(r["A"].tex.contains("\\int_{0"), "{}", r["A"].tex);
    // ∫ e^(−x²) dx is erf: SymPy's answer has no calc spelling, and the cell says so.
    assert!(r["E"].error.as_deref().is_some_and(|e| e.starts_with("Error. The answer has erf") && e.contains("can't write")), "{:?}", r["E"].error);

    // Reopened where Python isn't set up: the stored answers are used; nothing runs.
    session.close_all().await;
    let mut session = Session::new(None);
    reopen(&mut session, &path).await;
    let r = session.results(&At::default()).await.unwrap();
    assert!(r["VV"].text.ends_with("= 6"), "{} {:?}", r["VV"].text, r["V"].error);
    assert!(r["A"].text.ends_with("9 m³"), "{} {:?}", r["A"].text, r["A"].error);
    assert!(!r["A"].pending && !r["V"].pending);

    // A change to the expression is a new request: without Python, the cell says why.
    session.commit(vec![up(cell(CellKind::Calc, "A", "a5", "A = symbolic(integral(b × y^2, y, 0 'm', h)) = ?? m³"))], "edit").await.unwrap();
    let r = session.results(&At::default()).await.unwrap();
    assert!(r["A"].error.as_deref().is_some_and(|e| e.contains("needs Python set up")), "{:?}", r["A"].error);
    session.close_all().await;
}
