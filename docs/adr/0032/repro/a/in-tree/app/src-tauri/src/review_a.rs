// SPDX-License-Identifier: GPL-3.0-or-later
// Reviewer A probes (ADR-0032 design review). Temporary: not part of the revision under review.
// Each test asserts the promised behaviour; a failing test is a finding.
use std::collections::HashMap;
use std::path::PathBuf;

use cruncha_store::{Cell, CellKind};

use crate::engine::{CellResult, PyState};
use crate::session::{At, ChangeView, Session};

fn python_base() -> Option<PathBuf> {
    let base = cruncha_kernel_py::env::default_base()?;
    cruncha_kernel_py::env::ready(&base, crate::python::LOCK).map(|_| base)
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
fn value(r: &HashMap<String, CellResult>, id: &str, name: &str) -> String {
    r[id].values.iter().find(|v| v.name == name).map(|v| v.tex.clone()).unwrap_or_default()
}
/// Poll until every code cell in `ids` is in a final state (as the window would see it).
async fn settle(session: &mut Session, ids: &[&str]) -> HashMap<String, CellResult> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    loop {
        let r = session.results(&At::default()).await.unwrap();
        let fin = ids.iter().all(|id| !matches!(state(&r, id), Some(PyState::Queued | PyState::Running) | None));
        if fin {
            return r;
        }
        assert!(std::time::Instant::now() < deadline, "cells never settled: {:?}", ids.iter().map(|i| state(&r, i)).collect::<Vec<_>>());
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
}

/// ENG: a Python cell that reads another Python cell's value must compute with the value the
/// document shows for it. Here A's shown outcome comes from the stored results (ADR-0018)
/// while the worker still holds A's value from a later run with other inputs.
#[tokio::test(flavor = "multi_thread")]
async fn a_python_cell_reads_the_upstream_value_the_document_shows() {
    let Some(base) = python_base() else {
        eprintln!("no Python environment; skipping");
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
    assert!(value(&r, "B", "b").contains('3'), "x = 1: b = {}", value(&r, "B", "b"));

    // x = 2: both re-run on their own (approved sources, inputs changed). The worker now holds a = 4.
    session.commit(vec![up(cell(CellKind::Calc, "X", "a0", "x = 2"))], "x = 2").await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    assert!(value(&r, "B", "b").contains('5'), "x = 2: b = {}", value(&r, "B", "b"));

    // Back to x = 1: A and B are shown from their stored runs (a = 2, b = 3); nothing runs.
    session.commit(vec![up(cell(CellKind::Calc, "X", "a0", "x = 1"))], "x = 1 again").await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    eprintln!("back at x = 1: a = {} (stored: {}), b = {}", value(&r, "A", "a"), r["A"].python.as_ref().unwrap().stored.is_some(), value(&r, "B", "b"));
    assert!(value(&r, "A", "a").contains('2'), "a = {}", value(&r, "A", "a"));

    // The user edits B and runs it. The document shows a = 2, so b must be 12.
    session.commit(vec![up(cell(CellKind::Python, "B", "a2", "b = a + 10"))], "edit B").await.unwrap();
    session.run_python(Some(vec!["B".into()])).await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    let (a, b) = (value(&r, "A", "a"), value(&r, "B", "b"));
    eprintln!("after editing B: A {:?} a = {a}; B {:?} b = {b}; error {:?}", state(&r, "A"), state(&r, "B"), r["B"].error);
    assert_eq!(state(&r, "B"), Some(PyState::Done), "{:?}", r["B"]);
    assert!(b.contains("12"), "the document shows a = {a} and b = a + 10 = {b}: B was computed from a value the document doesn't show");
    session.close_all().await;
}

/// ENG: after reopening, an upstream Python cell is shown from stored results and the worker
/// is fresh. Editing and running a downstream Python cell must work.
#[tokio::test(flavor = "multi_thread")]
async fn a_downstream_python_cell_runs_after_reopening() {
    let Some(base) = python_base() else {
        eprintln!("no Python environment; skipping");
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
    session.open(&path).await.unwrap();
    session.trust_document().await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    eprintln!("reopened: A stored {}, B stored {}", r["A"].python.as_ref().unwrap().stored.is_some(), r["B"].python.as_ref().unwrap().stored.is_some());
    session.commit(vec![up(cell(CellKind::Python, "B", "a2", "b = a + 10"))], "edit B").await.unwrap();
    session.run_python(Some(vec!["B".into()])).await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    eprintln!("B after edit + Run: {:?} error {:?}", state(&r, "B"), r["B"].error);
    let first = (state(&r, "B"), r["B"].error.clone());
    // What a user would try next: Run on A, then Run all.
    session.run_python(Some(vec!["A".into()])).await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    eprintln!("after Run on A: A {:?} (stored {}), B {:?} error {:?}", state(&r, "A"), r["A"].python.as_ref().unwrap().stored.is_some(), state(&r, "B"), r["B"].error);
    session.run_python(None).await.unwrap();
    let r = settle(&mut session, &["A", "B"]).await;
    eprintln!("after Run all: A {:?} (stored {}), B {:?} error {:?} b = {}", state(&r, "A"), r["A"].python.as_ref().unwrap().stored.is_some(), state(&r, "B"), r["B"].error, value(&r, "B", "b"));
    assert_eq!(first.0, Some(PyState::Done), "B after edit + Run: {:?}", first.1);
    session.close_all().await;
}

/// ENG: "Run" on a cell that already ran runs it again (`run_python`: "They run even if
/// nothing changed").
#[tokio::test(flavor = "multi_thread")]
async fn run_runs_a_cell_again() {
    let Some(base) = python_base() else {
        eprintln!("no Python environment; skipping");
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
    let stored = r2["R"].python.as_ref().unwrap().stored.is_some();
    eprintln!("first {first}, second {second}, second shown from stored results: {stored}");
    assert!(!stored && first != second, "Run did not run the cell: the stored result of the first run was shown again ({first})");
    session.close_all().await;
}

/// ENG: ADR-0034 §2 and the calc-authoring skill: "a `format = "…"` calc applies from where it
/// stands", "changes the places for the calcs after it".
#[test]
fn a_format_statement_applies_from_where_it_stands() {
    let mut e = crate::engine::Engine::new();
    let r = e.run(&[
        cell(CellKind::Calc, "A", "a0", "a = 1/3 = ?"),
        cell(CellKind::Calc, "F", "a1", "format = \"f2\""),
        cell(CellKind::Calc, "B", "a2", "b = 1/3 = ?"),
    ]);
    eprintln!("above the format calc: {:?}; below: {:?}", r["A"].text, r["B"].text);
    assert!(r["B"].text.ends_with("0.33"), "{}", r["B"].text);
    assert!(r["A"].text.ends_with("0.333333333333333"), "the calc above the format statement shows {}", r["A"].text);
}

/// ENG: the skill suggests a `format` calc "for a section that needs different precision".
/// A second section then has a second one.
#[test]
fn two_format_statements_do_not_break_the_document() {
    let mut e = crate::engine::Engine::new();
    let r = e.run(&[
        cell(CellKind::Calc, "F1", "a0", "format = \"f2\""),
        cell(CellKind::Calc, "A", "a1", "a = 1/3 = ?"),
        cell(CellKind::Calc, "F2", "a2", "format = \"f4\""),
        cell(CellKind::Calc, "B", "a3", "b = 1/3 = ?"),
    ]);
    eprintln!("A: {:?} {:?}; B: {:?} {:?}; F2: {:?}", r["A"].text, r["A"].error, r["B"].text, r["B"].error, r["F2"].error);
    assert!(r["A"].error.is_none() && r["B"].error.is_none(), "A: {:?}; B: {:?}", r["A"].error, r["B"].error);
    assert!(r["A"].text.ends_with("0.33") && r["B"].text.ends_with("0.3333"), "A {} B {}", r["A"].text, r["B"].text);
}

/// ENG: a calc that asks for several results, or has no selector, computes nothing. The report
/// must not print it as an ordinary calc (CLAUDE.md: "cells without a usable result print as
/// NOT CALCULATED").
#[test]
fn a_calc_that_computed_nothing_is_not_ok_in_the_report() {
    let mut e = crate::engine::Engine::new();
    let cells = [
        cell(CellKind::Calc, "A", "a0", "a = 2"),
        cell(CellKind::Calc, "TWO", "a1", "b = a + 1 = ?, c = a + 2 = ?"),
        cell(CellKind::Calc, "NOSEL", "a2", "d = a / 4"),
        cell(CellKind::Calc, "T", "a3", "@test 5"),
    ];
    let r = e.run(&cells);
    let facts = crate::report::DocFacts { name: "t".into(), id: "t".into(), version: 1, committed_ms: 0, refs: vec![], python_env: None };
    let (report, _) = crate::report::build(&cells, &r, &facts, &Default::default(), &|_, _| None, &|_, _| Err("none".into()));
    for b in &report.blocks {
        if let cruncha_report::Block::Calc { id, status, text, check, .. } = b {
            eprintln!("{id}: status {status:?} check {check} text {text:?} error {:?} warnings {:?}", r[id].error, r[id].warnings);
        }
    }
    let status = |want: &str| report.blocks.iter().find_map(|b| match b {
        cruncha_report::Block::Calc { id, status, .. } if id == want => Some(status.clone()),
        _ => None,
    }).unwrap();
    assert!(!matches!(status("TWO"), cruncha_report::Status::Ok), "a calc that calculated nothing prints as an ordinary calc");
    assert!(!matches!(status("NOSEL"), cruncha_report::Status::Ok), "a calc that defines nothing prints as an ordinary calc");
}
