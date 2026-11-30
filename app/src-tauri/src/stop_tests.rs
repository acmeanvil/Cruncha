// SPDX-License-Identifier: GPL-3.0-or-later
//! ■ Stop always stops, and nothing waits on a running cell under the session lock
//! (ADR-0038, ADR-0032 SBX-2, PLAT-2, UX-5). Started from reviewer B's
//! `reviewb_sbx_a_cell_that_ignores_stop_hangs_restart_and_close`. Every test runs the real
//! worker (or Cruncha's Rust toolchain) and skips without it.
//!
//! Bounds: a cell that ignores Stop is stopped within the grace period (3 s) plus 3 s;
//! Restart, Close and Quit return within 5 s whatever a cell is doing (the design bound is
//! 3 s: an immediate kill and at most 2 s for the run loop to let go).

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cruncha_store::{Cell, CellKind};

use crate::engine::{CellResult, PyState};
use crate::session::{ChangeView, ResultsEvent, Session};

const BOUND: Duration = Duration::from_secs(5);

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
fn cell(kind: CellKind, id: &str, key: &str, src: &str) -> ChangeView {
    let mut c = Cell::new(kind, key, src);
    c.id = id.into();
    ChangeView::Upsert { cell: c }
}
fn state(r: &HashMap<String, CellResult>, id: &str) -> Option<PyState> {
    r.get(id).and_then(|c| c.python.as_ref()).map(|p| p.state)
}

struct Events(std::sync::mpsc::Receiver<ResultsEvent>);

impl Events {
    /// Wait up to `secs` for `id` to be reported in `want`; the results it was seen in.
    fn wait(&self, id: &str, want: PyState, secs: f64) -> Option<HashMap<String, CellResult>> {
        let deadline = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < deadline {
            while let Ok(ev) = self.0.try_recv() {
                if state(&ev.results, id) == Some(want) {
                    return Some(ev.results);
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }

    /// Every state `id` was reported in over `secs`.
    fn states(&self, id: &str, secs: f64) -> Vec<Option<PyState>> {
        let deadline = Instant::now() + Duration::from_secs_f64(secs);
        let mut seen = Vec::new();
        while Instant::now() < deadline {
            while let Ok(ev) = self.0.try_recv() {
                seen.push(state(&ev.results, id));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        seen
    }
}

/// Fails the suite instead of hanging it: a test still running after `limit` aborts the test
/// process (a Rust cell that was never stopped spins on, and keeps the test binary alive for
/// ever, since the runtime waits for it when the test ends). Disarmed when the test returns;
/// a test that panicked stays armed, so a cell it left running can't hang the suite either.
struct Deadline(Option<std::sync::mpsc::Sender<()>>);

fn deadline(test: &'static str, limit: Duration) -> Deadline {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(limit) {
            eprintln!("{test}: still running after {limit:?} (a cell that was never stopped?): aborting the tests");
            std::process::abort();
        }
    });
    Deadline(Some(tx))
}

impl Drop for Deadline {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            if std::thread::panicking() {
                std::mem::forget(tx); // stays armed
            } else {
                let _ = tx.send(());
            }
        }
    }
}

async fn session(python: Option<PathBuf>, rust: Option<PathBuf>) -> (Session, Events, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new(None);
    if let Some(b) = python {
        s = s.with_python(b, worker());
    }
    if let Some(b) = rust {
        s = s.with_test_rust(b).await;
    }
    let (tx, rx) = std::sync::mpsc::channel::<ResultsEvent>();
    s.on_results(move |ev| {
        let _ = tx.send(ev);
    });
    s.create(&dir.path().join("d.cruncha")).await.unwrap();
    (s, Events(rx), dir)
}

