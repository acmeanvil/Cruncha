// SPDX-License-Identifier: GPL-3.0-or-later
//! Trust is bound to the code it was given for (ADR-0038, ADR-0032 SBX-1): a changed copy of
//! a trusted document opens with its new code waiting for Run; the user's own edits don't
//! ask; an old trust entry approves no code. Started from reviewer B's
//! `reviewb_sbx_a_changed_copy_of_a_trusted_document_runs_its_new_code_at_open`
//! (`docs/adr/0032/repro/b/in-tree`). The Python parts need the environment and say so.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cruncha_store::{Cell, CellKind, Change, Store};

use crate::engine::{CellResult, PyState};
use crate::session::{At, ChangeView, ResultsEvent, Session};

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
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dst = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dst);
        } else if e.file_name() != ".lock" {
            std::fs::copy(e.path(), dst).unwrap();
        }
    }
}
fn state(r: &HashMap<String, CellResult>, id: &str) -> Option<PyState> {
    r.get(id).and_then(|c| c.python.as_ref()).map(|p| p.state)
}
/// Every state `id` was reported in over `secs` (results events), and the last results.
fn watch(rx: &std::sync::mpsc::Receiver<ResultsEvent>, id: &str, secs: u64) -> Vec<Option<PyState>> {
    let deadline = Instant::now() + Duration::from_secs(secs);
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            seen.push(state(&ev.results, id));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    seen
}
fn wait_for(rx: &std::sync::mpsc::Receiver<ResultsEvent>, id: &str, want: PyState, secs: u64) -> bool {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if state(&ev.results, id) == Some(want) {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}
fn session(dir: &Path, base: Option<&PathBuf>) -> (Session, std::sync::mpsc::Receiver<ResultsEvent>) {
    let mut s = Session::new(Some(dir.join("config/preferences.json")));
    if let Some(b) = base {
        s = s.with_python(b.clone(), worker());
    }
    let (tx, rx) = std::sync::mpsc::channel::<ResultsEvent>();
    s.on_results(move |ev| {
        let _ = tx.send(ev);
    });
    (s, rx)
}

/// SBX-1: the document is made here (trusted), its Python cell run; it goes away and comes
/// back as a copy with one more cell and one changed cell, written by someone else. Opened:
/// the unchanged cell is approved, the two others wait for Run and are listed; nothing of
/// theirs runs until Run. After Run they're approved, and the next open doesn't ask.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_copy_of_a_trusted_document_waits_for_run() {
    let dir = tempfile::tempdir().unwrap();
    let base = python_base();
    let (mut s, rx) = session(dir.path(), base.as_ref());
    let mine = dir.path().join("beam.cruncha");
    let id = s.create(&mine).await.unwrap().id;
    s.commit(
        vec![
            ChangeView::Upsert { cell: cell(CellKind::Python, "KEPT", "a0", "kept = 1") },
            ChangeView::Upsert { cell: cell(CellKind::Python, "CHANGED", "a1", "changed = 2") },
        ],
        "cells",
    )
    .await
    .unwrap();
    s.run_python(None).await.unwrap();
    if base.is_some() {
        assert!(wait_for(&rx, "CHANGED", PyState::Done, 60), "the own cells run");
    }
    s.close().await;

    let back = dir.path().join("Downloads").join("beam (reviewed).cruncha");
    copy_dir(&mine, &back);
    {
        let mut store = Store::open(&back).await.unwrap();
        let mut evil = cell(CellKind::Python, "EVIL", "zz", "import os\nwho = os.environ.get('USER', '?')");
        evil.defines = vec!["who".into()];
        let changed = cell(CellKind::Python, "CHANGED", "a1", "changed = 2\nmarker = 42");
        store
            .commit(&[Change::Upsert(evil), Change::Upsert(changed)], "user:someone-else@their-laptop", "review")
            .await
            .unwrap();
    }
    let info = s.open(&back).await.unwrap();
    assert_eq!(info.id, id, "the copy carries the id");
    let st = s.python_status_full().await.unwrap();
    assert!(st.trusted, "the document is still one this computer trusts");
    let mut unvetted = st.unvetted.clone();
    unvetted.sort();
    assert_eq!(unvetted, vec!["CHANGED".to_owned(), "EVIL".to_owned()], "the new and changed code is listed");
    let r = s.results(&At::default()).await.unwrap();
    if base.is_some() {
        for id in ["EVIL", "CHANGED"] {
            let py = r[id].python.as_ref().unwrap();
            assert_eq!(py.state, PyState::Edited, "{id} waits for Run: {py:?}");
            assert_eq!(py.note.as_deref(), Some(crate::engine::UNVETTED_NOTE));
        }
        assert_ne!(state(&r, "KEPT"), Some(PyState::Edited), "unchanged code is approved");
        let seen = watch(&rx, "EVIL", 3);
        assert!(
            seen.iter().all(|st| matches!(st, Some(PyState::Edited) | None)),
            "the added cell ran without a Run: {seen:?}"
        );
        s.run_python(Some(unvetted.clone())).await.unwrap();
        assert!(wait_for(&rx, "EVIL", PyState::Done, 60), "Run runs it");
    } else {
        s.run_python(Some(unvetted.clone())).await.unwrap();
    }
    assert!(s.python_status_full().await.unwrap().unvetted.is_empty(), "Run approved them");
    s.close().await;
    // The next open (a new session reading the same preferences) runs them without asking.
    drop(s);
    let (mut s, _rx) = session(dir.path(), base.as_ref());
    s.open(&back).await.unwrap();
    assert!(s.python_status_full().await.unwrap().unvetted.is_empty(), "remembered on this computer");
    s.close().await;
}

