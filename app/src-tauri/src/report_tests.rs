// SPDX-License-Identifier: GPL-3.0-or-later
//! Reports (ADR-0032 package 12): the A5 findings (REP-1 to REP-7, and the stored-result note
//! left over from package 6), and the second pass, a document with every block kind and
//! state a report prints, rendered to PDF and read back through its text layer.
//!
//! `every_block_kind_and_state_prints_as_it_should` builds the document in a session (prose,
//! images in every form, calcs in every state and number style, Python and Rust cells, a
//! snapshot, a past version, the title block and options in the meta cell), reports the
//! latest version, a snapshot and a past version, and reopens it on "another computer" (a
//! fresh session: untrusted, its stored results not run there). Code cells run when the
//! Python environment and Cruncha's Rust toolchain are installed; without them they print as
//! NOT CALCULATED, which the test checks instead.
//!
//! Set `CRUNCHA_REPORT_OUT=<dir>` to keep the PDFs, a PNG of every page and the text layer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use cruncha_report::{Block, Report, Status};
use cruncha_store::{Cell, CellKind};

use crate::engine::{CellResult, PyState};
use crate::report::{DocFacts, ReportStyle};
use crate::session::{At, ChangeView, DocumentNumbers, Session};

/// Cruncha's Python environment, unless `CRUNCHA_TEST_NO_PYTHON` is set (to check the report
/// a computer without Python makes, as CI's Linux job does).
fn python_base() -> Option<PathBuf> {
    if std::env::var_os("CRUNCHA_TEST_NO_PYTHON").is_some() {
        return None;
    }
    let base = cruncha_kernel_py::env::test_base()?;
    cruncha_kernel_py::env::ready(&base, crate::python::LOCK).map(|_| base)
}
/// Cruncha's Rust toolchain (`CRUNCHA_TEST_RUST_BASE`, as CI's Windows job sets, else the app's),
/// unless `CRUNCHA_TEST_NO_RUST` is set.
fn rust_base() -> Option<PathBuf> {
    crate::session::test_rust_base()
}
fn worker() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../python"))
}

/// The document's text as the PDF shows it: pages joined by a form feed, odd spaces made plain.
fn pdf_text(report: &Report, files: &[(String, Vec<u8>)]) -> String {
    let pages = cruncha_report::text_layer(report, files.to_vec()).expect("typesets");
    pages
        .join("\n\u{c}\n")
        .chars()
        .map(|c| if matches!(c, '\u{a0}' | '\u{2009}' | '\u{202f}' | '\u{2007}' | '\u{2006}' | '\u{2008}') { ' ' } else { c })
        .collect()
}

/// Each of `want` appears in `text`, in this order; the failure names the first that doesn't.
/// Line breaks and runs of spaces count as one space (a long line wraps).
#[track_caller]
fn in_order(text: &str, want: &[&str]) {
    let text = &text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut at = 0;
    for w in want {
        match text[at..].find(w) {
            Some(i) => at += i + w.len(),
            None => panic!("{w:?} isn't in the report after byte {at} (or not in this order); the text from there:\n{}", &text[at..]),
        }
    }
}

fn keep(name: &str, report: &Report, files: &[(String, Vec<u8>)]) {
    let Ok(dir) = std::env::var("CRUNCHA_REPORT_OUT") else { return };
    let dir = Path::new(&dir).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let pdf = cruncha_report::render(report, files.to_vec()).unwrap();
    std::fs::write(dir.join("report.pdf"), &pdf.pdf).unwrap();
    let pages = cruncha_report::render_png(cruncha_report::CALC_PACKAGE, report, files.to_vec(), 110.0).unwrap();
    for (i, p) in pages.iter().enumerate() {
        std::fs::write(dir.join(format!("page-{:02}.png", i + 1)), p).unwrap();
    }
    std::fs::write(dir.join("text.txt"), pdf_text(report, files)).unwrap();
    std::fs::write(dir.join("report.json"), serde_json::to_string_pretty(report).unwrap()).unwrap();
}

/// A picture whose orientation and crop are easy to see: a blue field, a red block at the top
/// left, a green bar along the bottom, a diagonal.
fn picture(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        if x < w / 4 && y < h / 4 {
            image::Rgb([200, 30, 30])
        } else if y > h * 7 / 8 {
            image::Rgb([30, 160, 60])
        } else if (i64::from(x) * i64::from(h) / i64::from(w) - i64::from(y)).abs() < 6 {
            image::Rgb([20, 20, 20])
        } else {
            image::Rgb([90, 140, 210])
        }
    });
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="200" viewBox="0 0 400 200"><rect width="400" height="200" fill="#f4f1e8"/><circle cx="100" cy="100" r="70" fill="#1f4e79"/><rect x="220" y="40" width="140" height="120" fill="#b42318"/></svg>"##;

struct Doc {
    cells: Vec<Cell>,
    n: usize,
}