/// The cells Stop's interrupt doesn't reach, each killed after the grace period with the
/// reason shown: one that ignores SIGINT, one that swallows `KeyboardInterrupt`, one in a C
/// loop that never checks for signals.
#[tokio::test(flavor = "multi_thread")]
async fn a_cell_that_ignores_stop_is_killed_after_the_grace_period() {
    let _deadline = deadline("a_cell_that_ignores_stop_is_killed_after_the_grace_period", Duration::from_secs(180));
    let Some(base) = python_base() else {
        cruncha_kernel_py::env::test_skip("no Python environment");
        return;
    };
    let (mut s, ev, _dir) = session(Some(base), None).await;
    let cases = [
        ("SIGINT ignored", "import signal\nsignal.signal(signal.SIGINT, signal.SIG_IGN)\nwhile True:\n    pass\nx = 1"),
        ("KeyboardInterrupt swallowed", "while True:\n    try:\n        while True:\n            pass\n    except KeyboardInterrupt:\n        pass\nx = 1"),
        ("a C loop", "x = sum(range(10**15))"),
    ];
    for (i, (what, src)) in cases.iter().enumerate() {
        let id = format!("C{i}");
        // Each defines its own name (one definition per name).
        let src = src.replace("x = ", &format!("x{i} = "));
        s.commit(vec![cell(CellKind::Python, &id, &format!("a{i}"), &src)], "add").await.unwrap();
        let r0 = s.run_python(Some(vec![id.clone()])).await.unwrap();
        if ev.wait(&id, PyState::Running, 20.0).is_none() {
            let r = s.results(&crate::session::At::default()).await.unwrap();
            panic!("{what}: it didn't start: at Run {:?}; now {:?}", r0[&id].python, r.iter().map(|(k, v)| (k.clone(), v.python.as_ref().map(|p| (p.state, p.note.clone())))).collect::<Vec<_>>());
        }
        // "Running" is shown before the worker has the cell (a fresh worker may still be
        // starting, slowly on a loaded machine): give it time to be in the cell.
        assert!(s.wait_in_worker(Duration::from_secs(30)), "{what}: the cell reaches the worker");
        std::thread::sleep(Duration::from_millis(200));
        let t = Instant::now();
        s.stop_python().unwrap();
        let r = ev.wait(&id, PyState::Interrupted, crate::python::STOP_GRACE.as_secs_f64() + 5.0);
        let took = t.elapsed();
        println!("{what}: stopped = {} after {:.1} s", r.is_some(), took.as_secs_f64());
        let r = r.unwrap_or_else(|| panic!("{what}: still running {took:?} after Stop"));
        assert!(took >= crate::python::STOP_GRACE - Duration::from_millis(100), "{what}: killed only after the grace period ({took:?})");
        let err = r[&id].python.as_ref().unwrap().error.as_ref().expect("why it stopped");
        assert_eq!(err.message, crate::python::KILLED_BY_STOP, "{what}");
    }
    // PLAT-2's case (on Windows it holds the interpreter, so the interrupt message isn't even
    // read): a catastrophic regular expression stops within the grace period plus a little,
    // by the interrupt or by the kill.
    let src = "import re\nrx = bool(re.match(r'(a+)+$', 'a' * 40 + 'b'))";
    s.commit(vec![cell(CellKind::Python, "RE", "c0", src)], "add").await.unwrap();
    s.run_python(Some(vec!["RE".into()])).await.unwrap();
    assert!(ev.wait("RE", PyState::Running, 60.0).is_some());
    assert!(s.wait_in_worker(Duration::from_secs(30)), "the cell reaches the worker");
    std::thread::sleep(Duration::from_millis(200));
    let t = Instant::now();
    s.stop_python().unwrap();
    let r = ev.wait("RE", PyState::Interrupted, crate::python::STOP_GRACE.as_secs_f64() + 5.0);
    println!("a regular expression: stopped = {} after {:.1} s", r.is_some(), t.elapsed().as_secs_f64());
    assert!(r.is_some(), "a regular expression still ran after Stop");

    // An interruptible cell still stops at once, without a kill, and the worker lives on.
    s.commit(vec![cell(CellKind::Python, "SLEEP", "b0", "import time\ntime.sleep(60)\nslept = 1")], "add").await.unwrap();
    s.run_python(Some(vec!["SLEEP".into()])).await.unwrap();
    assert!(ev.wait("SLEEP", PyState::Running, 60.0).is_some());
    assert!(s.wait_in_worker(Duration::from_secs(30)), "the cell reaches the worker");
    let t = Instant::now();
    s.stop_python().unwrap();
    let r = ev.wait("SLEEP", PyState::Interrupted, 3.0).expect("interrupted");
    assert!(t.elapsed() < crate::python::STOP_GRACE, "{:?}", t.elapsed());
    assert_eq!(r["SLEEP"].python.as_ref().unwrap().error.as_ref().unwrap().kind, "KeyboardInterrupt");
    s.close().await;
}

