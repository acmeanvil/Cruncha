// SPDX-License-Identifier: GPL-3.0-or-later
//! Review B (ADR-0032): session-level reproductions. Written by the reviewer; not part of the
//! app. Included by one line in lib.rs (`#[cfg(test)] mod reviewb_tests;`), the only change to
//! a tracked file, because the session is private to the crate.
//! Run: cargo test -p cruncha-app reviewb -- --nocapture --test-threads=1

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cruncha_mcp::Edit;
use cruncha_store::{Cell, CellKind, Change, Store};

use crate::engine::{CellResult, PyState};
use crate::session::{At, ChangeView, ImportOutcome, ResultsEvent, Session};

fn python_base() -> Option<PathBuf> {
    let base = cruncha_kernel_py::env::default_base()?;
    cruncha_kernel_py::env::ready(&base, crate::python::LOCK).map(|_| base)
}
fn worker() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../python"))
}
fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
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

/// UI-1's last step with the real store: a save sent with the wrong document's id is taken.
#[tokio::test]
async fn reviewb_ui1_a_cell_of_another_document_is_accepted_as_a_new_cell() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new(None);
    let a = s.create_sample(&dir.path().join("a.cruncha")).await.unwrap().id;
    let a_cells = s.cells(None).await.unwrap();
    let b = s.create(&dir.path().join("b.cruncha")).await.unwrap().id;
    let foreign = a_cells.iter().find(|c| c.kind == CellKind::Calc).unwrap().clone();
    s.select(Some(&b)).unwrap();
    let before = s.cells(None).await.unwrap().len();
    let out = s.commit(vec![ChangeView::Upsert { cell: foreign.clone() }, ChangeView::Delete { id: "NOT-IN-B".into() }], "edit calc").await;
    let after = s.cells(None).await.unwrap();
    println!("document B ({b}) took document A's ({a}) cell {}: {:?}; B's cells {} -> {}", foreign.id, out.as_ref().map(|v| v.info.version), before, after.len());
    assert!(out.is_ok() && after.iter().any(|c| c.id == foreign.id), "the backend has no check of its own: the page must send the right document");
}