impl Doc {
    fn push(&mut self, kind: CellKind, id: &str, source: &str) {
        self.n += 1;
        let mut c = Cell::new(kind, format!("a{:03}", self.n), source);
        c.id = id.into();
        self.cells.push(c);
    }
    /// A code cell with the names it defines and reads, as the document carries them from the
    /// computer it was written on: where Python or Rust can't run, nothing scans the cell, and a
    /// calc reading its names must still know where they come from.
    fn code(&mut self, kind: CellKind, id: &str, source: &str, defines: &[&str], reads: &[&str]) {
        self.push(kind, id, source);
        let c = self.cells.last_mut().unwrap();
        c.defines = defines.iter().map(|s| s.to_string()).collect();
        c.reads = reads.iter().map(|s| s.to_string()).collect();
    }
    /// Markdown prose: each block a cell (ids `<prefix>N`).
    fn md(&mut self, prefix: &str, md: &str) {
        for (i, piece) in cruncha_prose::from_markdown(md).into_iter().enumerate() {
            match piece {
                cruncha_prose::Piece::Prose(b) => self.push(CellKind::Prose, &format!("{prefix}{i}"), &cruncha_prose::to_json(&b)),
                p => panic!("prose only here: {p:?}"),
            }
        }
    }
    fn calc(&mut self, id: &str, source: &str, description: &str) {
        self.push(CellKind::Calc, id, source);
        if !description.is_empty() {
            self.cells.last_mut().unwrap().attrs = serde_json::json!({ "description": description });
        }
    }
    fn image(&mut self, id: &str, b: cruncha_prose::Block) {
        self.push(CellKind::Prose, id, &cruncha_prose::to_json(&b));
    }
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

async fn settle(session: &mut Session, ids: &[&str]) -> HashMap<String, CellResult> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
    loop {
        let r = session.results(&At::default()).await.unwrap();
        if ids.iter().all(|id| !matches!(state(&r, id), Some(PyState::Queued | PyState::Starting | PyState::Running) | None)) {
            return r;
        }
        assert!(std::time::Instant::now() < deadline, "cells never settled: {:?}", ids.iter().map(|i| state(&r, i)).collect::<Vec<_>>());
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
}

fn status_of<'a>(report: &'a Report, want: &str) -> &'a Status {
    report
        .blocks
        .iter()
        .find_map(|b| match b {
            Block::Calc { id, status, .. } | Block::Code { id, status, .. } if id == want => Some(status),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no block {want}"))
}

fn facts() -> DocFacts {
    DocFacts { name: "t".into(), id: "t".into(), version: 1, committed_ms: 0, refs: vec![], python_env: None, numbers: Default::default() }
}

/// The report of `cells` evaluated by a fresh engine, with no images or figures.
fn report_of(cells: &[Cell]) -> (Report, HashMap<String, CellResult>) {
    let mut e = crate::engine::Engine::new();
    let r = e.run(cells);
    let (report, _) = crate::report::build(cells, &r, &facts(), &ReportStyle::default(), &|_, _| None, &|_, _| Err("none".into()));
    (report, r)
}

// ---------------------------------------------------------------------------------------
// The findings

/// REP-1 (reviewer A's `a_calc_that_computed_nothing_is_not_ok_in_the_report`, ported): a calc
/// that asks for several results, or has no selector, computes nothing; the report must not
/// print it as an ordinary calc. REP-7: `@test 5` isn't a comparison, so it's an error.
#[test]
fn a_calc_that_computed_nothing_is_not_ok_in_the_report() {
    let cells = [
        cell(CellKind::Calc, "A", "a0", "a = 2"),
        cell(CellKind::Calc, "TWO", "a1", "b = a + 1 = ?, c = a + 2 = ?"),
        cell(CellKind::Calc, "NOSEL", "a2", "d = a / 4"),
        cell(CellKind::Calc, "T", "a3", "@test 5"),
        cell(CellKind::Calc, "S", "a4", "@test \"abc\""),
        cell(CellKind::Calc, "OK", "a5", "e = a * 3 = ?"),
        cell(CellKind::Calc, "LIT", "a6", "f = 7"),
    ];
    let (report, r) = report_of(&cells);
    assert!(matches!(status_of(&report, "TWO"), Status::NotCalculated { reason } if reason.contains("asks for 2 results")), "{:?}", status_of(&report, "TWO"));
    assert!(matches!(status_of(&report, "NOSEL"), Status::NotCalculated { reason } if reason.contains("d isn't calculated")), "{:?}", status_of(&report, "NOSEL"));
    for t in ["T", "S"] {
        assert!(matches!(status_of(&report, t), Status::Error { message } if message.contains("a test needs a comparison")), "{t}: {:?}", status_of(&report, t));
        assert_eq!(r[t].error.as_deref(), Some(crate::engine::TEST_NEEDS_COMPARISON), "the editor shows it too");
    }
    // An ordinary result and a literal assignment are still plain calcs.
    assert_eq!((status_of(&report, "OK"), status_of(&report, "LIT"), status_of(&report, "A")), (&Status::Ok, &Status::Ok, &Status::Ok));
    // The editor keeps showing the reason as a warning (nothing new to read there).
    assert!(r["TWO"].warnings.iter().any(|w| w.contains("asks for 2 results")));
    // The summary counts `@test 5` as a check in error, not as "not calculated".
    let text = pdf_text(&report, &[]);
    in_order(&text, &["Summary", "0 of 2 checks OK", "2 checks in error", "4 cells with problems"]);
    assert!(!text.contains("not calculated\n"), "{text}");
}

/// REP-2: a calc reading a Rust cell that can't run here is NOT CALCULATED with the reason, as
/// one reading a Python cell is; so is one reading a cell kind that can't run.
#[test]
fn inputs_from_a_code_cell_that_hasnt_run_are_not_calculated() {
    let mut rust = cell(CellKind::Rust, "R", "a1", "let m = n * 2.0;");
    rust.defines = vec!["m".into()];
    rust.reads = vec!["n".into()];
    let mut py = cell(CellKind::Python, "P", "a3", "p = 2");
    py.defines = vec!["p".into()];
    let mut tex = cell(CellKind::Tex, "X", "a5", "x");
    tex.defines = vec!["t".into()];
    let cells = [
        cell(CellKind::Calc, "N", "a0", "n = 4"),
        rust,
        cell(CellKind::Calc, "FROM_R", "a2", "y = m + 1 = ?"),
        py,
        cell(CellKind::Calc, "FROM_P", "a4", "z = p + 1 = ?"),
        tex,
        cell(CellKind::Calc, "FROM_X", "a6", "w = t + 1 = ?"),
    ];
    let (report, r) = report_of(&cells);
    for (id, says) in [("FROM_R", "m comes from a Rust cell; Rust isn't set up yet"), ("FROM_P", "p comes from a Python cell; Python isn't set up yet"), ("FROM_X", "t comes from a cell that can't run yet")] {
        assert_eq!(status_of(&report, id), &Status::NotCalculated { reason: says.into() }, "{id}");
        assert_eq!(r[id].error.as_deref(), Some(says), "{id}: the editor still shows why");
    }
}

/// REP-3: the provenance block says how numbers were shown and whose setting that was, so a
/// report of the same version made with other settings says why it differs.
#[test]
fn the_provenance_says_whose_number_display_it_used() {
    let app = crate::engine::NumberFormat { separators: "1 000 000,".into(), format: "f3".into() };
    let mut meta = cell(CellKind::Meta, "META", "a0", "");
    assert_eq!(crate::report::number_display(std::slice::from_ref(&meta), &app), "1 000 000, · f3 (this computer's settings; the document sets none)");
    meta.attrs = serde_json::json!({ "numbers": { "format": "h4" } });
    assert_eq!(crate::report::number_display(std::slice::from_ref(&meta), &app), "1 000 000, · h4 (separators: this computer's setting; precision: the document's)");
    meta.attrs = serde_json::json!({ "numbers": { "separators": "1,000,000.", "format": "f3" } });
    assert_eq!(crate::report::number_display(std::slice::from_ref(&meta), &app), "1,000,000. · f3 (the document's settings)");
    // A value the engine doesn't know is not the document's: the app's applies.
    meta.attrs = serde_json::json!({ "numbers": { "separators": "nonsense" } });
    assert_eq!(crate::report::number_display(std::slice::from_ref(&meta), &app), "1 000 000, · f3 (this computer's settings; the document sets none)");

    // The same cells printed under two app settings differ, and the PDF says which was used.
    let cells = [cell(CellKind::Calc, "A", "a1", "a = 12345.6789 = ?")];
    let mut texts = Vec::new();
    for numbers in [crate::engine::NumberFormat::default(), app.clone()] {
        let mut e = crate::engine::Engine::new();
        e.numbers = numbers.clone();
        let r = e.run(&cells);
        let (report, _) = crate::report::build(&cells, &r, &DocFacts { numbers, ..facts() }, &ReportStyle::default(), &|_, _| None, &|_, _| Err("none".into()));
        texts.push(pdf_text(&report, &[]));
    }
    in_order(&texts[0], &["12,345.6789", "Number display", "1,000,000. · h15 (this computer's settings; the document sets none)"]);
    in_order(&texts[1], &["12 345,679", "Number display", "1 000 000, · f3 (this computer's settings; the document sets none)"]);
}

/// REP-3: a report sees only its own fonts (and the system families its house style names),
/// so a character they lack isn't silently drawn with whatever this computer has; it is a
/// warning instead, which the export passes on.
#[test]
fn a_character_the_report_fonts_lack_is_a_warning() {
    let cells = [cell(CellKind::Prose, "P", "a0", r#"{"type":"paragraph","content":[{"type":"text","text":"Load ≤ 5 kN, σ = 3 MPa, 東京"}]}"#)];
    let (report, _) = report_of(&cells);
    let r = cruncha_report::render(&report, vec![]).unwrap();
    let w = r.warnings.join("; ");
    assert!(w.contains("no font in the report has") && w.contains("U+6771") && w.contains("U+4EAC"), "{w}");
    assert!(!w.contains("U+2264") && !w.contains("U+03C3"), "≤ and σ are in the bundled fonts: {w}");
    let same = cruncha_report::render(&report, vec![]).unwrap();
    assert_eq!(r.pdf, same.pdf);
}

/// Which scripts the report's own fonts cover (REP-3, ADR-0041): Inter, Libertinus Serif, New
/// Computer Modern and DejaVu Sans Mono, then the bundled Noto Sans Thai and Noto Emoji; CJK
/// only with the downloaded Noto Sans CJK, which a small fixture font stands in for here
/// (`crates/cruncha-report/tests/fixtures/cjk-fixture.ttf`; tests never download).
#[test]
fn which_scripts_the_report_fonts_cover() {
    let cjk = cruncha_report::ExtraFonts::from_data(
        vec![include_bytes!("../../../crates/cruncha-report/tests/fixtures/cjk-fixture.ttf").to_vec()],
        "Cruncha Test CJK",
    );
    let samples = [
        ("Latin, accents", "Ærøskøbing façade naïve", true),
        ("Greek", "σ τ φ Ω", true),
        ("Cyrillic", "Прочность", true),
        ("Hebrew", "שלום", true),
        ("Math and units", "≤ ≥ ± × ÷ ° µ ² ³ √ ∑ ∞", true),
        ("Arrows and boxes", "→ ← ↑ ↓ ■ □", true),
        ("Chinese", "钢结构", false),
        ("Japanese", "鉄骨かな", false),
        ("Korean", "강구조", false),
        ("Arabic", "خرسانة", true),
        ("Devanagari", "इस्पात", true),
        ("Thai", "เหล็ก", true),
        ("Emoji", "😀", true),
    ];
    for (name, text, covered) in samples {
        let json = serde_json::json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] }).to_string();
        let (report, _) = report_of(&[cell(CellKind::Prose, "P", "a0", &json)]);
        let r = cruncha_report::render(&report, vec![]).unwrap();
        let boxes = r.warnings.iter().any(|w| w.starts_with("no font in the report has"));
        assert_eq!(!boxes, covered, "{name}: {:?}", r.warnings);
        // The export asks for the CJK font exactly when CJK text prints as boxes.
        let cjk_text = matches!(name, "Chinese" | "Japanese" | "Korean");
        assert_eq!(crate::report_fonts::need(&r.missing, false).is_some(), cjk_text, "{name}");
        // With the CJK font present, everything is covered.
        let with = cruncha_report::render_in(cruncha_report::CALC_PACKAGE, &report, vec![], &cjk).unwrap();
        assert!(with.missing.is_empty(), "{name} with the CJK font: {:?}", with.warnings);
        if !cjk_text {
            assert_eq!(with.pdf, r.pdf, "{name}: the CJK font changes nothing else");
        }
    }
}