/// SBX-2 as the reviewer ran it: Stop pressed twice on a cell that ignores SIGINT, then
/// Restart and Close, each of which held the session lock for ever. Now each returns within
/// the bound, and the stopped cell doesn't start again by itself after Restart.
#[tokio::test(flavor = "multi_thread")]
async fn restart_and_close_return_whatever_a_cell_is_doing() {
    let _deadline = deadline("restart_and_close_return_whatever_a_cell_is_doing", Duration::from_secs(180));
    let Some(base) = python_base() else {
        cruncha_kernel_py::env::test_skip("no Python environment");
        return;
    };
    let (mut s, ev, _dir) = session(Some(base), None).await;
    let src = "import signal\nsignal.signal(signal.SIGINT, signal.SIG_IGN)\nwhile True:\n    pass\nx = 1";
    s.commit(vec![cell(CellKind::Python, "LOOP", "a0", src)], "loop").await.unwrap();
    s.run_python(Some(vec!["LOOP".into()])).await.unwrap();
    assert!(ev.wait("LOOP", PyState::Running, 60.0).is_some());
    s.stop_python().unwrap();
    std::thread::sleep(Duration::from_secs(1));
    s.stop_python().unwrap();
    assert!(ev.wait("LOOP", PyState::Interrupted, 8.0).is_some(), "stopped within the grace period");

    // Restart while it runs again (no Stop first): killed at once.
    s.run_python(Some(vec!["LOOP".into()])).await.unwrap();
    assert!(ev.wait("LOOP", PyState::Running, 60.0).is_some());
    assert!(s.wait_in_worker(Duration::from_secs(30)), "the cell reaches the worker");
    let t = Instant::now();
    let restart = tokio::time::timeout(BOUND, s.restart_python()).await;
    println!("Restart with a stuck cell: returned after {:.2} s", t.elapsed().as_secs_f64());
    assert!(restart.is_ok(), "Restart still waiting after {BOUND:?}");
    let r = ev.wait("LOOP", PyState::Interrupted, 3.0).expect("the cell shows it was stopped");
    // Killed while it ran, or caught between its start and its run (Running is shown before
    // the worker has the cell).
    let why = &r["LOOP"].python.as_ref().unwrap().error.as_ref().unwrap().message;
    assert!(why == crate::python::KILLED_BY_RESTART || why == crate::python::STOPPED_BEFORE_START, "{why}");
    let after = ev.states("LOOP", 2.0);
    assert!(!after.contains(&Some(PyState::Running)), "Restart started the stopped cell again: {after:?}");

    // Close while it runs.
    s.run_python(Some(vec!["LOOP".into()])).await.unwrap();
    assert!(ev.wait("LOOP", PyState::Running, 60.0).is_some());
    assert!(s.wait_in_worker(Duration::from_secs(30)), "the cell reaches the worker");
    let t = Instant::now();
    let close = tokio::time::timeout(BOUND, s.close()).await;
    println!("Close with a stuck cell: returned after {:.2} s", t.elapsed().as_secs_f64());
    assert!(close.is_ok(), "Close still waiting after {BOUND:?}");
}

/// Quit (`close_all`) with stuck cells in two documents returns within the bound for each.
#[tokio::test(flavor = "multi_thread")]
async fn quit_returns_with_stuck_cells_in_two_documents() {
    let _deadline = deadline("quit_returns_with_stuck_cells_in_two_documents", Duration::from_secs(180));
    let Some(base) = python_base() else {
        cruncha_kernel_py::env::test_skip("no Python environment");
        return;
    };
    let (mut s, ev, dir) = session(Some(base), None).await;
    let src = "import signal\nsignal.signal(signal.SIGINT, signal.SIG_IGN)\nwhile True:\n    pass\nx = 1";
    s.commit(vec![cell(CellKind::Python, "L1", "a0", src)], "loop").await.unwrap();
    s.run_python(None).await.unwrap();
    assert!(ev.wait("L1", PyState::Running, 60.0).is_some());
    s.create(&dir.path().join("e.cruncha")).await.unwrap();
    s.commit(vec![cell(CellKind::Python, "L2", "a0", src)], "loop").await.unwrap();
    s.run_python(None).await.unwrap();
    assert!(ev.wait("L2", PyState::Running, 60.0).is_some());
    assert!(s.wait_in_worker(Duration::from_secs(30)), "the cell reaches the worker");
    let t = Instant::now();
    let quit = tokio::time::timeout(BOUND * 2, s.close_all()).await;
    println!("Quit with two stuck cells: returned after {:.2} s", t.elapsed().as_secs_f64());
    assert!(quit.is_ok(), "Quit still waiting after {:?}", BOUND * 2);
}