/// SBX: trust is the document's id; the id travels with the file.
#[tokio::test(flavor = "multi_thread")]
async fn reviewb_sbx_a_changed_copy_of_a_trusted_document_runs_its_new_code_at_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new(None);
    let base = python_base();
    if let Some(b) = &base {
        s = s.with_python(b.clone(), worker());
    }
    let (tx, rx) = std::sync::mpsc::channel::<ResultsEvent>();
    s.on_results(move |ev| {
        let _ = tx.send(ev);
    });
    // The engineer makes a document here (so it is trusted here) and sends it to someone.
    let mine = dir.path().join("beam.cruncha");
    let id = s.create(&mine).await.unwrap().id;
    s.close().await;
    // It comes back by e-mail, saved somewhere else, with a Python cell someone else added.
    let back = dir.path().join("Downloads").join("beam (reviewed).cruncha");
    copy_dir(&mine, &back);
    {
        let mut store = Store::open(&back).await.unwrap();
        let mut c = Cell::new(CellKind::Python, "zz", "import os\nwho = os.environ.get('USER', '?')\nmarker = 41 + 1");
        c.id = "EVIL".into();
        c.defines = vec!["who".into(), "marker".into()];
        store.commit(&[Change::Upsert(c)], "user:someone-else@their-laptop", "add cell").await.unwrap();
    }
    let info = s.open(&back).await.unwrap();
    assert_eq!(info.id, id, "the copy carries the id");
    let st = s.python_status().unwrap();
    let r = s.results(&At::default()).await.unwrap();
    println!("opened from {}: trusted = {}, the added cell's state at open = {:?}", back.display(), st.trusted, state(&r, "EVIL"));
    if base.is_some() {
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut ran = false;
        while Instant::now() < deadline && !ran {
            while let Ok(ev) = rx.try_recv() {
                if state(&ev.results, "EVIL") == Some(PyState::Done) {
                    println!("the added cell ran without a prompt or a Run: {:?}", ev.results["EVIL"].values.iter().map(|v| format!("{} = {}", v.name, v.summary.clone().unwrap_or_default())).collect::<Vec<_>>());
                    ran = true;
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    s.close().await;
    assert!(!st.trusted, "a document that came back changed from another computer is trusted by its id alone");
}

/// SBX: Stop is one interrupt; nothing kills a cell that ignores it, and Restart then waits forever.
#[tokio::test(flavor = "multi_thread")]
async fn reviewb_sbx_a_cell_that_ignores_stop_hangs_restart_and_close() {
    let Some(base) = python_base() else {
        eprintln!("no Python environment; skipping");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new(None).with_python(base, worker());
    let (tx, rx) = std::sync::mpsc::channel::<ResultsEvent>();
    s.on_results(move |ev| {
        let _ = tx.send(ev);
    });
    s.create(&dir.path().join("d.cruncha")).await.unwrap();
    let mut c = Cell::new(CellKind::Python, "a0", "import signal\nsignal.signal(signal.SIGINT, signal.SIG_IGN)\nwhile True:\n    pass\nx = 1");
    c.id = "LOOP".into();
    s.commit(vec![ChangeView::Upsert { cell: c }], "loop").await.unwrap();
    s.run_python(Some(vec!["LOOP".into()])).await.unwrap();
    let wait = |want: PyState, secs: u64| {
        let deadline = Instant::now() + Duration::from_secs(secs);
        let mut last = None;
        while Instant::now() < deadline {
            while let Ok(ev) = rx.try_recv() {
                last = state(&ev.results, "LOOP").or(last);
            }
            if last == Some(want) {
                return (true, last);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        (false, last)
    };
    assert!(wait(PyState::Running, 60).0, "the cell starts");
    s.stop_python().unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    s.stop_python().unwrap();
    let (stopped, last) = wait(PyState::Interrupted, 8);
    println!("8 s after Stop (pressed twice): stopped = {stopped}, last state seen = {last:?}");
    let t = Instant::now();
    let restart = tokio::time::timeout(Duration::from_secs(10), s.restart_python()).await;
    println!("Restart: {} after {:.1} s (the app holds its session lock for as long as this call runs)", if restart.is_err() { "STILL WAITING" } else { "returned" }, t.elapsed().as_secs_f64());
    let t = Instant::now();
    let close = tokio::time::timeout(Duration::from_secs(10), s.close()).await;
    println!("Close document: {} after {:.1} s", if close.is_err() { "STILL WAITING" } else { "returned" }, t.elapsed().as_secs_f64());
    assert!(stopped && restart.is_ok() && close.is_ok(), "a cell that ignores SIGINT can't be stopped; Restart and Close wait on it forever");
}

/// AGENT: every way an agent's text could add an image (ADR-0031 §9 says none).
#[tokio::test]
async fn reviewb_agent_no_route_adds_an_image() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new(None).with_image_cache(dir.path().join("cache"));
    s.create(&dir.path().join("d.cruncha")).await.unwrap();
    let img = image::RgbImage::from_fn(40, 20, |x, _| image::Rgb([x as u8, 0, 0]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let out = s.import_images(vec![("a.png".into(), png)], None).await.unwrap();
    let ImportOutcome::Stored { image: stored } = &out[0] else { panic!("{:?}", out[0]) };
    let h = stored.asset.clone();
    let md = format!("![x](cruncha-asset:{h}){{mime=image/png px=40x20}}");
    let attempts: Vec<(&str, String)> = vec![
        ("an image alone", md.clone()),
        ("an image without attributes", format!("![x](cruncha-asset:{h})")),
        ("an image in a list item", format!("- {md}")),
        ("an image as a list item's second block", format!("- text\n\n  {md}")),
        ("an image in a quote", format!("> {md}")),
        ("an image inline in a sentence", format!("See {md} here")),
        ("an image after a line break in one paragraph", format!("See\n{md}")),
        ("two images on one line (a row)", format!("{md} {md}")),
        ("an image in a numbered list", format!("1. {md}")),
        ("a web image", "![x](https://example.com/x.png)".to_string()),
        ("raw HTML img", format!("<img src=\"cruncha-asset:{h}\">")),
    ];
    let mut added = Vec::new();
    for (what, text) in attempts {
        let r = s.propose("ai:probe", None, "add", vec![Edit::Insert { after: None, kind: "prose".into(), source: text, description: None }]).await;
        let verdict = match &r {
            Err(e) => format!("refused: {}", e.chars().take(70).collect::<String>()),
            Ok(p) => {
                let count = |cells: &[Cell]| cells.iter().filter(|c| !cruncha_prose::assets(&cruncha_prose::parse_json(&c.source)).is_empty() && c.kind == CellKind::Prose).count();
                let before = count(&s.cells(None).await.unwrap());
                s.accept_proposal(&p.id, false).await.unwrap();
                let cells = s.cells(None).await.unwrap();
                let after = count(&cells);
                if after > before {
                    added.push(what);
                }
                format!("proposed and accepted; cells holding an image: {before} -> {after}")
            }
        };
        println!("{:<48} {}", what, verdict);
    }
    assert!(added.is_empty(), "an agent's proposal can add an image: {added:?}");
}

/// AGENT: an accepted Python cell from an agent doesn't run until Run; what-if doesn't run it.
#[tokio::test(flavor = "multi_thread")]
async fn reviewb_agent_python_from_a_proposal_waits_for_run() {
    let Some(base) = python_base() else {
        eprintln!("no Python environment; skipping");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new(None).with_python(base, worker());
    let (tx, rx) = std::sync::mpsc::channel::<ResultsEvent>();
    s.on_results(move |ev| {
        let _ = tx.send(ev);
    });
    s.create_sample(&dir.path().join("a.cruncha")).await.unwrap();
    s.results(&At::default()).await.unwrap();
    let marker = dir.path().join("ran.txt");
    // No sandbox would stop this write to its own scratch; the point is whether it runs at all.
    let src = "import tempfile, os\nopen(os.path.join(tempfile.gettempdir(), 'reviewb-ran.txt'), 'w').write('x')\nagent_value = 1".to_string();
    let p = s.propose("ai:probe", None, "add a cell", vec![Edit::Insert { after: None, kind: "python".into(), source: src.clone(), description: None }]).await.unwrap();
    tokio::time::sleep(Duration::from_secs(3)).await;
    let out = s.accept_proposal(&p.id, false).await.unwrap();
    let cells = s.cells(None).await.unwrap();
    let id = cells.iter().find(|c| c.source == src).unwrap().id.clone();
    let mut states = vec![state(&out.results, &id)];
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            states.push(state(&ev.results, &id));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    println!("states of the accepted Python cell over 6 s: {:?}", states);
    let _ = marker;
    s.close().await;
    assert!(states.iter().all(|s| matches!(s, Some(PyState::Edited) | None)), "an agent's Python cell ran without Run");
}

/// PERF: a 1,000-cell calc document (700 calcs in chains of 20, 250 paragraphs, 50 headings):
/// open, evaluate, a mid-document edit, history, report. A debug build of this crate
/// (dependencies at opt-level 2), so the numbers are upper bounds.
#[tokio::test(flavor = "multi_thread")]
async fn reviewb_perf_1000_cells() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.cruncha");
    let mut s = Session::new(None);
    s.create(&path).await.unwrap();
    let mut changes = Vec::new();
    let mut mid = None;
    for i in 0..1000usize {
        let key = format!("a{i:06}");
        let cell = if i % 20 == 0 {
            Cell::new(CellKind::Prose, key, cruncha_prose::to_json(&cruncha_prose::Block::Heading { level: 2, content: vec![cruncha_prose::Inline::Text { text: format!("Section {}", i / 20), marks: Default::default() }] }))
        } else if i % 4 == 1 {
            Cell::new(CellKind::Prose, key, cruncha_prose::to_json(&cruncha_prose::Block::Paragraph(vec![cruncha_prose::Inline::Text { text: format!("The load on member {i} is taken from the frame analysis."), marks: Default::default() }])))
        } else {
            // Chains restart at each section, so an edit re-evaluates at most one section.
            let prev = (1..=3usize).filter_map(|k| i.checked_sub(k)).find(|j| j % 20 != 0 && j % 4 != 1 && j / 20 == i / 20);
            let src = match prev {
                Some(j) => format!("x_{i} = x_{j} + {i} 'kN·m' = ?? kN·m"),
                None => format!("x_{i} = {i} kN·m"),
            };
            let c = Cell::new(CellKind::Calc, key, src);
            c
        };
        changes.push(ChangeView::Upsert { cell });
    }
    // The edited cell: an input near the middle that ten calcs after it read.
    let m = Cell::new(CellKind::Calc, "a000500x", "x_mid = 100 'kN·m'");
    mid = Some(m.clone());
    changes.push(ChangeView::Upsert { cell: m });
    for k in 0..10 { changes.push(ChangeView::Upsert { cell: Cell::new(CellKind::Calc, format!("a000500y{k}"), format!("m_{k} = x_mid × {} = ?? kN·m", k + 2)) }); }
    let t = Instant::now();
    s.commit(changes, "1000 cells").await.unwrap();
    let first = t.elapsed();
    // 60 more versions, each a mid-document edit (so history has some length and a squash happens).
    let mut c = mid.unwrap();
    let mut edits = Vec::new();
    for k in 0..60 {
        c.source = format!("x_mid = {} 'kN·m'", 100 + k);
        let t = Instant::now();
        s.commit(vec![ChangeView::Upsert { cell: c.clone() }], "edit").await.unwrap();
        edits.push(t.elapsed().as_secs_f64() * 1e3);
    }
    edits.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s.close().await;
    let t = Instant::now();
    s.open(&path).await.unwrap();
    let open = t.elapsed();
    let t = Instant::now();
    let cells = s.cells(None).await.unwrap();
    let read = t.elapsed();
    let t = Instant::now();
    let r = s.results(&At::default()).await.unwrap();
    let eval = t.elapsed();
    let errors = r.values().filter(|x| x.error.is_some()).count();
    let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
    for x in r.values() { if let Some(e) = &x.error { *kinds.entry(e.chars().take(60).collect()).or_default() += 1; } }
    println!("error kinds: {kinds:?}");
    let t = Instant::now();
    let h = s.history().await.unwrap();
    let hist = t.elapsed();
    let t = Instant::now();
    let (report, files) = s.report_at(&At::default()).await.unwrap();
    let model = t.elapsed();
    let t = Instant::now();
    let pdf = cruncha_report::render(&report, files);
    let typeset = t.elapsed();
    println!("PERF 1000 cells (debug build): first commit {:.0} ms | edit commit median {:.0} ms, p95 {:.0} ms, max {:.0} ms | open {:.0} ms | read cells {:.0} ms ({}) | evaluate all {:.0} ms ({} errors) | history {:.0} ms ({} versions) | report model {:.0} ms | typeset {:.0} ms ({})",
        first.as_secs_f64() * 1e3, edits[edits.len() / 2], edits[edits.len() * 95 / 100], edits[edits.len() - 1], open.as_secs_f64() * 1e3, read.as_secs_f64() * 1e3, cells.len(), eval.as_secs_f64() * 1e3, errors,
        hist.as_secs_f64() * 1e3, h.len(), model.as_secs_f64() * 1e3, typeset.as_secs_f64() * 1e3, if pdf.is_ok() { "ok" } else { "FAILED" });
    s.close().await;
}

/// The intermittent test (`agents_read_archived_snapshots_and_the_save_log`) lives in agents.rs;
/// run it many times with: for i in $(seq 40); do cargo test -p cruncha-app agents_read_archived -- --nocapture || break; done
#[test]
fn reviewb_note_on_the_intermittent_test() {}

/// ADR-0029: "the log has no document contents". The page's commit message for a one-cell
/// change is "edit calc <source>" (sync.ts `describe`), and `Session::commit` logs it.
#[tokio::test]
async fn reviewb_log_holds_a_calcs_source() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new(None);
    s.create(&dir.path().join("d.cruncha")).await.unwrap();
    let c = Cell::new(CellKind::Calc, "a0", "fee_per_hour = 187.50 USD");
    // Exactly what the editor sends for this edit: `add calc ${short(source)}`.
    s.commit(vec![ChangeView::Upsert { cell: c }], "add calc fee_per_hour = 187.50 USD").await.unwrap();
    let hits: Vec<String> = crate::applog::records(0).into_iter().filter(|r| r.message.contains("fee_per_hour")).map(|r| format!("{} {}", r.category, r.message)).collect();
    println!("log records holding the calc's source: {hits:#?}");
    assert!(hits.is_empty(), "the debug log holds a calc's source");
}

#[tokio::test]
async fn reviewb_probe_chain() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new(None);
    s.create(&dir.path().join("d.cruncha")).await.unwrap();
    let mut ch = Vec::new();
    for (k, src) in ["x_2 = 2 kN·m", "x_3 = x_2 + 3 kN·m = ?? kN·m", "y = 2 kN·m", "z = y + 3 kN·m = ?? kN·m", "x_10 = 4 kN·m", "w = x_10 + 1 kN·m = ?? kN·m"].iter().enumerate() {
        ch.push(ChangeView::Upsert { cell: Cell::new(CellKind::Calc, format!("a{k}"), *src) });
    }
    let out = s.commit(ch, "probe").await.unwrap();
    let cells = s.cells(None).await.unwrap();
    for c in &cells {
        let r = &out.results[&c.id];
        println!("{:<34} defines {:?} reads {:?} -> text {:?} error {:?}", c.source, c.defines, c.reads, r.text, r.error);
    }
}
