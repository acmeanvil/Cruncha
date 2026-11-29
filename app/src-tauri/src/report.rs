// SPDX-License-Identifier: GPL-3.0-or-later

//! Reports (spike S6): a version (the latest, a past one or a snapshot) and its results as a
//! `cruncha_report::Report`.
//!
//! The title block and report options live in the document's `meta` cell
//! (`attrs.report`), so they are versioned with the content. The house style is the
//! office's, from Preferences. Revisions are the document's snapshots.
//!
//! Nothing is evaluated here: a cell without a usable result is printed as NOT CALCULATED
//! with the reason, never as a pass.

use std::collections::HashMap;

use base64::Engine as _;
use cruncha_report::{Block, HouseStyle, Options, Output, Provenance, Report, Revision, Run, Status, TitleBlock};
use cruncha_store::{Cell, CellKind};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::engine::{CellResult, OutputView, PyState};
use crate::session::RefView;

/// What the report settings dialog edits: kept in the meta cell's `attrs.report`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReportSettings {
    pub title: TitleBlock,
    pub options: Options,
}

/// The office's report style (Preferences): the same for every document on this computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReportStyle {
    pub company: String,
    /// A PNG, JPEG or SVG file shown in the page header instead of the company name.
    pub logo_path: Option<String>,
    pub accent: String,
    /// `us-letter` or `a4`.
    pub paper: String,
}

impl Default for ReportStyle {
    fn default() -> Self {
        let h = HouseStyle::default();
        ReportStyle { company: String::new(), logo_path: None, accent: h.accent, paper: h.paper }
    }
}