/// After a kill the engine knows the worker holds nothing (package 6's `held` map): a new
/// cell that reads an upstream Python value makes the upstream cell run again in the fresh
/// worker first, and gets the right value. Without that the worker would refuse it.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_kill_upstream_values_are_recomputed_when_needed() {
    let _deadline = deadline("after_a_kill_upstream_values_are_recomputed_when_needed", Duration::from_secs(180));
    let Some(base) = python_base() else {
        cruncha_kernel_py::env::test_skip("no Python environment");
        return;
    };
    let (mut s, ev, _dir) = session(Some(base), None).await;
    s.commit(vec![cell(CellKind::Python, "A", "a0", "a = 21")], "a").await.unwrap();
    s.run_python(None).await.unwrap();
    assert!(ev.wait("A", PyState::Done, 60.0).is_some());
    let src = "import signal\nsignal.signal(signal.SIGINT, signal.SIG_IGN)\nwhile True:\n    pass\nx = 1";
    s.commit(vec![cell(CellKind::Python, "LOOP", "a1", src)], "loop").await.unwrap();
    s.run_python(Some(vec!["LOOP".into()])).await.unwrap();
    assert!(ev.wait("LOOP", PyState::Running, 60.0).is_some());
    s.stop_python().unwrap();
    assert!(ev.wait("LOOP", PyState::Interrupted, 8.0).is_some(), "killed");
    // A still shows its value; nothing reran at once.
    let r = s.results(&crate::session::At::default()).await.unwrap();
    assert_eq!(state(&r, "A"), Some(PyState::Done));
    s.commit(vec![cell(CellKind::Python, "C", "a2", "c = a * 2")], "c").await.unwrap();
    s.run_python(Some(vec!["C".into()])).await.unwrap();
    let r = ev.wait("C", PyState::Done, 60.0);
    let r = r.expect("C ran, after A ran again in the fresh worker");
    assert_eq!(r["C"].values.iter().find(|v| v.name == "c").map(|v| v.tex.clone()).as_deref(), Some("42"));
    s.close().await;
}

/// Rust: Stop traps a cell in a tight loop at once, and Restart and Close return while one
/// runs.
#[tokio::test(flavor = "multi_thread")]
async fn a_rust_cell_in_a_loop_stops_and_restart_returns() {
    let _deadline = deadline("a_rust_cell_in_a_loop_stops_and_restart_returns", Duration::from_secs(900));
    let Some(base) = rust_base() else {
        cruncha_kernel_py::env::test_skip("no Rust toolchain");
        return;
    };
    let (mut s, ev, _dir) = session(None, Some(base)).await;
    let src = "let mut i: u64 = 0;\nloop { i = std::hint::black_box(i.wrapping_add(1)); }\n#[allow(unreachable_code)]\nlet x = i;";
    s.commit(vec![cell(CellKind::Rust, "R", "a0", src)], "loop").await.unwrap();
    // Stop at once, while the prelude is checked ("Preparing Rust cells…") or the cell is
    // built: it must not start afterwards (before, a Stop then was lost and the loop spun
    // for ever).
    s.run_python(None).await.unwrap();
    assert!(ev.wait("R", PyState::Running, 300.0).is_some());
    let t = Instant::now();
    s.stop_python().unwrap();
    println!("Stop while preparing or building: returned after {:.3} s", t.elapsed().as_secs_f64());
    let r = ev.wait("R", PyState::Interrupted, 300.0);
    assert!(r.is_some(), "a Rust cell stopped before it ran started anyway");
    // Now in wasm: give the build (cached now) and the start a moment.
    s.run_python(Some(vec!["R".into()])).await.unwrap();
    assert!(ev.wait("R", PyState::Running, 60.0).is_some());
    std::thread::sleep(Duration::from_secs(3));
    let t = Instant::now();
    s.stop_python().unwrap();
    let r = ev.wait("R", PyState::Interrupted, 3.0);
    println!("Rust loop: stopped = {} after {:.2} s", r.is_some(), t.elapsed().as_secs_f64());
    assert!(r.is_some(), "a Rust loop didn't stop");
    s.run_python(Some(vec!["R".into()])).await.unwrap();
    assert!(ev.wait("R", PyState::Running, 60.0).is_some());
    std::thread::sleep(Duration::from_millis(500));
    let restart = tokio::time::timeout(BOUND, s.restart_python()).await;
    assert!(restart.is_ok(), "Restart waited on a Rust cell");
    assert!(ev.wait("R", PyState::Interrupted, 60.0).is_some(), "Restart didn't stop the Rust cell");
    let close = tokio::time::timeout(BOUND, s.close()).await;
    assert!(close.is_ok(), "Close waited on a Rust cell");
}