/// The user's own edits in a trusted document don't ask: an edited cell is `edited`, as
/// before (no banner), Run approves it, and the next open runs it on its own.
#[tokio::test(flavor = "multi_thread")]
async fn the_users_own_edit_does_not_ask() {
    let dir = tempfile::tempdir().unwrap();
    let base = python_base();
    let (mut s, rx) = session(dir.path(), base.as_ref());
    let path = dir.path().join("mine.cruncha");
    s.create(&path).await.unwrap();
    s.commit(vec![ChangeView::Upsert { cell: cell(CellKind::Python, "A", "a0", "a = 1") }], "add").await.unwrap();
    s.run_python(None).await.unwrap();
    let out = s.commit(vec![ChangeView::Upsert { cell: cell(CellKind::Python, "A", "a0", "a = 2") }], "edit").await.unwrap();
    if base.is_some() {
        assert_eq!(state(&out.results, "A"), Some(PyState::Edited), "an edit waits for Run, as before");
        assert_eq!(out.results["A"].python.as_ref().unwrap().note, None, "and isn't called someone else's");
    }
    assert!(s.python_status_full().await.unwrap().unvetted.is_empty(), "no banner for the user's own edit");
    s.run_python(Some(vec!["A".into()])).await.unwrap();
    if base.is_some() {
        assert!(wait_for(&rx, "A", PyState::Done, 60));
    }
    s.close().await;
    drop(s);
    let (mut s, rx) = session(dir.path(), base.as_ref());
    s.open(&path).await.unwrap();
    assert!(s.python_status_full().await.unwrap().unvetted.is_empty(), "the code it ran is approved");
    let r = s.results(&At::default()).await.unwrap();
    if base.is_some() {
        assert_ne!(state(&r, "A"), Some(PyState::Edited), "{:?}", r["A"].python);
        let _ = watch(&rx, "A", 0);
    }
    s.close().await;
}

/// Migration: a document trusted before ADR-0038 (an id in `Prefs.trusted`, no approved code)
/// approves none of its code: every code cell is listed until the user confirms it.
#[tokio::test]
async fn an_old_trust_entry_approves_no_code() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.cruncha");
    let id = {
        let mut store = Store::create(&path, "user:me").await.unwrap();
        store
            .commit(&[Change::Upsert(cell(CellKind::Python, "P", "a0", "p = 1")), Change::Upsert(cell(CellKind::Rust, "R", "a1", "let r = 1.0;"))], "user:me", "cells")
            .await
            .unwrap();
        store.manifest().id.clone()
    };
    let prefs = dir.path().join("config/preferences.json");
    std::fs::create_dir_all(prefs.parent().unwrap()).unwrap();
    std::fs::write(&prefs, serde_json::json!({ "trusted": [id] }).to_string()).unwrap();
    let mut s = Session::new(Some(prefs));
    s.open(&path).await.unwrap();
    let st = s.python_status_full().await.unwrap();
    assert!(st.trusted);
    let mut unvetted = st.unvetted;
    unvetted.sort();
    assert_eq!(unvetted, vec!["P".to_owned(), "R".to_owned()]);
    // "Always trust" approves what is there now, and remembers it.
    s.trust_document(true).await.unwrap();
    assert!(s.python_status_full().await.unwrap().unvetted.is_empty());
    s.close().await;
    assert!(dir.path().join("config/trusted-code.json").is_file(), "kept beside the preferences");
}

/// "Run this time" lets the document run now and remembers nothing: the next open asks again.
#[tokio::test]
async fn run_this_time_is_not_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("theirs.cruncha");
    {
        let mut store = Store::create(&path, "user:them").await.unwrap();
        store.commit(&[Change::Upsert(cell(CellKind::Python, "P", "a0", "p = 1"))], "user:them", "cells").await.unwrap();
    }
    let prefs = dir.path().join("config/preferences.json");
    let mut s = Session::new(Some(prefs.clone()));
    s.open(&path).await.unwrap();
    assert!(!s.python_status_full().await.unwrap().trusted, "made elsewhere: not trusted");
    s.trust_document(false).await.unwrap();
    assert!(s.python_status_full().await.unwrap().trusted, "it runs now");
    s.run_python(None).await.unwrap();
    s.close().await;
    drop(s);
    let mut s = Session::new(Some(prefs));
    s.open(&path).await.unwrap();
    assert!(!s.python_status_full().await.unwrap().trusted, "nothing was remembered");
    s.close().await;
}