/// The meta cell's report settings, or the defaults.
pub fn settings_of(cells: &[Cell]) -> ReportSettings {
    cells
        .iter()
        .find(|c| c.kind == CellKind::Meta)
        .and_then(|c| c.attrs.get("report"))
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

/// Everything about the document the report needs besides its cells and results.
pub struct DocFacts {
    pub name: String,
    pub id: String,
    pub version: u64,
    /// When the version was committed, milliseconds since the epoch.
    pub committed_ms: i64,
    pub refs: Vec<RefView>,
    pub python_env: Option<String>,
}

/// `2026-11-20T15:04:05Z` from milliseconds since the epoch (UTC; no time zone database).
pub fn iso_utc(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// SHA-256 over every cell's id, kind and source, in document order.
pub fn content_hash(cells: &[Cell]) -> String {
    let mut h = Sha256::new();
    for c in cells {
        h.update(c.id.as_bytes());
        h.update([0]);
        h.update(c.kind.as_str().as_bytes());
        h.update([0]);
        h.update(c.source.as_bytes());
        h.update([0xff]);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The report's text width in inches: the page less 2 cm margins each side (calc-package.typ;
/// the editor's `textWidthIn`).
pub fn text_width_in(paper: &str) -> f64 {
    let page_cm = if paper == "a4" { 21.0 } else { 21.59 };
    (page_cm - 4.0) / 2.54
}

/// How an image block prints (ADR-0031 §6): turned and cropped as in the editor, its printed
/// width × its resolution (the image's own `dpi`, else the document's) in pixels. A rendition is
/// never wider than the image, so nothing is upscaled.
pub fn print_view(i: &cruncha_prose::Image, paper: &str, default_dpi: u32) -> crate::images::View {
    let dpi = i.dpi.filter(|&d| d > 0).unwrap_or(default_dpi).clamp(72, 1200);
    let inches = i.width.clamp(0.1, 1.0) * text_width_in(paper);
    crate::images::View { orient: i.orient % 4, flip: i.flip, crop: i.crop, width: (inches * f64::from(dpi)).ceil() as u32, print: true }
}

/// Every image block's print rendition, as [`build`] will ask for them: (asset, view).
pub fn print_renditions(cells: &[Cell], style: &ReportStyle) -> Vec<(String, crate::images::View)> {
    let dpi = settings_of(cells).options.image_dpi;
    let paper = if style.paper == "a4" { "a4" } else { "us-letter" };
    cells
        .iter()
        .filter(|c| c.parent_id.is_none() && c.kind == CellKind::Prose)
        .flat_map(|c| match cruncha_prose::parse_json(&c.source) {
            cruncha_prose::Block::Image(i) => vec![*i],
            cruncha_prose::Block::ImageRow(row) => row,
            _ => vec![],
        })
        .filter(|i| cruncha_store::valid_asset_hash(&i.asset))
        .map(|i| (i.asset.clone(), print_view(&i, paper, dpi)))
        .collect()
}

/// Makes an image's print rendition: (asset, view) → bytes and MIME type, or why it can't.
pub type ImageSource<'a> = &'a dyn Fn(&str, &crate::images::View) -> Result<(Vec<u8>, &'static str), String>;

/// An image block, its rendition added to `files`; IMAGE MISSING (with the reason) when the
/// file can't be had.
fn image_block(id: &str, i: &cruncha_prose::Image, paper: &str, dpi: u32, image: ImageSource, files: &mut Vec<(String, Vec<u8>)>) -> Block {
    let made = if cruncha_store::valid_asset_hash(&i.asset) {
        image(&i.asset, &print_view(i, paper, dpi))
    } else {
        Err("the block names no image file".into())
    };
    let shapes = crate::overlay::shapes(&i.overlay);
    let (path, reason, overlay) = match made {
        Ok((bytes, mime)) => {
            let path = format!("/img/{id}.{}", if mime == "image/png" { "png" } else { "jpg" });
            // The annotations, over a frame of the picture's own shape (ADR-0031 §11).
            let (w, h) = crate::images::shown_size(i);
            let overlay = crate::overlay::svg(&shapes, w, h).map(|svg| {
                let p = format!("/img/{id}-overlay.svg");
                files.push((p.clone(), svg.into_bytes()));
                p
            });
            files.push((path.clone(), bytes));
            (Some(path), None, overlay)
        }
        Err(e) => {
            crate::applog::warn("report", format!("image {id} ({}) not printed: {e}", &i.asset[..i.asset.len().min(12)]));
            (None, Some(e), None)
        }
    };
    Block::Image {
        id: id.to_owned(),
        path,
        width: i.width.clamp(0.1, 1.0),
        caption: i.caption.clone(),
        alt: i.alt.clone(),
        asset: i.asset.clone(),
        reason,
        overlay,
        unknown_annotations: crate::overlay::unknown(&shapes),
    }
}

fn prose_block(b: &cruncha_prose::Block) -> Option<Block> {
    use cruncha_prose::Block as P;
    let blocks = |bs: &[P]| bs.iter().filter_map(prose_block).collect::<Vec<_>>();
    Some(match b {
        P::Heading { level, content } => Block::Heading { level: *level, text: runs(content) },
        P::Paragraph(content) => {
            let text = runs(content);
            if text.iter().all(|r| r.text.trim().is_empty()) {
                return None;
            }
            Block::Paragraph { text }
        }
        P::BulletList(items) => Block::List { ordered: false, start: 1, items: items.iter().map(|i| blocks(i)).collect() },
        P::OrderedList { start, items } => {
            Block::List { ordered: true, start: *start, items: items.iter().map(|i| blocks(i)).collect() }
        }
        P::Quote(bs) => Block::Quote { blocks: blocks(bs) },
        P::Rule => Block::Rule,
        P::PageBreak => Block::PageBreak,
        // Top-level cells of their own (`image_block`), never inside a list or quote.
        P::Image(_) | P::ImageRow(_) => return None,
    })
}

fn runs(content: &[cruncha_prose::Inline]) -> Vec<Run> {
    content
        .iter()
        .map(|n| match n {
            cruncha_prose::Inline::Break => Run { text: "\n".into(), ..Default::default() },
            cruncha_prose::Inline::Text { text, marks } => Run {
                text: text.clone(),
                bold: marks.strong,
                italic: marks.em,
                code: marks.code,
                sub: marks.sub,
                sup: marks.sup,
                link: marks.link.clone(),
            },
        })
        .collect()
}

/// The formula of a calc that couldn't be evaluated: the prepared statement's TeX up to the
/// echo or the result placeholder, so the report still shows what the calc is.
fn formula_tex(source: &str) -> Option<String> {
    let opts = cruncha_eval::Options { unit_aware: cruncha_eval::UnitAware::Always, ..Default::default() };
    let stmt = cruncha_eval::prepare(source, &opts).ok()?;
    let t = stmt.template_tex();
    let cut = t.find(" = \\textcolor{#0000ff}").or_else(|| t.rfind(" = ")).unwrap_or(t.len());
    let f = t[..cut].trim();
    (!f.is_empty() && !f.contains('〖')).then(|| f.to_owned())
}

/// The report's note for output read from stored results that weren't reproduced here:
/// computed on another computer (ADR-0018) or with another Python environment (ADR-0019).
fn stored_note(f: &crate::engine::StoredFrom) -> Option<String> {
    let date = &iso_utc(f.at_us / 1000)[..10];
    let host = f.by.rsplit_once('@').map_or("another computer", |(_, h)| h);
    match (f.elsewhere, f.other_env) {
        (false, false) => None,
        (true, false) => Some(format!("Computed on {host}, {date}; not run on this computer (stored result)")),
        (false, true) => Some(format!(
            "Computed {date} with a different Python environment ({}); not run with this one (stored result)",
            f.env
        )),
        (true, true) => Some(format!(
            "Computed on {host}, {date}, with a different Python environment ({}); not run on this computer (stored result)",
            f.env
        )),
    }
}

/// Errors that mean "not computed" rather than "wrong": inputs from Python that aren't there.
fn not_calculated(error: &str) -> bool {
    error.contains("comes from a Python cell")
}

fn calc_status(r: &CellResult) -> Status {
    if r.pending {
        return Status::NotCalculated { reason: "waiting for a Python cell".into() };
    }
    match (&r.error, r.check) {
        (Some(e), _) if not_calculated(e) => Status::NotCalculated { reason: e.clone() },
        (Some(e), _) => Status::Error { message: e.clone() },
        (None, Some(true)) => Status::Pass,
        (None, Some(false)) => Status::Fail,
        _ => Status::Ok,
    }
}

fn python_status(r: &CellResult) -> Status {
    let Some(py) = &r.python else {
        return Status::NotCalculated { reason: "it hasn't run".into() };
    };
    let reason = |s: &str| Status::NotCalculated { reason: py.note.clone().unwrap_or_else(|| s.into()) };
    match py.state {
        PyState::Done => Status::Ok,
        PyState::Error => Status::Error {
            message: py
                .error
                .as_ref()
                .map(|e| format!("{}: {}", e.kind, e.message))
                .or_else(|| py.note.clone())
                .unwrap_or_else(|| "it failed".into()),
        },
        PyState::NoPython => reason("Python isn't set up on this computer"),
        PyState::NoRust => reason("Rust isn't set up on this computer"),
        PyState::Past => reason("no stored result for this version"),
        PyState::Untrusted => reason("this document isn't trusted to run code here"),
        PyState::Edited => reason("edited since it last ran: press Run"),
        PyState::Blocked => reason("an input isn't available"),
        PyState::Queued | PyState::Running => reason("it was still running when the report was made"),
        PyState::Interrupted => reason("it was stopped"),
    }
}

/// `data:<mime>;base64,<data>` → (mime, bytes).
fn decode_data_url(url: &str) -> Option<(String, Vec<u8>)> {
    let (head, data) = url.strip_prefix("data:")?.split_once(";base64,")?;
    Some((head.to_owned(), base64::engine::general_purpose::STANDARD.decode(data).ok()?))
}

/// The report, and the files it refers to (figures, the logo).
///
/// `figure_svg` gives a figure's cached static rendering (ADR-0017 §4) by MIME type and spec.
pub fn build(
    cells: &[Cell],
    results: &HashMap<String, CellResult>,
    facts: &DocFacts,
    style: &ReportStyle,
    figure_svg: &dyn Fn(&str, &str) -> Option<Vec<u8>>,
    image: ImageSource,
) -> (Report, Vec<(String, Vec<u8>)>) {
    let settings = settings_of(cells);
    let paper = if style.paper == "a4" { "a4" } else { "us-letter" };
    let mut files = Vec::new();
    let mut blocks = Vec::new();
    let empty = CellResult::default();
    for c in cells.iter().filter(|c| c.parent_id.is_none()) {
        let r = results.get(&c.id).unwrap_or(&empty);
        match c.kind {
            CellKind::Meta => {}
            CellKind::Prose => match cruncha_prose::parse_json(&c.source) {
                cruncha_prose::Block::Image(i) => {
                    blocks.push(image_block(&c.id, &i, paper, settings.options.image_dpi, image, &mut files))
                }
                // Each image at its share of the row, printed at that width (ADR-0031 item 11).
                cruncha_prose::Block::ImageRow(row) => {
                    let widths: Vec<f64> = row.iter().map(|i| i.width.clamp(0.1, 1.0)).collect();
                    let images = row
                        .iter()
                        .enumerate()
                        .map(|(n, i)| match image_block(&format!("{}-{n}", c.id), i, paper, settings.options.image_dpi, image, &mut files) {
                            Block::Image { id, path, caption, alt, asset, reason, overlay, unknown_annotations, .. } => {
                                Block::Image { id, path, width: 1.0, caption, alt, asset, reason, overlay, unknown_annotations }
                            }
                            b => b,
                        })
                        .collect();
                    blocks.push(Block::ImageRow { id: c.id.clone(), images, widths });
                }
                b => blocks.extend(prose_block(&b)),
            },
            CellKind::Calc => {
                let tex = if r.tex.is_empty() { formula_tex(&c.source).unwrap_or_default() } else { r.tex.clone() };
                let math = if tex.is_empty() {
                    String::new()
                } else {
                    cruncha_report::tex::to_typst(&tex).unwrap_or_else(|e| {
                        crate::applog::warn("report", format!("report: calc {} TeX not converted: {e}", c.id));
                        String::new()
                    })
                };
                blocks.push(Block::Calc {
                    id: c.id.clone(),
                    math,
                    description: c.attrs["description"].as_str().unwrap_or_default().to_owned(),
                    status: calc_status(r),
                    text: if r.text.is_empty() { c.source.clone() } else { r.text.clone() },
                    check: r.check.is_some() || c.source.trim_start().starts_with("@test")
                        || c.source.trim_start().starts_with("@@test"),
                });
            }
            CellKind::Python | CellKind::Rust => {
                let mut outputs = Vec::new();
                if let Some(py) = &r.python {
                    for (i, o) in py.outputs.iter().enumerate() {
                        match o {
                            OutputView::Image { src, .. } => {
                                let data = src.split_once(";base64,").map(|(_, d)| d).unwrap_or_default();
                                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) {
                                    let path = format!("/img/{}-{i}.png", c.id);
                                    files.push((path.clone(), bytes));
                                    outputs.push(Output::Image { path });
                                }
                            }
                            OutputView::Table { columns, rows, total_rows } => outputs.push(Output::Table {
                                columns: columns.clone(),
                                rows: rows
                                    .iter()
                                    .map(|row| row.iter().map(|v| v.clone().unwrap_or_default()).collect())
                                    .collect(),
                                total_rows: *total_rows as usize,
                            }),
                            OutputView::Text { text } => {
                                outputs.push(Output::Text { text: text.clone(), stream: "result".into() })
                            }
                            OutputView::Figure { mime, spec, summary, static_src, .. } => {
                                // The cell's own static image, else the app's rendering; never left out.
                                let own = static_src.as_deref().and_then(decode_data_url);
                                let (ext, bytes) = match own {
                                    Some((m, b)) => (if m == "image/svg+xml" { "svg" } else { "png" }, Some(b)),
                                    None => ("svg", figure_svg(mime, spec)),
                                };
                                match bytes {
                                    Some(bytes) => {
                                        let path = format!("/img/{}-{i}.{ext}", c.id);
                                        files.push((path.clone(), bytes));
                                        outputs.push(Output::Figure { path: Some(path), summary: summary.clone(), reason: None });
                                    }
                                    None => outputs.push(Output::Figure {
                                        path: None,
                                        summary: summary.clone(),
                                        reason: Some("the app hasn't drawn it for a report yet (export the report from the app)".into()),
                                    }),
                                }
                            }
                        }
                    }
                    if !py.stdout.trim().is_empty() {
                        outputs.push(Output::Text { text: py.stdout.trim_end().to_owned(), stream: "stdout".into() });
                    }
                }
                let defines = r
                    .values
                    .iter()
                    .map(|v| {
                        let shown = v
                            .summary
                            .clone()
                            .or_else(|| r.text.lines().find(|l| l.starts_with(&format!("{} =", v.name))).map(str::to_owned))
                            .unwrap_or_default();
                        (v.name.clone(), shown)
                    })
                    .collect();
                blocks.push(Block::Code {
                    id: c.id.clone(),
                    lang: if c.kind == CellKind::Rust { "rust" } else { "python" }.into(),
                    source: c.source.clone(),
                    status: python_status(r),
                    outputs,
                    defines,
                    provenance: r.python.as_ref().and_then(|p| p.stored.as_ref()).and_then(stored_note),
                });
            }
            k => blocks.push(Block::Other { kind: k.as_str().to_owned(), source: c.source.clone() }),
        }
    }

    // Revisions: one per snapshot, oldest first.
    let mut refs = facts.refs.clone();
    refs.sort_by_key(|r| r.version);
    let revisions = refs
        .iter()
        .map(|r| Revision {
            label: r.name.clone(),
            date: iso_utc(r.created_at_ms)[..10].to_owned(),
            description: r.message.clone(),
            by: r.actor.strip_prefix("user:").unwrap_or(&r.actor).to_owned(),
        })
        .collect();

    let mut house = HouseStyle {
        company: style.company.clone(),
        accent: if style.accent.starts_with('#') { style.accent.clone() } else { HouseStyle::default().accent },
        paper: paper.into(),
        ..HouseStyle::default()
    };
    if let Some(path) = &style.logo_path {
        match std::fs::read(path) {
            Ok(bytes) => {
                let ext = std::path::Path::new(path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("png")
                    .to_ascii_lowercase();
                let name = format!("/logo.{ext}");
                files.push((name.clone(), bytes));
                house.logo = Some(name);
            }
            Err(e) => crate::applog::warn("report", format!("logo {path} not read: {e}")),
        }
    }

    let report = Report {
        title: settings.title,
        revisions,
        style: house,
        options: settings.options,
        blocks,
        provenance: Provenance {
            document_name: facts.name.clone(),
            document_id: facts.id.clone(),
            version: facts.version,
            committed_at: iso_utc(facts.committed_ms),
            content_hash: content_hash(cells),
            cruncha_version: env!("CARGO_PKG_VERSION").into(),
            python_env: facts.python_env.clone(),
            snapshot: facts.refs.iter().find(|r| r.version == facts.version).map(|r| r.name.clone()),
        },
    };
    (report, files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prose(source: &str) -> Option<Block> {
        prose_block(&cruncha_prose::parse_json(source))
    }

    fn image_cell(id: &str, key: &str, i: cruncha_prose::Image) -> Cell {
        let mut c = Cell::new(CellKind::Prose, key, cruncha_prose::to_json(&cruncha_prose::Block::Image(Box::new(i))));
        c.id = id.into();
        c
    }

    #[test]
    fn images_print_as_numbered_figures_at_their_resolution_or_as_image_missing() {
        let png = {
            let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(3000, 1500, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])));
            let mut out = Vec::new();
            img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
            out
        };
        let good = cruncha_store::asset_hash(&png);
        let gone = "0".repeat(64);
        let cells = vec![
            image_cell("A", "a0", cruncha_prose::Image {
                asset: good.clone(),
                mime: "image/png".into(),
                px: [3000, 1500],
                width: 0.5,
                caption: "Von Mises stress, MPa".into(),
                overlay: r##"[{"id":"a","type":"leader","x1":0.4,"y1":0.3,"x2":0.7,"y2":0.7,"color":"#d62728","width":0.004,"text":"Peak 212 MPa","size":0.04},{"id":"z","type":"zigzag"}]"##.into(),
                ..Default::default()
            }),
            image_cell("B", "a1", cruncha_prose::Image { asset: good.clone(), mime: "image/png".into(), px: [3000, 1500], width: 0.25, dpi: Some(600), crop: Some([0, 0, 100, 50]), ..Default::default() }),
            image_cell("C", "a2", cruncha_prose::Image { asset: gone.clone(), mime: "image/png".into(), px: [10, 10], caption: "Mesh".into(), ..Default::default() }),
        ];
        // A row of two (ADR-0031 item 11), after them.
        let mut cells = cells;
        let mut row = cruncha_store::Cell::new(
            CellKind::Prose,
            "a3",
            cruncha_prose::to_json(&cruncha_prose::Block::ImageRow(vec![
                cruncha_prose::Image { asset: good.clone(), mime: "image/png".into(), px: [3000, 1500], width: 0.49, caption: "Before".into(), ..Default::default() },
                cruncha_prose::Image { asset: good.clone(), mime: "image/png".into(), px: [3000, 1500], width: 0.49, crop: Some([0, 0, 1500, 1500]), caption: "After".into(), ..Default::default() },
            ])),
        );
        row.id = "D".into();
        cells.push(row);
        let facts = DocFacts { name: "d".into(), id: "D".into(), version: 3, committed_ms: 1_795_183_770_909, refs: vec![], python_env: None };
        let views = std::sync::Mutex::new(Vec::new());
        let source = |asset: &str, v: &crate::images::View| {
            views.lock().unwrap().push(*v);
            if asset == good { crate::images::render(&png, v) } else { Err("the image file isn't in this document".to_owned()) }
        };
        let (report, files) = build(&cells, &HashMap::new(), &facts, &ReportStyle::default(), &|_, _| None, &source);

        // Half the text width (3.46 in) at the document's 200 dpi; a quarter at the image's own
        // 600 dpi, which a 100 px crop can't give: never upscaled.
        let v = views.lock().unwrap().clone();
        assert_eq!((v[0].width, v[0].print), (693, true));
        assert_eq!((v[1].width, v[1].crop), (1039, Some([0, 0, 100, 50])));
        // A's annotations go in as an SVG of its frame's shape (3000 × 1500), drawn over it; the
        // kind this build doesn't know is counted, so the report says so.
        let svg = files.iter().find(|(p, _)| p == "/img/A-overlay.svg").map(|(_, b)| String::from_utf8_lossy(b).into_owned()).expect("an overlay");
        assert!(svg.starts_with("<svg") && svg.contains("viewBox=\"0 0 3000 1500\"") && svg.contains("Peak 212 MPa"), "{svg}");
        let widths: Vec<u32> = files.iter().filter(|(p, _)| !p.ends_with(".svg")).map(|(_, b)| image::load_from_memory(b).unwrap().width()).collect();
        // The row's images print at their share of the text width (0.49 × 6.93 in × 200 dpi).
        assert_eq!(widths, [693, 100, 679, 679]);
        let Block::ImageRow { id, images, widths } = &report.blocks[3] else { panic!("{:?}", report.blocks[3]) };
        assert_eq!((id.as_str(), widths.as_slice(), images.len()), ("D", [0.49, 0.49].as_slice(), 2));
        assert!(matches!(&images[1], Block::Image { id, path: Some(p), width, caption, .. } if id == "D-1" && p == "/img/D-1.png" && *width == 1.0 && caption == "After"));
        assert!(matches!(&report.blocks[0], Block::Image { path: Some(p), caption, overlay: Some(o), unknown_annotations: 1, .. } if p == "/img/A.png" && caption == "Von Mises stress, MPa" && o == "/img/A-overlay.svg"));
        assert!(matches!(&report.blocks[1], Block::Image { overlay: None, unknown_annotations: 0, .. }));
        assert!(matches!(&report.blocks[2], Block::Image { path: None, reason: Some(r), asset, .. } if r.contains("isn't in this document") && *asset == gone));

        // Typeset: one numbered figure, the missing one printed, and the same bytes every time.
        let a = cruncha_report::render(&report, files.clone()).unwrap();
        let b = cruncha_report::render(&report, files).unwrap();
        assert_eq!(a.pdf, b.pdf, "same version, same PDF");
        assert!(a.pages >= 2);
    }

    #[test]
    fn dates_and_prose() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(1_795_183_770_909), "2026-11-20T14:09:30Z");
        let Some(Block::Heading { level, text }) =
            prose(r#"{"type":"heading","attrs":{"level":2},"content":[{"type":"text","text":"Loads"}]}"#)
        else {
            panic!("a heading")
        };
        assert_eq!((level, text[0].text.as_str()), (2, "Loads"));
        let Some(Block::Paragraph { text }) = prose(
            r#"{"type":"paragraph","content":[{"type":"text","text":"a "},{"type":"text","marks":[{"type":"strong"}],"text":"b"}]}"#,
        ) else {
            panic!("a paragraph")
        };
        assert!(text[1].bold && !text[0].bold);
        assert_eq!(prose(r#"{"type":"paragraph"}"#), None);
        let md = "1. [AISC 360](https://www.aisc.org) table J3.2\n2. f<sub>c</sub>\n\n   > quoted";
        let Some(cruncha_prose::Piece::Prose(list)) = cruncha_prose::from_markdown(md).into_iter().next() else {
            panic!("prose")
        };
        let Some(Block::List { ordered: true, start: 1, items }) = prose(&cruncha_prose::to_json(&list)) else {
            panic!("a list")
        };
        let Block::Paragraph { text } = &items[0][0] else { panic!() };
        assert_eq!(text[0].link.as_deref(), Some("https://www.aisc.org"));
        assert!(matches!(&items[1][1], Block::Quote { .. }));
    }
}
