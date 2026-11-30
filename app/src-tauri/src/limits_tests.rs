// SPDX-License-Identifier: GPL-3.0-or-later
//! The worker's limits in a document (ADR-0032 package 10, SBX-6): a cell past one ends with
//! a message saying which, and the document stays usable: the next cell runs in a new worker,
//! and a cell that reads a value the stopped worker held runs its upstream first. A worker
//! that is starting shows as such, not as the cell running. Needs the Python environment;
//! skips without it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cruncha_store::{Cell, CellKind};

use crate::engine::{CellResult, PyState};
use crate::session::{ChangeView, ResultsEvent, Session};

fn python_base() -> Option<PathBuf> {
    let base = cruncha_kernel_py::env::test_base()?;
    cruncha_kernel_py::env::ready(&base, crate::python::LOCK).map(|_| base)
}
fn worker() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../python"))
}
fn cell(id: &str, key: &str, src: &str) -> ChangeView {
    let mut c = Cell::new(CellKind::Python, key, src);
    c.id = id.into();
    ChangeView::Upsert { cell: c }
}
fn state(r: &HashMap<String, CellResult>, id: &str) -> Option<PyState> {
    r.get(id).and_then(|c| c.python.as_ref()).map(|p| p.state)
}

/// Every event's state of `id` until it is in `want` (or `secs` pass).
fn wait(rx: &std::sync::mpsc::Receiver<ResultsEvent>, id: &str, want: PyState, secs: u64) -> (Vec<Option<PyState>>, Option<HashMap<String, CellResult>>) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            let s = state(&ev.results, id);
            if seen.last() != Some(&s) {
                seen.push(s);
            }
            if s == Some(want) {
                return (seen, Some(ev.results));
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    (seen, None)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cell_past_its_memory_limit_says_so_and_the_document_goes_on() {
    let Some(base) = python_base() else {
        cruncha_kernel_py::env::test_skip("no Python environment");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new(None).with_python(base, worker());
    let (tx, rx) = std::sync::mpsc::channel::<ResultsEvent>();
    s.on_results(move |ev| {
        let _ = tx.send(ev);
    });
    s.create(&dir.path().join("d.cruncha")).await.unwrap();
    s.set_python_limits(cruncha_kernel_py::limits::Limits { memory: 400 << 20, every: Duration::from_millis(20), ..Default::default() }).unwrap();

    // The first run starts the worker: the cell says so before it runs.
    s.commit(vec![cell("A", "a0", "a = 21")], "add").await.unwrap();
    s.run_python(Some(vec!["A".into()])).await.unwrap();
    let (seen, done) = wait(&rx, "A", PyState::Done, 120);
    assert!(done.is_some(), "{seen:?}");
    let starting = seen.iter().position(|s| *s == Some(PyState::Starting));
    let running = seen.iter().position(|s| *s == Some(PyState::Running));
    assert!(starting.is_some() && running.is_some() && starting < running, "starting, then running: {seen:?}");

    // A cell that allocates without bound.
    s.commit(vec![cell("HOG", "a1", "x = []\nwhile True:\n    x.append(b'\\x01' * (8 << 20))\nhog = 1")], "add").await.unwrap();
    s.run_python(Some(vec!["HOG".into()])).await.unwrap();
    let (seen, r) = wait(&rx, "HOG", PyState::Error, 120);
    let r = r.unwrap_or_else(|| panic!("the cell wasn't stopped: {seen:?}"));
    let py = r["HOG"].python.as_ref().unwrap();
    // The worker stopped, so the reason is the cell's note (as any lost worker's is).
    let why = py.error.as_ref().map(|e| e.message.clone()).or_else(|| py.note.clone()).unwrap_or_default();
    assert!(why.contains("400 MB") && why.contains("memory"), "{py:?}");

    // The document goes on: a cell reading A's value (held by the stopped worker) runs, and A
    // runs first in the new worker to give it.
    s.commit(vec![cell("B", "a2", "b = a * 2")], "add").await.unwrap();
    s.run_python(Some(vec!["B".into()])).await.unwrap();
    let (seen, r) = wait(&rx, "B", PyState::Done, 120);
    let Some(r) = r else {
        let now = s.results(&crate::session::At::default()).await.unwrap();
        panic!("the next cell didn't run: {seen:?}; now A {:?}, B {:?}", now.get("A").map(|c| &c.python), now.get("B").map(|c| (&c.python, &c.error)));
    };
    assert!(r["B"].values.iter().any(|v| v.name == "b" && v.tex == "42"), "{:?}", r["B"].values);
    s.close_all().await;
}