/// REP-4: a calc whose TeX the converter can't translate prints its plain-text line with a
/// note saying so, and the export counts it.
#[test]
fn a_calc_the_report_cant_typeset_says_so() {
    let cells = [cell(CellKind::Calc, "A", "a0", "a = 2 = ?")];
    let mut r = crate::engine::Engine::new().run(&cells);
    r.get_mut("A").unwrap().tex = r"a = \unknowncommand{2}".into();
    let (report, _) = crate::report::build(&cells, &r, &facts(), &ReportStyle::default(), &|_, _| None, &|_, _| Err("none".into()));
    let Block::Calc { math, math_error, text, .. } = &report.blocks[0] else { panic!() };
    assert!(math.is_empty() && math_error.as_deref().is_some_and(|e| e.contains("unknowncommand")), "{math_error:?}");
    assert_eq!(crate::report::counts(&report).math_as_text, 1);
    let shown = pdf_text(&report, &[]);
    in_order(&shown, &[text.as_str(), "Printed as plain text: the report couldn’t typeset it"]);
}

/// REP-5: the content hash changes with a description, the title block or the number display
/// (the meta cell's attributes), and with a cell's place; not with how attributes are ordered.
#[test]
fn the_content_hash_covers_descriptions_settings_and_order() {
    let a = cell(CellKind::Calc, "A", "a0", "a = 2");
    let b = cell(CellKind::Calc, "B", "a1", "b = 3");
    let base = crate::report::content_hash(&[a.clone(), b.clone()]);
    let mut described = a.clone();
    described.attrs = serde_json::json!({ "description": "Span" });
    assert_ne!(crate::report::content_hash(&[described.clone(), b.clone()]), base, "a description");
    assert_ne!(crate::report::content_hash(&[b.clone(), a.clone()]), base, "the order");
    let mut meta = cell(CellKind::Meta, "M", "", "");
    meta.attrs = serde_json::json!({ "report": { "title": { "project": "X", "client": "Y" } }, "numbers": { "format": "f2" } });
    let mut reordered = meta.clone();
    reordered.attrs = serde_json::from_str(r#"{"numbers":{"format":"f2"},"report":{"title":{"client":"Y","project":"X"}}}"#).unwrap();
    assert_eq!(crate::report::content_hash(&[meta.clone(), a.clone()]), crate::report::content_hash(&[reordered, a.clone()]), "key order");
    let mut other = meta.clone();
    other.attrs["numbers"]["format"] = "f3".into();
    assert_ne!(crate::report::content_hash(&[meta.clone(), a.clone()]), crate::report::content_hash(&[other, a.clone()]), "the number display");
    // No attributes and an empty object are the same thing.
    let mut empty = a.clone();
    empty.attrs = serde_json::json!({});
    let mut null = a.clone();
    null.attrs = serde_json::Value::Null;
    assert_eq!(crate::report::content_hash(&[empty]), crate::report::content_hash(&[null]));
}

/// REP-6: a rendition of a type the report can't hold is IMAGE MISSING with the reason, not a
/// file under the wrong extension.
#[test]
fn a_rendition_of_an_unknown_type_is_image_missing() {
    let asset = "ab".repeat(32);
    let i = cruncha_prose::Image { asset: asset.clone(), mime: "image/webp".into(), px: [10, 10], ..Default::default() };
    let mut c = cell(CellKind::Prose, "I", "a0", &cruncha_prose::to_json(&cruncha_prose::Block::Image(Box::new(i))));
    c.assets = vec![asset];
    let cells = [c];
    let webp = |_: &str, _: &crate::images::View| Ok((b"RIFF....WEBP".to_vec(), "image/webp"));
    let jpeg = |_: &str, _: &crate::images::View| Ok((b"\xff\xd8\xff".to_vec(), "image/jpeg"));
    let (report, files) = crate::report::build(&cells, &HashMap::new(), &facts(), &ReportStyle::default(), &|_, _| None, &webp);
    assert!(matches!(&report.blocks[0], Block::Image { path: None, reason: Some(r), .. } if r.contains("image/webp")), "{:?}", report.blocks[0]);
    assert!(files.is_empty());
    assert_eq!(crate::report::counts(&report).images_missing, 1);
    let (report, _) = crate::report::build(&cells, &HashMap::new(), &facts(), &ReportStyle::default(), &|_, _| None, &jpeg);
    assert!(matches!(&report.blocks[0], Block::Image { path: Some(p), .. } if p == "/img/I.jpg"));
}

/// Package 6's leftover: a stored result from elsewhere prints its host and date as what its
/// record says, never as fact; one this installation stored prints no note.
#[test]
fn a_foreign_stored_result_is_printed_as_its_records_claim() {
    use crate::engine::{PyView, StoredFrom};
    let mut code = cell(CellKind::Python, "P", "a0", "x = 1");
    code.defines = vec!["x".into()];
    let cells = [code];
    let with = |by: &str, elsewhere: bool, other_env: bool| {
        let mut view = crate::engine::Engine::new().run(&cells)["P"].python.clone().unwrap_or_else(|| panic!("a view"));
        view.state = PyState::Done;
        view.note = None;
        view.stored = Some(StoredFrom { by: by.into(), at_us: 1_795_183_770_909_000, env: "env-abc".into(), elsewhere, other_env });
        let r = HashMap::from([("P".to_string(), CellResult { python: Some(PyView { ..view }), ..CellResult::default() })]);
        let (report, _) = crate::report::build(&cells, &r, &facts(), &ReportStyle::default(), &|_, _| None, &|_, _| Err("none".into()));
        match &report.blocks[0] {
            Block::Code { provenance, .. } => provenance.clone(),
            b => panic!("{b:?}"),
        }
    };
    assert_eq!(
        with("user:mallory@office-mac", true, false).as_deref(),
        Some("Not run on this computer: a stored result (its record says computed on office-mac, 2026-11-20)")
    );
    assert_eq!(with("user:me@here", false, false), None, "stored by this installation: its own run");
    let n = with("user:x@evil\u{7}\u{1b}[31mhost", true, true).unwrap();
    assert!(n.starts_with("Not run on this computer: a stored result from a different Python environment (env-abc;") && !n.contains('\u{1b}'), "{n}");
    assert_eq!(with("", true, false).as_deref(), Some("Not run on this computer: a stored result (its record gives no computer, dated 2026-11-20)"));
}

/// Every separator style of ADR-0034 prints as it says, in the PDF's text.
#[test]
fn each_number_style_prints_as_the_document_says() {
    let want = [
        ("1,000,000.", "1,234,567.891"),
        ("1.000.000,", "1.234.567,891"),
        ("1 000 000,", "1 234 567,891"),
        ("1 000 000.", "1 234 567.891"),
        ("1’000’000.", "1’234’567.891"),
        ("1,00,000.", "12,34,567.891"),
    ];
    assert_eq!(want.len(), crate::engine::SEPARATORS.len(), "a style without a check");
    for (sep, shown) in want {
        let mut meta = cell(CellKind::Meta, "META", "a0", "");
        meta.attrs = serde_json::json!({ "numbers": { "separators": sep } });
        let cells = [meta, cell(CellKind::Calc, "BIG", "a1", "big = 1234567.891 = ?")];
        let (report, _) = report_of(&cells);
        let text = pdf_text(&report, &[]);
        in_order(&text, &[shown, "Number display", &format!("{sep} · h15 (separators: the document's; precision: this computer's setting)")]);
    }
}

// ---------------------------------------------------------------------------------------
// The second pass: every block kind and state

const PY: [&str; 8] = ["P_TEXT", "P_TABLE", "P_PNG", "P_FIG1", "P_FIG2", "P_ERR", "P_BLOCKED", "P_EDITED"];
const RS: [&str; 2] = ["R_DONE", "R_ERR"];

#[tokio::test(flavor = "multi_thread")]
async fn every_block_kind_and_state_prints_as_it_should() {
    let py = python_base();
    let rs = rust_base();
    eprintln!("Python environment: {}; Rust toolchain: {}", py.is_some(), rs.is_some());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("every-block.cruncha");
    // Each "computer" has its own preferences folder: trust and the runs it stored.
    let prefs = |name: &str| {
        let d = dir.path().join(name);
        std::fs::create_dir_all(&d).unwrap();
        Some(d.join("preferences.json"))
    };
    let mut session = Session::new(prefs("here")).with_image_cache(dir.path().join("renditions")).with_figure_cache(dir.path().join("figures"));
    if let Some(b) = &py {
        session = session.with_python(b.clone(), worker());
    }
    if let Some(b) = &rs {
        session = session.with_test_rust(b.clone()).await;
    }
    session.create(&path).await.unwrap();

    // Images: a PNG, an SVG, and one whose file will go missing.
    let mut stored = Vec::new();
    for (name, bytes) in [("photo.png", picture(1200, 800)), ("drawing.svg", SVG.as_bytes().to_vec()), ("lost.png", picture(300, 200))] {
        match session.import_images(vec![(name.into(), bytes)], Some(false)).await.unwrap().remove(0) {
            crate::session::ImportOutcome::Stored { image } => stored.push(image),
            other => panic!("{name}: {other:?}"),
        }
    }
    let img = |i: usize| cruncha_prose::Image { asset: stored[i].asset.clone(), mime: stored[i].mime.clone(), px: stored[i].px, ..Default::default() };
    let image = |i: cruncha_prose::Image| cruncha_prose::Block::Image(Box::new(i));
    let (photo, svg, lost) = (0, 1, 2);

    let mut d = Doc { cells: Vec::new(), n: 0 };
    d.md(
        "P",
        "# Loads\n\nA paragraph with **bold**, *italic*, `code`, a [link](https://example.com/aisc), H<sub>2</sub>O and x<sup>2</sup>.\n\n\
         ## Dead and live\n\n- First bullet\n- Second bullet\n\n3. Ordered three\n4. Ordered four\n\n> A quoted note on the loads.\n\n---\n",
    );
    d.calc("L", "L = 12.5 m", "Span");
    d.calc("W", "w = 3.2 kN/m", "Line load");
    d.calc("M", "M = w × L^2 / 8 = ?? kN·m", "Midspan moment");
    d.calc("MK", "M_k = M = ?? kip·ft", "The same in kip·ft");
    d.calc("BIG", "big = 1234567.891 = ?", "Separators");
    d.calc("A0", "a_0 = 12 m", "");
    d.calc("F0", "F_0 = 3.5 kN", "");
    d.calc("LONG", "R = sqrt((w × L / 2)^2 + (M / L)^2 + (w × L^2 / a_0)^2 + F_0^2 + (w × L / 3)^2 + (M / (2 × L))^2 + (w × L / 4)^2) = ?? kN", "A long expression");
    d.calc("KM", "K = [1, 2; 3, 4] = ?", "A matrix");
    d.calc("DF", "T = matrix2table([1, 2; 3, 4], [\"x\", \"y\"], [\"a\", \"b\"]) = ?", "A data frame");
    d.calc("F2", "format = \"f2\"", "");
    d.calc("THIRD", "third = 1 / 3 = ?", "Two places");
    d.calc("FE", "format = \"e3\"", "");
    d.calc("EXP", "ex = 12345.678 = ?", "Exponent");
    d.calc("FR", "format = \"r3\"", "");
    d.calc("SIG", "sg = 0.0123456 = ?", "Three significant");
    d.calc("FH", "format = \"h15\"", "");
    d.calc("PASS", "@test M ≤ 75 'kN·m'", "Moment holds");
    d.calc("FAIL", "@test M ≤ 50 'kN·m'", "Moment too high, on purpose");
    d.calc("TEST5", "@test 5", "Not a comparison");
    d.calc("ERR", "y = nowhere × 2 = ?", "An undefined name");
    d.calc("TWO", "b = L + 1 = ?, c = L + 2 = ?", "Two results in one calc");
    d.calc("NOSEL", "q_4 = L / 4", "No selector");
    d.md("Q", "\\pagebreak\n\n# Pictures\n");
    d.image("IMG_PLAIN", image(cruncha_prose::Image { width: 0.5, ..img(photo) }));
    d.image("IMG_CAP", image(cruncha_prose::Image { width: 0.6, caption: "A captioned photo".into(), ..img(photo) }));
    d.image("IMG_CROP", image(cruncha_prose::Image { width: 0.4, crop: Some([0, 0, 600, 400]), caption: "Cropped to the red corner".into(), ..img(photo) }));
    d.image("IMG_TURN", image(cruncha_prose::Image { width: 0.3, orient: 1, caption: "Turned a quarter".into(), ..img(photo) }));
    d.image("IMG_ROT", image(cruncha_prose::Image { width: 0.4, angle: 12.0, caption: "Rotated 12 degrees".into(), ..img(photo) }));
    d.image("IMG_ADJ", image(cruncha_prose::Image { width: 0.4, adjust: r#"{"brightness":0.3,"contrast":0.2}"#.into(), caption: "Brighter".into(), ..img(photo) }));
    d.image("IMG_ANN", image(cruncha_prose::Image {
        width: 0.6,
        caption: "Annotated".into(),
        overlay: r##"[{"id":"a","type":"leader","x1":0.4,"y1":0.3,"x2":0.7,"y2":0.7,"color":"#d62728","width":0.004,"text":"Peak 212 MPa","size":0.05}]"##.into(),
        ..img(photo)
    }));
    d.image("ROW2", cruncha_prose::Block::ImageRow(vec![
        cruncha_prose::Image { width: 0.49, caption: "Row left".into(), ..img(photo) },
        cruncha_prose::Image { width: 0.49, caption: "Row right".into(), ..img(svg) },
    ]));
    d.image("ROW3", cruncha_prose::Block::ImageRow(vec![
        cruncha_prose::Image { width: 0.32, ..img(photo) },
        cruncha_prose::Image { width: 0.32, orient: 2, ..img(photo) },
        cruncha_prose::Image { width: 0.32, ..img(svg) },
    ]));
    d.image("IMG_SVG", image(cruncha_prose::Image { width: 0.5, caption: "An SVG drawing".into(), ..img(svg) }));
    d.image("IMG_LOST", image(cruncha_prose::Image { width: 0.5, caption: "A lost file".into(), ..img(lost) }));
    d.md("C", "# Code\n");
    d.code(CellKind::Python, "P_TEXT", "print(\"hello from Python\")\nq = 2 * L", &["q"], &["L"]);
    d.calc("Q2", "q_2 = q / 5 = ?? m", "From Python");
    d.push(CellKind::Python, "P_TABLE", "import polars as pl\npl.DataFrame({\"bar\": [\"#4\", \"#5\", \"#6\"], \"area\": [0.20, 0.31, 0.44]})");
    d.push(CellKind::Python, "P_PNG", "import matplotlib.pyplot as plt\nfig, ax = plt.subplots(figsize=(4, 2))\nax.plot([0, 1, 2, 3], [0, 1, 4, 9])\nax.set_title(\"Parabola from matplotlib\")");
    d.push(CellKind::Python, "P_FIG1", "import plotly.graph_objects as go\nfrom cruncha import show\nshow(go.Figure(go.Scatter(x=[0, 1, 2], y=[0, 1, 4], name=\"drawn-line\")))");
    d.push(CellKind::Python, "P_FIG2", "import plotly.graph_objects as go\nfrom cruncha import show\nshow(go.Figure(go.Scatter(x=[0, 1, 2], y=[4, 1, 0], name=\"undrawn-line\")))");
    d.code(CellKind::Python, "P_ERR", "bad = 1\nraise ValueError(\"on purpose\")", &["bad"], &[]);
    d.code(CellKind::Python, "P_BLOCKED", "z = bad + 1", &["z"], &["bad"]);
    d.calc("FROMBAD", "bb = bad + 1 = ?", "From a failed cell");
    d.code(CellKind::Python, "P_EDITED", "e = 1", &["e"], &[]);
    d.calc("N", "n = 4", "");
    d.code(CellKind::Rust, "R_DONE", "let r = n * 3.0;", &["r"], &["n"]);
    d.calc("RR", "rr = r + 1 = ?", "From Rust");
    d.code(CellKind::Rust, "R_ERR", "let s: f64 = \"text\";", &["s"], &[]);
    session.commit(d.cells.iter().cloned().map(up).collect(), "every block").await.unwrap();

    // Title block, options and the document's own separators (its precision is the app's).
    let mut settings = session.document_settings().await.unwrap();
    settings.report.title = cruncha_report::TitleBlock {
        title: "Every block kind".into(),
        subject: "The report's second pass".into(),
        project: "Riverside Bridge".into(),
        project_number: "P-1234".into(),
        client: "County Roads".into(),
        prepared_by: "A. Author".into(),
        checked_by: "C. Checker".into(),
        approved_by: "E. Approver".into(),
    };
    settings.report.options.image_dpi = 150;
    settings.numbers = DocumentNumbers { separators: Some("1.000.000,".into()), format: None };
    session.set_document_settings(settings).await.unwrap();

    let (has_py, has_rs) = (py.is_some(), rs.is_some());
    if has_py || has_rs {
        session.run_python(None).await.unwrap();
        let ids: Vec<&str> = PY.iter().filter(|_| has_py).chain(RS.iter().filter(|_| has_rs)).copied().collect();
        settle(&mut session, &ids).await;
        // The app draws one figure for the report; the other stays undrawn.
        for job in session.figures_to_render(&At::default()).await.unwrap() {
            if job.spec.contains("drawn-line") && !job.spec.contains("undrawn") {
                session.put_figure(&job.key, include_str!("../../../crates/cruncha-report/tests/fixtures/plotly-line.svg")).unwrap();
            }
        }
        session.flush_results().await.unwrap();
    }
    let v_a = session.info().await.unwrap().version;
    session.snapshot("A", "Issued for review").await.unwrap();

    // A revision: a heavier load, then an edit that hasn't run; then a lost image file.
    let edited = |id: &str, src: &str| {
        let mut c = d.cells.iter().find(|c| c.id == id).unwrap().clone();
        c.source = src.into();
        up(c)
    };
    session.commit(vec![edited("W", "w = 3.6 kN/m")], "heavier").await.unwrap();
    let v_past = session.info().await.unwrap().version;
    session.commit(vec![edited("P_EDITED", "e = 2")], "edit e").await.unwrap();
    session.snapshot("B", "Revised load").await.unwrap();
    std::fs::remove_file(cruncha_store::asset_file_in(&path, &stored[lost].asset).expect("the asset's file")).unwrap();

    // The latest version.
    let (latest, files) = session.report_at(&At::default()).await.unwrap();
    keep("latest", &latest, &files);
    let a = cruncha_report::render(&latest, files.clone()).unwrap();
    let b = cruncha_report::render(&latest, files.clone()).unwrap();
    assert_eq!(a.pdf, b.pdf, "same report, same bytes");
    assert!(a.warnings.is_empty(), "{:?}", a.warnings);
    let (again, again_files) = session.report_at(&At::default()).await.unwrap();
    assert_eq!(cruncha_report::render(&again, again_files).unwrap().pdf, a.pdf, "same version, same PDF");
    let text = pdf_text(&latest, &files);

    // Statuses, from the report itself (never from display text).
    for (id, want) in [("PASS", "pass"), ("FAIL", "fail"), ("TEST5", "error"), ("ERR", "error"), ("TWO", "nc"), ("NOSEL", "nc"), ("M", "ok"), ("FROMBAD", "nc")] {
        let got = match status_of(&latest, id) {
            Status::Ok => "ok",
            Status::Pass => "pass",
            Status::Fail => "fail",
            Status::Error { .. } => "error",
            Status::NotCalculated { .. } => "nc",
        };
        assert_eq!(got, want, "{id}: {:?}", status_of(&latest, id));
    }
    // Cover: title block, revisions, summary, contents.
    in_order(&text, &[
        "CALCULATION", "Every block kind", "The report's second pass", "Riverside Bridge", "P-1234", "County Roads",
        "A. Author", "C. Checker", "E. Approver", "Revisions", "A", "Issued for review", "B", "Revised load",
        "Summary", "1 of 3 checks OK", "1 NOT OK", "1 check in error", "cells with problems", "Contents", "Loads", "Pictures", "Code",
    ]);
    // The calculation, in document order, numbers as the document says (comma decimal).
    let body = &text[text.find("\u{c}").expect("pages")..];
    let body = &body[body.find("1 Loads").expect("the first heading, numbered")..];
    in_order(body, &[
        "1 Loads", "A paragraph with", "bold", "italic", "code", "link", "1.1 Dead and live", "First bullet", "Second bullet",
        "Ordered three", "Ordered four", "A quoted note on the loads.",
        "Span", "Line load", "70,3125", "Midspan moment", "51,85983", "The same in kip·ft", "1.234.567,891", "Separators",
        "A long expression", "A matrix", "A data frame", "0,33", "Two places", "1,23", "Exponent", "0,0123", "Three significant",
        "Moment holds", "OK", "Moment too high, on purpose", "NOT OK", "Not a comparison", "ERROR", "a test needs a comparison",
        "An undefined name", "ERROR", "Variable nowhere not found", "Two results in one calc", "NOT CALCULATED", "asks for 2 results",
        "No selector", "NOT CALCULATED", "isn't calculated",
        "2 Pictures", "Figure 1", "A captioned photo", "Figure 2", "Cropped to the red corner", "Figure 3", "Turned a quarter",
        "Figure 4", "Rotated 12 degrees", "Figure 5", "Brighter", "Figure 6", "Annotated", "Figure 8: Row right", "Figure 7: Row left",
        "Figure 9", "An SVG drawing", "IMAGE MISSING", "Figure 10", "A lost file", "3 Code", "PYTHON",
    ]);
    // REP-10: no engine placeholders or TeX markup in print; REP-9: the long line fits.
    assert!(!text.contains('〖') && !text.contains("$nowhere$") && !text.contains("$?$"), "{text}");
    assert_eq!(status_of(&latest, "LONG"), &Status::Ok);
    // REP-14: E notation prints as the app shows it, one tight number.
    assert!(text.contains("ex = 12.345,678 = 1,23e4"), "{text}");
    let Some(Block::Calc { math_short, .. }) = latest.blocks.iter().find(|b| matches!(b, Block::Calc { id, .. } if id == "LONG")) else { unreachable!() };
    assert!(!math_short.is_empty() && !math_short.contains("0000ff"), "{math_short}");
    in_order(&text, &["A long expression", "55,7393837986212 kN", "Substituted values not printed: the line is wider than the page.", "A matrix"]);
    if has_py {
        for id in ["P_TEXT", "P_TABLE", "P_PNG", "P_FIG1", "P_FIG2"] {
            assert_eq!(status_of(&latest, id), &Status::Ok, "{id}");
        }
        assert!(matches!(status_of(&latest, "P_ERR"), Status::Error { message } if message.contains("on purpose")));
        assert!(matches!(status_of(&latest, "P_BLOCKED"), Status::NotCalculated { .. }));
        assert!(matches!(status_of(&latest, "P_EDITED"), Status::NotCalculated { reason } if reason.contains("edited")));
        in_order(body, &[
            "3 Code", "PYTHON", "hello from Python", "Defines", "5 m", "From Python",
            "PYTHON", "bar", "area", "#4", "PYTHON", "PYTHON", "PYTHON", "FIGURE NOT RENDERED",
            "PYTHON", "ERROR", "on purpose", "PYTHON", "NOT CALCULATED", "From a failed cell", "NOT CALCULATED",
            "PYTHON", "NOT CALCULATED", "edited since it last ran",
        ]);
    } else {
        // What a computer without Python prints: every Python cell, and every calc reading one,
        // NOT CALCULATED because Python can't run here (never an error, never a pass).
        for id in ["P_TEXT", "P_TABLE", "P_PNG", "P_FIG1", "P_FIG2", "P_ERR", "P_BLOCKED", "P_EDITED"] {
            assert!(matches!(status_of(&latest, id), Status::NotCalculated { reason } if reason.contains("Python isn't set up")), "{id}: {:?}", status_of(&latest, id));
        }
        for id in ["Q2", "FROMBAD"] {
            assert!(matches!(status_of(&latest, id), Status::NotCalculated { reason } if reason.contains("comes from a Python cell; Python isn't set up")), "{id}: {:?}", status_of(&latest, id));
        }
        in_order(body, &[
            "3 Code", "PYTHON", "NOT CALCULATED", "Python isn't set up", "From Python", "NOT CALCULATED", "comes from a Python cell",
            "From a failed cell", "NOT CALCULATED", "comes from a Python cell",
        ]);
    }
    if has_rs {
        assert_eq!(status_of(&latest, "R_DONE"), &Status::Ok);
        assert!(matches!(status_of(&latest, "R_ERR"), Status::Error { .. }));
        in_order(body, &["RUST", "Defines", "r = 12", "13", "From Rust", "RUST", "ERROR", "mismatched types"]);
    } else {
        // REP-2: a calc reading a Rust cell that can't run here is not calculated, not an error.
        assert!(matches!(status_of(&latest, "RR"), Status::NotCalculated { reason } if reason.contains("Rust")), "{:?}", status_of(&latest, "RR"));
        in_order(body, &["RUST", "NOT CALCULATED", "From Rust", "NOT CALCULATED", "comes from a Rust cell"]);
    }
    in_order(body, &[
        "Provenance", "Document", "every-block.cruncha", "Version", "(snapshot B)", "Content hash", "Number display",
        "1.000.000, · h15 (separators: the document's; precision: this computer's setting)",
    ]);

    // The snapshot: its own numbers (the lighter load) and only its revision.
    let (snap, snap_files) = session.report_at(&At { version: None, ref_name: Some("A".into()) }).await.unwrap();
    keep("snapshot-a", &snap, &snap_files);
    assert_eq!(snap.provenance.version, v_a);
    let st = pdf_text(&snap, &snap_files);
    in_order(&st, &["Every block kind", "Revisions", "A", "Issued for review", "Summary"]);
    assert!(!st.contains("Revised load"), "B came later");
    in_order(&st, &["1 Loads", "62,5", "Midspan moment", "(snapshot A)"]);
    assert!(st.contains("IMAGE MISSING"), "the lost file is gone for every version");
    if has_py {
        assert_eq!(status_of(&snap, "P_EDITED"), &Status::Ok, "A's e = 1 ran and was stored");
    }

    // A past version that is no snapshot: no "(snapshot …)", revisions up to it.
    let (past, past_files) = session.report_at(&At { version: Some(v_past), ref_name: None }).await.unwrap();
    keep("past", &past, &past_files);
    let pt = pdf_text(&past, &past_files);
    // REP-13: it isn't revision A (it has edits since), so the cover and footer say Draft.
    let draft = format!("Version {v_past}: edited since A");
    in_order(&pt, &["Revision Draft", "Revisions", "A", "Issued for review", "Draft", &draft, "Rev Draft", "1 Loads", "70,3125", "Provenance"]);
    assert!(!pt.contains("(snapshot") && !pt.contains("Revised load"), "{pt}");
    if has_py {
        // REP-15: a cell blocked by a failed one, and a calc reading the failed one, give the
        // same reasons for a past version as for the latest (not "no stored result").
        for id in ["P_BLOCKED", "FROMBAD"] {
            let (now, then) = (status_of(&latest, id), status_of(&past, id));
            assert!(matches!(then, Status::NotCalculated { reason } if !reason.contains("no stored result")), "{id}: {then:?}");
            assert_eq!(then, now, "{id}");
        }
    }
    session.flush_results().await.unwrap();
    session.close_all().await;

    // Another computer: a fresh installation, the document not trusted there, the stored
    // results not run there. Nothing runs; the report says where each output came from.
    let mut other = Session::new(prefs("there")).with_image_cache(dir.path().join("renditions2"));
    if let Some(b) = &py {
        other = other.with_python(b.clone(), worker());
    }
    if let Some(b) = &rs {
        other = other.with_test_rust(b.clone()).await;
    }
    other.open(&path).await.unwrap();
    let (there, there_files) = other.report_at(&At::default()).await.unwrap();
    keep("elsewhere", &there, &there_files);
    let tt = pdf_text(&there, &there_files);
    if has_py {
        let Some(Block::Code { provenance, status, .. }) = there.blocks.iter().find(|b| matches!(b, Block::Code { id, .. } if id == "P_TEXT")) else { unreachable!() };
        assert_eq!(status, &Status::Ok, "shown from its stored result");
        let note = provenance.as_deref().expect("a note on where it came from");
        assert!(note.starts_with("Not run on this computer") && note.contains("its record says computed on"), "{note}");
        assert!(matches!(status_of(&there, "P_EDITED"), Status::NotCalculated { .. }), "{:?}", status_of(&there, "P_EDITED"));
        in_order(&tt, &["code cells not reproduced here", "not computed on this computer", "3 Code", "PYTHON", "Not run on this computer"]);
    } else {
        // Nothing was stored where it was written, so nothing is shown here either.
        assert!(matches!(status_of(&there, "P_TEXT"), Status::NotCalculated { .. }), "{:?}", status_of(&there, "P_TEXT"));
        assert!(matches!(status_of(&there, "FROMBAD"), Status::NotCalculated { .. }), "{:?}", status_of(&there, "FROMBAD"));
    }
    other.close_all().await;
}

/// ADR-0050: a `plot` calc prints its chart as vector graphics after its line, captioned with
/// its description, in the units it asked for; the same chart is the same bytes.
#[test]
fn a_chart_prints_after_its_calc() {
    let mut desc = cell(CellKind::Calc, "P", "a3", "moment = plot(M(x, w, L), x, 0 'm', L) = ?? kN·m, m");
    desc.attrs = serde_json::json!({ "description": "Bending moment along the beam" });
    let cells = [
        cell(CellKind::Calc, "L", "a0", "L = 6 'm'"),
        cell(CellKind::Calc, "W", "a1", "w = 4 'kN/m'"),
        cell(CellKind::Calc, "M", "a2", "M(x, w, L) = w × x × (L - x) / 2"),
        desc,
    ];
    let mut e = crate::engine::Engine::new();
    let r = e.run(&cells);
    let chart = r["P"].chart.as_ref().expect("the calc's chart");
    assert_eq!((chart.y.unit.as_str(), chart.x.unit.as_str()), ("kN·m", "m"));
    let (report, files) = crate::report::build(&cells, &r, &facts(), &ReportStyle::default(), &|_, _| None, &|_, _| Err("none".into()));
    let at = report.blocks.iter().position(|b| matches!(b, Block::Calc { id, .. } if id == "P")).unwrap();
    match &report.blocks[at + 1] {
        Block::Image { id, path: Some(path), caption, alt, .. } => {
            assert_eq!((id.as_str(), caption.as_str()), ("P-chart", "Bending moment along the beam"));
            assert_eq!(alt, "Chart: M against x");
            let svg = &files.iter().find(|(p, _)| p == path).expect("the chart's file").1;
            assert_eq!(svg, &cruncha_chart::render(chart, &cruncha_chart::PRINT).into_bytes());
        }
        b => panic!("the chart should follow its calc: {b:?}"),
    }
    // Agents read it as text (ADR-0050 §7): M = w x (L − x)/2 is 0 at the ends, 18 kN·m mid-span.
    let seen = crate::agents::result_view_for_tests(&r["P"]).outputs;
    assert_eq!(seen[0], "chart: M (kN·m) against x (m)");
    assert_eq!(seen[1], "series M: x from 0 to 6 m; least 0 kN·m at 0, greatest 18 kN·m at 3");
    let text = pdf_text(&report, &files);
    assert!(text.matches("Bending moment along the beam").count() >= 2, "the calc's description and the figure's caption: {text}");
}
