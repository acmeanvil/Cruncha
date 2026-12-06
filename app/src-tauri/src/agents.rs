// SPDX-License-Identifier: GPL-3.0-or-later

//! Agents on this computer (ADR-0009, phase 1): the open document through `cruncha-mcp`.
//!
//! The MCP server runs inside the app, which holds the document (the single writer). It
//! starts only when the user allows it, listens on 127.0.0.1 with a fresh token, and stops
//! when the user turns it off or the app quits. Agents can read the document, its results,
//! checks and history; edits (proposals) come in the next phase.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cruncha_mcp::{MaterialDetail, MaterialInfo, MaterialItemInfo, ImageData, ArchiveView, ArchivedSaveInfo, ArchivedSnapshot, Backend, CellChange, DocumentInfo, CellView, DocSnapshot, Edit, Effect, ProposalInfo, ResultView, TemplateFile, TemplateInfo, TemplateInsert, VersionInfo};
use cruncha_store::{CellDiff, CellKind};
use serde::Serialize;

use crate::engine::{CellResult, OutputView};
use crate::report::iso_utc;
use crate::proposals::ProposalView;
use crate::session::Session;

/// The session, as the MCP tools of one agent see it: the shared session, the agent's actor
/// (`ai:<agent>`, recorded on its proposals), the document it acts on (none: the active tab),
/// and, for an agent-panel conversation, its grants to other open documents (ADR-0039).
#[derive(Clone)]
pub struct AppBackend(
    pub Arc<crate::applog::SessionLock<Session>>,
    pub String,
    pub Option<String>,
    pub Option<Arc<DocGrants>>,
);

/// The actor of the external server's agents (ADR-0009): `ai:external:<client name>`.
pub const EXTERNAL_ACTOR: &str = "ai:external-agent";

/// A conversation's grants to act on other open documents (ADR-0039, AGENT-4): the first call
/// that names one is refused and asks the user, in the agent panel, once per document.
#[derive(Debug)]
pub struct DocGrants {
    /// The document the conversation started on (always allowed).
    own: String,
    state: std::sync::Mutex<GrantState>,
}

#[derive(Debug, Default)]
struct GrantState {
    allowed: std::collections::HashSet<String>,
    denied: std::collections::HashSet<String>,
    asked: Vec<DocRequest>,
}

/// A document an agent asked to act on, waiting for the user's answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocRequest {
    pub id: String,
    pub name: String,
}

impl DocGrants {
    pub fn new(own: &str) -> Self {
        DocGrants { own: own.to_owned(), state: Default::default() }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, GrantState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether the conversation may act on document `id` (`name` for the request).
    pub fn check(&self, id: &str, name: &str) -> Result<(), String> {
        if id == self.own {
            return Ok(());
        }
        let mut s = self.state();
        if s.allowed.contains(id) {
            return Ok(());
        }
        if s.denied.contains(id) {
            return Err(format!("the engineer declined to let this conversation read {name}; work on this conversation's document"));
        }
        if !s.asked.iter().any(|r| r.id == id) {
            s.asked.push(DocRequest { id: id.to_owned(), name: name.to_owned() });
        }
        Err(format!(
            "{name} is another open document: acting on it needs the engineer's grant for this conversation. \
             They have been asked in the Agent panel; tell them why you need it and try again once they allow it"
        ))
    }

    /// The documents waiting for the user's answer.
    pub fn requests(&self) -> Vec<DocRequest> {
        self.state().asked.clone()
    }

    /// The user's answer for document `id`.
    pub fn answer(&self, id: &str, allow: bool) {
        let mut s = self.state();
        s.asked.retain(|r| r.id != id);
        if allow {
            s.allowed.insert(id.to_owned());
        } else {
            s.denied.insert(id.to_owned());
        }
    }
}

/// `clientInfo.name` as part of an actor: letters, digits, `.`, `_` and `-`, at most 40.
fn client_label(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(40)
        .collect::<String>()
        .to_ascii_lowercase()
}

impl AppBackend {
    /// The session, with this agent's document selected: its own (an agent-panel agent works
    /// on the tab it started in) or, for the external server, the active tab (ADR-0024).
    async fn session(&self) -> Result<crate::applog::Guard<'_, Session>, String> {
        let mut s = self.0.lock("agent tool call").await;
        s.select(self.2.as_deref())?;
        Ok(s)
    }
}

fn template_info(t: crate::library::TemplateSummary) -> TemplateInfo {
    TemplateInfo {
        id: t.id,
        version: t.version,
        title: t.title,
        summary: t.summary,
        library: t.library.into(),
        category: t.category,
        tags: t.tags,
        inputs: t.inputs,
        outputs: t.outputs,
        table: t.is_table,
        constants: t.is_constants,
        figure: t.figure_labels,
    }
}

/// The value part of a result line (`M = w × L^2 / 8 = 108 kip·ft` → `108 kip·ft`).
fn value_of(text: &str) -> String {
    text.rsplit_once(" = ").map(|(_, v)| v.trim().to_owned()).unwrap_or_default()
}

fn output_summary(o: &OutputView) -> String {
    match o {
        OutputView::Image { width, height, .. } => format!("figure ({width} × {height} px)"),
        OutputView::Table { columns, total_rows, .. } => {
            format!("table, {total_rows} rows × {} columns ({})", columns.len(), columns.join(", "))
        }
        OutputView::Text { text } => {
            let first = text.lines().next().unwrap_or_default();
            format!("text: {}", first.chars().take(200).collect::<String>())
        }
        OutputView::Figure { mime, summary, .. } => format!("figure ({}): {summary}", figure_library(mime)),
    }
}

/// `application/vnd.plotly.v1+json` → `plotly`.
fn figure_library(mime: &str) -> &str {
    match mime {
        "application/vnd.plotly.v1+json" => "plotly",
        "application/vnd.vegalite.v5+json" => "vega-lite",
        m => m,
    }
}

/// Each trace's data range, for `explain` (ADR-0017 §5): `M (scatter, 41 points): x 0 … 20 ft; y 0 … 100 ft·kip`.
fn figure_ranges(o: &OutputView) -> Vec<String> {
    let OutputView::Figure { ranges, .. } = o else { return vec![] };
    let num = |v: &serde_json::Value| {
        v.as_f64().map(|f| if f.fract() == 0.0 && f.abs() < 1e15 { format!("{f:.0}") } else { format!("{f}") }).unwrap_or_default()
    };
    ranges
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let mut line = format!(
                "{} ({}, {} points)",
                r["trace"].as_str().unwrap_or("trace"),
                r["type"].as_str().unwrap_or("?"),
                r["points"].as_u64().unwrap_or(0)
            );
            let mut axes = vec![];
            for a in ["x", "y", "z"] {
                if let Some([lo, hi]) = r[a].as_array().map(Vec::as_slice) {
                    let unit = r[format!("{a}_unit")].as_str().map(|u| format!(" {u}")).unwrap_or_default();
                    axes.push(format!("{a} {} … {}{unit}", num(lo), num(hi)));
                }
            }
            if !axes.is_empty() {
                line.push_str(": ");
                line.push_str(&axes.join("; "));
            }
            line
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn result_view_for_tests(r: &CellResult) -> ResultView {
    result_view(r)
}

fn result_view(r: &CellResult) -> ResultView {
    let python_state = r.python.as_ref().map(|p| {
        serde_json::to_value(p.state)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default()
    });
    let single = r.values.len() == 1;
    ResultView {
        text: r.text.clone(),
        // An implied product (ADR-0035): agents get the calc written out with the error.
        error: r
            .error
            .clone()
            .map(|e| match &r.written_out {
                Some(w) => format!("{e} Written out: {w}"),
                None => e,
            })
            .or_else(|| r.python.as_ref().and_then(|p| p.error.as_ref()).map(|e| format!("{}: {}", e.kind, e.message))),
        warnings: r.warnings.clone(),
        check: r.check,
        pending: r.pending,
        python_state,
        python_note: r.python.as_ref().and_then(|p| p.note.clone()),
        values: r
            .values
            .iter()
            .map(|v| {
                let shown = v.summary.clone().unwrap_or_else(|| if single { value_of(&r.text) } else { v.tex.clone() });
                (v.name.clone(), shown)
            })
            .collect(),
        // A chart (ADR-0050 §7): what it shows, as text: each series' range and extremes.
        outputs: r.chart.as_ref().map(chart_summary).unwrap_or_default().into_iter().chain(r
            .python
            .as_ref()
            .map(|p| {
                let mut o: Vec<String> = p.outputs.iter().map(output_summary).collect();
                if !p.stdout.trim().is_empty() {
                    o.push(format!("printed: {}", p.stdout.trim().chars().take(400).collect::<String>()));
                }
                o
            })
            .unwrap_or_default()).collect(),
        figure_data: r
            .python
            .as_ref()
            .map(|p| p.outputs.iter().flat_map(figure_ranges).collect())
            .unwrap_or_default(),
    }
}

/// A chart as agents read it (ADR-0050 §7): the axes, then each series' x range and its least
/// and greatest values with where they are. `run` evaluates a series at any point.
fn chart_summary(c: &cruncha_chart::Chart) -> Vec<String> {
    let unit = |u: &str| if u.is_empty() { String::new() } else { format!(" {u}") };
    let n = |v: f64| cruncha_chart::label(v);
    // The y-axis by its name, or by the series' names when the legend tells them apart.
    let y = if c.y.label.is_empty() {
        let names: Vec<&str> = c.series.iter().map(|s| s.label.as_str()).collect();
        cruncha_chart::title(&cruncha_chart::Axis { label: names.join(", "), ..c.y.clone() })
    } else {
        cruncha_chart::title(&c.y)
    };
    let mut out = vec![format!("chart: {y} against {}", cruncha_chart::title(&c.x))];
    for s in &c.series {
        let Some(first) = s.points.first() else { continue };
        let last = s.points.last().unwrap_or(first);
        let lo = s.points.iter().min_by(|a, b| a[1].total_cmp(&b[1])).unwrap_or(first);
        let hi = s.points.iter().max_by(|a, b| a[1].total_cmp(&b[1])).unwrap_or(first);
        out.push(format!(
            "series {}{}: x from {} to {}{}; least {}{} at {}, greatest {}{} at {}",
            s.label,
            if s.markers { " (data)" } else { "" },
            n(first[0]),
            n(last[0]),
            unit(&c.x.unit),
            n(lo[1]),
            unit(&c.y.unit),
            n(lo[0]),
            n(hi[1]),
            unit(&c.y.unit),
            n(hi[0])
        ));
    }
    out
}

fn proposal_info(p: ProposalView) -> ProposalInfo {
    ProposalInfo {
        id: p.id,
        status: p.status.as_str().into(),
        proposed_by: p.proposed_by,
        message: p.message,
        base_version: p.base_version,
        changes: p.changes.iter().map(|c| format!("{} {}", c.op, c.id)).collect(),
        stale: p.stale,
        decision_note: p.decision_note,
        accepted_version: p.accepted_version,
        effects: p
            .effects
            .iter()
            .map(|e| Effect {
                id: e.id.clone(),
                kind: e.kind.clone(),
                before: e.before.as_ref().map(result_view),
                after: e.after.as_ref().map(result_view),
            })
            .collect(),
    }
}

/// A document's cells and results as the MCP server shows them.
fn doc_snapshot(
    name: String,
    id: String,
    version: u64,
    cells: &[cruncha_store::Cell],
    results: &HashMap<String, crate::engine::CellResult>,
    numbers: &crate::engine::NumberFormat,
) -> DocSnapshot {
    let shown = numbers.with_document(cells.iter().find(|c| c.kind == CellKind::Meta).and_then(|c| c.attrs.get("numbers")));
    DocSnapshot {
        numbers: (shown.separators != crate::engine::NumberFormat::default().separators)
            .then(|| cruncha_lang::hurmet::formatted_decimal("1234567.89", &shown.separators)),
        name,
        id,
        version,
        cells: cells
            .iter()
            .filter(|c| c.parent_id.is_none())
            .map(|c| CellView {
                id: c.id.clone(),
                kind: c.kind.as_str().to_owned(),
                source: c.source.clone(),
                description: c.attrs["description"].as_str().unwrap_or_default().to_owned(),
                defines: c.defines.clone(),
                reads: c.reads.clone(),
                provenance: match &c.provenance {
                    cruncha_store::Provenance::Human => "human".into(),
                    cruncha_store::Provenance::AiProposed { .. } => "ai:proposed".into(),
                    cruncha_store::Provenance::AiAccepted { .. } => "ai:accepted".into(),
                    cruncha_store::Provenance::Imported { .. } => "imported".into(),
                },
                modified_by: c.modified_by.clone(),
            })
            .collect(),
        results: results.iter().map(|(id, r)| (id.clone(), result_view(r))).collect(),
    }
}

/// How `view_image` shows an image: as the document does (turned, mirrored, cropped), at
/// most [`cruncha_mcp::VIEW_IMAGE_EDGE`] px on its longest edge.
pub fn agent_view(i: &cruncha_prose::Image) -> crate::images::View {
    let (w, h) = crate::images::shown_size(i);
    let (w, h) = (w as u32, h as u32);
    let edge = cruncha_mcp::VIEW_IMAGE_EDGE;
    let width = if w >= h { w.min(edge) } else { w.min((u64::from(edge) * u64::from(w) / u64::from(h.max(1))) as u32) };
    crate::images::View::of(i, width.max(1), false)
}

impl Backend for AppBackend {
    async fn view_image(&self, cell: String, index: Option<usize>, version: Option<u64>, snapshot: Option<String>) -> Result<Vec<ImageData>, String> {
        let where_ = match (&snapshot, version) {
            (Some(s), _) => format!("in snapshot “{s}”"),
            (None, Some(v)) => format!("at version {v}"),
            (None, None) => "in the latest version".into(),
        };
        let (images, renditions) = {
            let s = self.session().await?;
            if !s.is_open() {
                return Err("no document is open in Cruncha".into());
            }
            let at = crate::session::At { version, ref_name: snapshot };
            let cells = s.cells_at(&at).await?;
            let c = cells.iter().find(|c| c.id == cell).ok_or_else(|| format!("no cell {cell} {where_}"))?;
            let all = match cruncha_prose::parse_json(&c.source) {
                cruncha_prose::Block::Image(i) if c.kind == CellKind::Prose => vec![*i],
                // An image row (ADR-0031 item 11): every image, or the one asked for.
                cruncha_prose::Block::ImageRow(row) if c.kind == CellKind::Prose => row,
                _ => return Err(format!("cell {cell} isn't an image")),
            };
            let all = match index {
                None => all,
                Some(n) => vec![all.get(n).cloned().ok_or_else(|| format!("cell {cell} has {} image(s); index counts from 0", all.len()))?],
            };
            let renditions = s.renditions();
            let doc = s.doc_id()?;
            let mut images = Vec::new();
            for image in all {
                let file = renditions
                    .asset_file(&doc, &image.asset)
                    .ok_or_else(|| format!("the image's file is no longer in the document (history before it was trimmed) {where_}"))?;
                images.push((image, file));
            }
            (images, renditions)
        };
        let mut out = Vec::new();
        for (image, file) in images {
            // Decoded off the session lock (an original can be large), as the document shows it:
            // with its annotations drawn on (ADR-0031 §11).
            let view = agent_view(&image);
            let (asset, overlay, renditions) = (image.asset.clone(), image.overlay.clone(), renditions.clone());
            let (bytes, mime) = tokio::task::spawn_blocking(move || {
                let (bytes, mime) = renditions.get(&asset, &file, &view)?;
                crate::overlay::compose(bytes, mime, &overlay)
            })
            .await
            .map_err(|e| e.to_string())??;
            crate::applog::info("agent", format!("view_image {cell} ({}, {} bytes)", &image.asset[..image.asset.len().min(12)], bytes.len()));
            out.push(ImageData { mime: mime.to_owned(), bytes, line: cruncha_mcp::mirror::image_line(&image) });
        }
        Ok(out)
    }

    async fn snapshot(&self, wait: bool) -> Result<DocSnapshot, String> {
        if wait {
            let start = Instant::now();
            while self.session().await?.python_busy().await? && start.elapsed() < Duration::from_secs(120) {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }
        let mut s = self.session().await?;
        if !s.is_open() {
            return Err("no document is open in Cruncha".into());
        }
        let cells = s.cells(None).await?;
        let results = s.results(&Default::default()).await?;
        let info = s.info().await?;
        Ok(doc_snapshot(info.name, info.id, info.version, &cells, &results, &s.prefs().numbers))
    }

    async fn documents(&self) -> Result<Vec<DocumentInfo>, String> {
        let s = self.0.lock("mcp:documents").await;
        let docs = s.documents();
        let own = self.2.clone().or_else(|| docs.iter().find(|d| d.active).map(|d| d.id.clone()));
        Ok(docs
            .into_iter()
            .map(|d| DocumentInfo {
                this: own.as_deref() == Some(d.id.as_str()),
                can_run: s.prefs().trusted.contains(&d.id),
                id: d.id,
                name: d.name,
                version: d.version,
                active: d.active,
            })
            .collect())
    }

    fn for_client(&self, name: &str) -> Self {
        // Every client of the external server was one actor, so one could withdraw another's
        // proposal (ADR-0032 AGENT-7). Panel agents keep the actor of the agent the app started.
        let label = client_label(name);
        if self.1 != EXTERNAL_ACTOR || label.is_empty() {
            return self.clone();
        }
        AppBackend(self.0.clone(), format!("ai:external:{label}"), self.2.clone(), self.3.clone())
    }

    async fn for_document(&self, document: String) -> Result<Self, String> {
        let docs = self.0.lock("mcp:for_document").await.documents();
        let bare = |n: &str| n.strip_suffix(".cruncha").unwrap_or(n).to_lowercase();
        let want = bare(&document);
        let by_id: Vec<_> = docs.iter().filter(|d| d.id == document).collect();
        let matches: Vec<_> = if by_id.is_empty() { docs.iter().filter(|d| bare(&d.name) == want).collect() } else { by_id };
        match matches.as_slice() {
            [d] => {
                // A panel conversation acts on another document only with the user's grant.
                if let Some(g) = &self.3 {
                    g.check(&d.id, &d.name)?;
                }
                Ok(AppBackend(self.0.clone(), self.1.clone(), Some(d.id.clone()), self.3.clone()))
            }
            [] => Err(format!(
                "no open document is called “{document}”; open: {}",
                docs.iter().map(|d| format!("{} ({})", d.name, d.id)).collect::<Vec<_>>().join(", ")
            )),
            many => Err(format!(
                "“{document}” matches several open documents: {}; give its ID",
                many.iter().map(|d| format!("{} ({})", d.path, d.id)).collect::<Vec<_>>().join(", ")
            )),
        }
    }

    async fn propose_copy(
        &self,
        from: String,
        cell_ids: Vec<String>,
        after: Option<String>,
        rename: std::collections::BTreeMap<String, String>,
        message: String,
    ) -> Result<ProposalInfo, String> {
        use crate::session::SourceView;
        let source_doc = self.for_document(from).await?.2.expect("a resolved document");
        let mut s = self.session().await?;
        let target = s.info().await?;
        if source_doc == target.id {
            return Err("that's the same document; use propose_edit to add cells to it".into());
        }
        s.select(Some(&source_doc))?;
        let from_info = s.info().await?;
        let cells = s.cells(None).await?;
        let picked = cell_ids
            .iter()
            .map(|id| {
                cells
                    .iter()
                    .find(|c| &c.id == id && c.parent_id.is_none())
                    .cloned()
                    .ok_or_else(|| format!("no cell {id} in {}", from_info.name))
            })
            .collect::<Result<Vec<_>, String>>()?;
        if picked.is_empty() {
            return Err("give at least one cell to copy".into());
        }
        // Prose travels as Markdown (proposals take prose as Markdown); code as it is.
        let mut views = Vec::with_capacity(picked.len());
        for c in &picked {
            let source = match c.kind {
                CellKind::Prose => cruncha_prose::to_markdown(&cruncha_prose::parse_json(&c.source)),
                CellKind::Calc | CellKind::Python | CellKind::Rust => c.source.clone(),
                other => return Err(format!("a {} cell can't be copied by an agent", other.as_str())),
            };
            views.push(SourceView { kind: c.kind.as_str().into(), source });
        }
        let sources = if rename.is_empty() {
            views.iter().map(|v| v.source.clone()).collect()
        } else {
            s.rename_cells(views.clone(), rename).await?
        };
        s.select(Some(&target.id))?;
        let renamed: Vec<SourceView> =
            views.iter().zip(&sources).map(|(v, src)| SourceView { kind: v.kind.clone(), source: src.clone() }).collect();
        let clashes = s.paste_clashes(renamed).await?;
        if !clashes.is_empty() {
            let example: Vec<String> = clashes.iter().map(|c| format!("\"{}\": \"{}\"", c.name, c.suggestion)).collect();
            return Err(format!(
                "{} already defines {}; copy again with rename, e.g. {{{}}}",
                target.name,
                clashes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "),
                example.join(", ")
            ));
        }
        // Listed in reverse with the same `after`, they land in order.
        let edits: Vec<Edit> = picked
            .iter()
            .zip(sources)
            .rev()
            .map(|(c, source)| Edit::Insert {
                after: after.clone(),
                kind: c.kind.as_str().into(),
                source,
                description: c.attrs["description"].as_str().map(str::to_owned),
            })
            .collect();
        let message = format!("{} (copied from {} v{})", message.trim(), from_info.name, from_info.version);
        s.propose(&self.1, None, &message, edits).await.map(proposal_info)
    }

    async fn templates(&self) -> Result<Vec<TemplateInfo>, String> {
        let s = self.0.lock("mcp:templates").await;
        Ok(s.templates().into_iter().filter(|t| !t.hidden && t.error.is_none()).map(template_info).collect())
    }

    async fn template(&self, id: String) -> Result<TemplateFile, String> {
        let s = self.0.lock("mcp:template").await;
        let t = s.template_by_id(&id)?;
        let text = s.template_text(&t.summary.key)?;
        let tests = t
            .tests
            .iter()
            .map(|x| match (&x.skipped, x.passed) {
                (Some(why), _) => format!("SKIPPED {}: {why}", x.name),
                (None, true) => format!("PASS {}", x.name),
                (None, false) => format!("FAIL {}: {}", x.name, x.lines.join("; ")),
            })
            .collect();
        Ok(TemplateFile { info: template_info(t.summary.clone()), text, problems: t.problems.clone(), tests })
    }

    async fn materials(&self) -> Result<Vec<MaterialInfo>, String> {
        let s = self.0.lock("mcp:materials").await;
        let libs = s.materials_list();
        Ok(libs
            .into_iter()
            .flat_map(|l| {
                let (key, title, here) = (l.key.clone(), l.title.clone(), l.on_this_computer);
                l.materials.into_iter().map(move |m| MaterialInfo {
                    id: format!("{key}/{}", m.id),
                    name: m.name,
                    kind: m.kind,
                    group: m.group,
                    specification: m.specification,
                    library: title.clone(),
                    on_this_computer: here,
                    values: m.properties,
                    curves: m.curves,
                })
            })
            .collect())
    }

    async fn material(&self, id: String) -> Result<MaterialDetail, String> {
        let s = self.0.lock("mcp:material").await;
        let (key, mat) = id.split_once('/').ok_or_else(|| format!("{id} isn't a material id: `materials` lists them as <library>/<material>"))?;
        let here = s.materials_list().iter().find(|l| l.key == key).is_some_and(|l| l.on_this_computer);
        let m = s.material(key, mat)?;
        let source = |x: &crate::materials::ItemView| if x.reference.is_empty() { x.source.clone() } else { format!("{}, {}", x.source, x.reference) };
        Ok(MaterialDetail {
            info: MaterialInfo {
                id: format!("{key}/{}", m.id),
                name: m.name.clone(),
                kind: m.kind.clone(),
                group: m.group.clone(),
                specification: m.specification.clone(),
                library: m.library_title.clone(),
                on_this_computer: here,
                values: m.items.iter().filter(|x| x.kind == "property").count(),
                curves: m.items.iter().filter(|x| x.kind == "curve").count(),
            },
            notes: m.notes.clone(),
            items: m
                .items
                .iter()
                .map(|x| MaterialItemInfo {
                    kind: x.kind.into(),
                    name: x.name.clone(),
                    title: x.title.clone(),
                    value: x.value.clone(),
                    basis: x.basis.clone(),
                    source: source(x),
                })
                .collect(),
        })
    }

    async fn propose_template(&self, insert: TemplateInsert) -> Result<ProposalInfo, String> {
        let mut s = self.session().await?;
        if !s.is_open() {
            return Err("no document is open in Cruncha".into());
        }
        let (t, edits) = s
            .template_edits_with(
                &insert.id,
                &insert.bindings,
                &insert.rename,
                insert.after,
                insert.row.as_deref(),
                insert.columns.as_deref(),
                insert.suffix.as_deref(),
                insert.constants.as_deref(),
                insert.material_items.as_deref(),
            )
            .await?;
        // Agents don't add images (ADR-0031 §9), a template's included.
        if t.cells.iter().any(|c| c.kind == "prose" && !cruncha_prose::assets(&cruncha_prose::parse_json(&c.source)).is_empty()) {
            return Err(format!("template {} has images, which agents can't add: ask the engineer to insert it from the Templates tab", insert.id));
        }
        let what = match &t.row {
            Some(row) => format!("{} {row}", t.summary.title),
            None => t.summary.title.clone(),
        };
        let message = format!("Insert template {what} {}: {}", t.summary.version, insert.message.trim());
        let figures: Vec<String> = t.figure.iter().map(|f| f.asset.clone()).collect();
        s.propose_with(&self.1, None, &message, edits, &figures).await.map(proposal_info)
    }

    async fn snapshot_named(&self, name: String) -> Result<DocSnapshot, String> {
        let mut s = self.session().await?;
        if !s.is_open() {
            return Err("no document is open in Cruncha".into());
        }
        let info = s.info().await?;
        let Some(r) = info.refs.iter().find(|r| r.name == name) else {
            let names: Vec<&str> = info.refs.iter().map(|r| r.name.as_str()).collect();
            return Err(format!("no snapshot “{name}”; the document has: {}", if names.is_empty() { "none".into() } else { names.join(", ") }));
        };
        let version = r.version;
        let cells = s.cells_at_ref(&name).await?;
        let at = crate::session::At { version: None, ref_name: Some(name) };
        let results = s.results(&at).await?;
        Ok(doc_snapshot(info.name, info.id, version, &cells, &results, &s.prefs().numbers))
    }

    async fn archive(&self, cell: Option<String>) -> Result<ArchiveView, String> {
        let s = self.session().await?;
        if !s.is_open() {
            return Err("no document is open in Cruncha".into());
        }
        let info = s.info().await?;
        let saves = s.archived(cell.as_deref()).await?;
        Ok(ArchiveView {
            snapshots: info
                .refs
                .iter()
                .filter(|r| r.version < info.earliest_version)
                .map(|r| ArchivedSnapshot {
                    name: r.name.clone(),
                    version: r.version,
                    at: iso_utc(r.created_at_ms),
                    message: r.message.clone(),
                })
                .collect(),
            saves: saves
                .into_iter()
                .map(|v| ArchivedSaveInfo {
                    version: v.version,
                    at: iso_utc(v.at_ms),
                    actor: v.actor,
                    kind: v.kind,
                    message: v.message,
                    snapshot: v.snapshot,
                    cells: v.cells,
                })
                .collect(),
        })
    }

    async fn history(&self) -> Result<Vec<VersionInfo>, String> {
        let s = self.session().await?;
        if !s.is_open() {
            return Err("no document is open in Cruncha".into());
        }
        let refs = s.info().await?.refs;
        Ok(s.history()
            .await?
            .into_iter()
            .map(|v| VersionInfo {
                version: v.version,
                at: iso_utc(v.timestamp_ms),
                actor: v.actor,
                message: v.message,
                kind: format!("{:?}", v.kind).to_lowercase(),
                snapshots: refs.iter().filter(|r| r.version == v.version).map(|r| r.name.clone()).collect(),
            })
            .collect())
    }

    async fn diff(&self, from: u64, to: u64) -> Result<Vec<CellChange>, String> {
        let s = self.session().await?;
        let shown = |k: CellKind| k != CellKind::Meta;
        Ok(s.diff(from, to)
            .await?
            .into_iter()
            .filter_map(|d| match d {
                CellDiff::Added(c) if shown(c.kind) => Some(CellChange {
                    id: c.id,
                    kind: c.kind.as_str().into(),
                    change: "added".into(),
                    before: None,
                    after: Some(c.source),
                }),
                CellDiff::Removed(c) if shown(c.kind) => Some(CellChange {
                    id: c.id,
                    kind: c.kind.as_str().into(),
                    change: "removed".into(),
                    before: Some(c.source),
                    after: None,
                }),
                CellDiff::Modified { before, after } if shown(after.kind) => Some(CellChange {
                    id: after.id,
                    kind: after.kind.as_str().into(),
                    change: "modified".into(),
                    before: Some(before.source),
                    after: Some(after.source),
                }),
                _ => None,
            })
            .collect())
    }

    async fn propose(&self, base_version: Option<u64>, message: String, edits: Vec<Edit>) -> Result<ProposalInfo, String> {
        let mut s = self.session().await?;
        if !s.is_open() {
            return Err("no document is open in Cruncha".into());
        }
        s.propose(&self.1, base_version, &message, edits).await.map(proposal_info)
    }

    async fn proposals(&self) -> Result<Vec<ProposalInfo>, String> {
        let mut s = self.session().await?;
        if !s.is_open() {
            return Err("no document is open in Cruncha".into());
        }
        let mut list: Vec<ProposalInfo> = s
            .proposals()
            .await?
            .into_iter()
            .filter(|p| p.status == cruncha_store::ProposalStatus::Open || p.proposed_by == self.1)
            .map(proposal_info)
            .collect();
        list.reverse(); // oldest first, newest last
        Ok(list)
    }

    async fn withdraw(&self, id: String) -> Result<ProposalInfo, String> {
        let mut s = self.session().await?;
        s.withdraw_proposal(&self.1, &id).await.map(proposal_info)
    }
}

/// What the Agents dialog shows while the server runs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentServerView {
    pub url: String,
    pub token: String,
    /// `claude mcp add …`
    pub claude_command: String,
    /// An `mcpServers` JSON block for other agents.
    pub config_json: String,
}

impl AgentServerView {
    /// `connection`: the connection file (`connection::path`), which the Claude Code command
    /// reads the token from (ADR-0032 AGENT-8).
    pub fn new(s: &cruncha_mcp::http::Server, connection: &std::path::Path) -> Self {
        AgentServerView {
            url: s.url.clone(),
            token: s.token.clone(),
            claude_command: s.claude_command(connection),
            config_json: s.config_json(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_from_result_lines() {
        assert_eq!(value_of("M = w × L^2 / 8 = 108 kip·ft"), "108 kip·ft");
        assert_eq!(value_of("L = 24 ft"), "24 ft");
        assert_eq!(value_of("nothing"), "");
    }

    /// The MCP tools against a real session: the sample document over HTTP.
    #[tokio::test]
    async fn agents_read_the_sample_document() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None);
        session.create_sample(&path).await.unwrap();
        let backend = AppBackend(Arc::new(crate::applog::SessionLock::new(session)), "ai:test".into(), None, None);
        let doc = backend.snapshot(false).await.unwrap();
        let m = doc.cells.iter().find(|c| c.defines.contains(&"M".to_string())).expect("the sample defines M");
        assert_eq!(doc.results[&m.id].values[0].0, "M");
        assert!(doc.results[&m.id].values[0].1.ends_with("kip·ft"), "{:?}", doc.results[&m.id]);
        let mirror = cruncha_mcp::mirror::render(&doc, &Default::default());
        assert!(mirror.contains(&format!("{{#{}", m.id)), "{mirror}");
        let h = backend.history().await.unwrap();
        assert!(h.iter().any(|v| !v.snapshots.is_empty()), "the sample has a snapshot");
        let changes = backend.diff(0, doc.version).await.unwrap();
        assert!(changes.iter().all(|c| c.change == "added"), "everything was added since v0");
    }

    #[tokio::test]
    async fn agents_see_a_templates_figure_and_insert_it_first() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("library");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(
            user.join("thread.cruncha.md"),
            "+++\ncruncha-template = 2\nid = \"user.thread\"\nversion = \"1.0.0\"\ntitle = \"Thread\"\ninputs = [\"d_t\"]\n\n\
             [figure]\nshapes = [{ dimension = [[10, 20], [10, 80]], label = \"d_t\" }]\n+++\n\n```calc\nd_t = 10 mm_\n```\n",
        )
        .unwrap();
        std::fs::write(user.join("plain.cruncha.md"), "+++\ncruncha-template = 1\nid = \"user.plain\"\nversion = \"1.0.0\"\ntitle = \"Plain\"\n+++\n\n```calc\nq_t = 1 mm\n```\n")
            .unwrap();
        let mut session = Session::new(None).with_library(std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../templates")), user);
        session.create_sample(&dir.path().join("beam.cruncha")).await.unwrap();
        let backend = AppBackend(Arc::new(crate::applog::SessionLock::new(session)), "ai:test".into(), None, None);
        let listed = backend.templates().await.unwrap();
        assert_eq!(listed.iter().find(|t| t.id == "user.thread").unwrap().figure, ["d_t"]);
        assert!(listed.iter().find(|t| t.id == "user.plain").unwrap().figure.is_empty());
        let insert = cruncha_mcp::TemplateInsert { id: "user.thread".into(), message: "the thread".into(), ..Default::default() };
        let p = backend.propose_template(insert).await.unwrap();
        assert_eq!(p.changes.len(), 2, "the figure, then the input: {:?}", p.changes);
        let mut s = backend.0.lock("test").await;
        s.accept_proposal(&p.id, false).await.unwrap();
        let cells = s.cells(None).await.unwrap();
        let image = cells.iter().position(|c| !c.assets.is_empty()).expect("the figure is in the document");
        let input = cells.iter().position(|c| c.defines.contains(&"d_t".to_string())).unwrap();
        assert_eq!(input, image + 1, "the figure comes first");
    }

    /// ADR-0051 item 8: an agent finds a material, reads what it can insert, and proposes
    /// some of it (or says what it has when asked for something it doesn't).
    #[tokio::test]
    async fn agents_find_materials_and_propose_their_values_and_curves() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None);
        session.create_sample(&dir.path().join("beam.cruncha")).await.unwrap();
        let backend = AppBackend(Arc::new(crate::applog::SessionLock::new(session)), "ai:test".into(), None, None);
        let all = backend.materials().await.unwrap();
        let found = cruncha_mcp::tools::find_materials(&all, "3xx stainless annealed bar");
        let m = found.first().expect("a NIST cryogenic material");
        assert_eq!(m.id, "builtin/pd-3xx-stainless-steel-annealed-bar");
        assert!(!m.on_this_computer && m.curves > 0);
        let page = backend.material(m.id.clone()).await.unwrap();
        assert!(page.items.iter().any(|x| x.kind == "curve" && x.name == "E_T(T)" && x.source.contains("NIST")), "{:?}", page.items);

        let insert = |items: Option<Vec<String>>| cruncha_mcp::TemplateInsert {
            id: format!("material:{}", m.id),
            message: "the bar's modulus".into(),
            material_items: items,
            ..Default::default()
        };
        let e = backend.propose_template(insert(Some(vec!["S_y".into()]))).await.unwrap_err();
        assert!(e.contains("has no item S_y") && e.contains("E_T(T)"), "{e}");
        let e = backend.propose_template(cruncha_mcp::TemplateInsert { row: Some("M8".into()), ..insert(None) }).await.unwrap_err();
        assert!(e.contains("takes `material_items`"), "{e}");
        let p = backend.propose_template(insert(Some(vec!["E_T".into()]))).await.unwrap();
        assert!(p.message.contains("3xx Stainless Steel, Annealed Bar"), "{}", p.message);
        let mut s = backend.0.lock("test").await;
        s.accept_proposal(&p.id, false).await.unwrap();
        let cells = s.cells(None).await.unwrap();
        let f = cells.iter().find(|c| c.defines.contains(&"E_T".to_string())).expect("the curve's function");
        assert!(f.source.starts_with("E_T(T) = lerp("), "{}", f.source);
        assert!(matches!(f.provenance, cruncha_store::Provenance::AiAccepted { .. }), "{:?}", f.provenance);
        assert!(cells.iter().any(|c| c.source.starts_with("plot_ET = plot(E_T(T), T,")), "the chart follows");
    }

    /// ADR-0053: a material's stress–strain model inserts the Annex 3-D curve with Ramberg–Osgood
    /// beside it, and the accepted document evaluates without an error (made-up values).
    #[tokio::test]
    async fn agents_insert_a_materials_stress_strain_model() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("materials");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(
            user.join("mine.cruncha-materials.json"),
            r#"{"format": "cruncha-materials", "version": 1, "library": {"id": "mine", "title": "Mine", "version": "1"},
              "sources": [{"title": "Made-up handbook", "link": "", "licence": "see source"}],
              "materials": [{"id": "unobtainium", "name": "Unobtainium 1", "type": "Metal", "group": "Carbon Steel",
                "properties": [{"key": "E", "name": "Young's modulus", "value": 200, "unit": "GPa", "source": 0},
                  {"key": "S_y", "name": "Yield strength", "value": 300, "unit": "MPa", "source": 0},
                  {"key": "S_u", "name": "Tensile strength", "value": 450, "unit": "MPa", "source": 0}],
                "models": [{"kind": "asme-3d", "class": "ferritic", "source": 0}]}]}"#,
        )
        .unwrap();
        let builtin = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../materials/cruncha.cruncha-materials.json"));
        let mut session = Session::new(None).with_materials(builtin, user);
        session.create_sample(&dir.path().join("beam.cruncha")).await.unwrap();
        let backend = AppBackend(Arc::new(crate::applog::SessionLock::new(session)), "ai:test".into(), None, None);
        let id = "user:mine.cruncha-materials.json/unobtainium";
        let page = backend.material(id.into()).await.unwrap();
        assert!(page.items.iter().any(|x| x.kind == "model" && x.value.contains("Ferritic steel")), "{:?}", page.items);
        // The sample document already defines E: the insert says so, and a suffix resolves it.
        let insert = |suffix: Option<&str>| cruncha_mcp::TemplateInsert {
            id: format!("material:{id}"),
            message: "its curve".into(),
            material_items: Some(vec!["stress-strain".into()]),
            suffix: suffix.map(str::to_owned),
            ..Default::default()
        };
        let p = match backend.propose_template(insert(None)).await {
            Ok(p) => p,
            Err(e) => {
                assert!(e.contains("already defines"), "{e}");
                backend.propose_template(insert(Some("U1"))).await.unwrap()
            }
        };
        let mut s = backend.0.lock("test").await;
        s.accept_proposal(&p.id, false).await.unwrap();
        let cells = s.cells(None).await.unwrap();
        let results = s.results(&crate::session::At::default()).await.unwrap();
        let inserted: Vec<_> = cells.iter().filter(|c| matches!(c.provenance, cruncha_store::Provenance::AiAccepted { .. })).collect();
        assert!(inserted.iter().any(|c| c.source.starts_with("ε_3D") || c.source.contains("ε_3D")), "the Annex 3-D model is in");
        for c in inserted.iter().filter(|c| c.kind == CellKind::Calc) {
            let r = results.get(&c.id);
            assert!(r.is_none_or(|r| r.error.is_none()), "{} → {:?}", c.source, r.and_then(|r| r.error.clone()));
        }
    }

    #[tokio::test]
    async fn agents_work_across_open_documents() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None);
        let a = session.create_sample(&dir.path().join("beam.cruncha")).await.unwrap().id;
        let b = session.create(&dir.path().join("column.cruncha")).await.unwrap().id;
        // B gets its own M, so a copy of A's moment clashes.
        session
            .on(Some(&b))
            .unwrap()
            .commit(vec![crate::session::ChangeView::Upsert { cell: {
                let mut c = cruncha_store::Cell::new(CellKind::Calc, "a0", "M = 5 kip·ft");
                c.id = "BM".into();
                c
            } }], "M")
            .await
            .unwrap();
        // An agent outside Cruncha: the active tab (B) by default.
        let backend = AppBackend(Arc::new(crate::applog::SessionLock::new(session)), "ai:test".into(), None, None);
        let docs = backend.documents().await.unwrap();
        assert_eq!(docs.len(), 2);
        assert!(docs.iter().any(|d| d.id == b && d.this && d.active));
        assert_eq!(backend.snapshot(false).await.unwrap().id, b);

        // By name (with or without .cruncha) or by ID; an unknown one lists what's open.
        let on_a = backend.for_document("beam".into()).await.unwrap();
        assert_eq!(on_a.snapshot(false).await.unwrap().id, a);
        assert_eq!(backend.for_document(a.clone()).await.unwrap().2.as_deref(), Some(a.as_str()));
        assert!(backend.for_document("nope".into()).await.err().unwrap().contains("beam.cruncha"));

        // Copy A's moment cell into B: refused while M clashes, then proposed with a rename.
        let doc_a = on_a.snapshot(false).await.unwrap();
        let m = doc_a.cells.iter().find(|c| c.defines.contains(&"M".to_string())).unwrap().id.clone();
        let err = backend
            .propose_copy("beam".into(), vec![m.clone()], None, Default::default(), "reuse the moment".into())
            .await
            .unwrap_err();
        assert!(err.contains("already defines M") && err.contains("\"M\": \"M2\""), "{err}");
        let p = backend
            .propose_copy(
                "beam".into(),
                vec![m.clone()],
                Some("BM".into()),
                std::collections::BTreeMap::from([("M".to_string(), "M2".to_string())]),
                "reuse the moment".into(),
            )
            .await
            .unwrap();
        assert!(p.message.contains("copied from beam.cruncha"), "{}", p.message);
        let views = backend.0.lock("mcp:agents_work_across_open_documents").await.on(Some(&b)).unwrap().proposals().await.unwrap();
        let ins = views[0].changes.iter().find(|c| c.op == "insert").expect("an insert");
        assert!(ins.source.as_deref().unwrap_or_default().starts_with("M2 ="), "{ins:?}");
        assert_eq!(ins.after.as_deref(), Some("BM"));
        assert_eq!(ins.description.as_deref(), Some("Maximum bending moment, at midspan"), "the description travels");
        // It's B's proposal; A is untouched.
        assert_eq!(backend.proposals().await.unwrap().len(), 1);
        assert!(on_a.proposals().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn agents_see_images_and_propose_only_their_text_width_and_crop() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None).with_image_cache(dir.path().join("cache"));
        session.create(&dir.path().join("plots.cruncha")).await.unwrap();
        // A 3000 × 1000 plot, imported and placed.
        let img = image::RgbImage::from_fn(3000, 1000, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 40]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let out = session.import_images(vec![("stress.png".into(), png)], None).await.unwrap();
        let crate::session::ImportOutcome::Stored { image: stored } = &out[0] else { panic!("{:?}", out[0]) };
        let block = cruncha_prose::Image { asset: stored.asset.clone(), mime: stored.mime.clone(), px: stored.px, caption: "Stress".into(), ..Default::default() };
        let mut cell = cruncha_store::Cell::new(CellKind::Prose, "a0", cruncha_prose::to_json(&cruncha_prose::Block::Image(Box::new(block))));
        cell.id = "IMG".into();
        let v1 = session.commit(vec![crate::session::ChangeView::Upsert { cell }], "plot").await.unwrap().info.version;
        let backend = AppBackend(Arc::new(crate::applog::SessionLock::new(session)), "ai:test".into(), None, None);

        // read_doc: one line, no pixels.
        let text = cruncha_mcp::mirror::render(&backend.snapshot(false).await.unwrap(), &Default::default());
        assert!(text.contains(&format!("[image: Stress — PNG 3000×1000, 100 % width, asset {}] <!-- #IMG -->", &stored.asset[..12])), "{text}");
        // view_image: the picture as shown, at most 1568 px across.
        let seen = backend.view_image("IMG".into(), None, None, None).await.unwrap().remove(0);
        assert_eq!(seen.mime, "image/png");
        assert_eq!(image::load_from_memory(&seen.bytes).unwrap().width(), 1568);
        assert!(backend.view_image("nope".into(), None, None, None).await.unwrap_err().contains("no cell nope"));

        // A caption and a crop, proposed and accepted; the old version still shows the old view.
        let p = backend
            .propose(Some(v1), "name the plot".into(), vec![Edit::Image {
                id: "IMG".into(),
                caption: Some("Von Mises stress, MPa".into()),
                alt: None,
                width: Some(0.75),
                crop: Some(vec![0, 0, 800, 800]),
                index: None,
            }])
            .await
            .unwrap();
        backend.0.lock("test").await.accept_proposal(&p.id, false).await.unwrap();
        let now = backend.view_image("IMG".into(), None, None, None).await.unwrap().remove(0);
        assert_eq!(image::load_from_memory(&now.bytes).unwrap().width(), 800, "cropped, never enlarged");
        assert!(now.line.starts_with("[image: Von Mises stress, MPa — PNG 3000×1000, cropped to 800×800 at (0, 0), 75 % width"), "{}", now.line);
        let then = backend.view_image("IMG".into(), None, Some(v1), None).await.unwrap().remove(0);
        assert!(then.line.starts_with("[image: Stress —"), "{}", then.line);
        assert_eq!(image::load_from_memory(&then.bytes).unwrap().width(), 1568);
        // The picture itself can't be swapped through Markdown.
        let err = backend
            .propose(None, "swap".into(), vec![Edit::Modify { id: "IMG".into(), source: Some("![x](cruncha-asset:00)".into()), description: None }])
            .await
            .unwrap_err();
        assert!(err.contains("op image"), "{err}");
    }

    #[tokio::test]
    async fn agents_read_archived_snapshots_and_the_save_log() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None);
        session.create_sample(&path).await.unwrap();
        session.close().await;
        let mut store = cruncha_store::Store::open(&path).await.unwrap();
        let mut c = store.cells().await.unwrap().into_iter().find(|c| c.defines.contains(&"L".to_string())).unwrap();
        c.source = "L = 30 ft".into();
        store.commit(&[cruncha_store::Change::Upsert(c.clone())], "user:t", "longer span").await.unwrap();
        // Rev B's own version stays available; this save before it is archived.
        let mut c2 = c.clone();
        c2.source = "L = 32 ft".into();
        store.commit(&[cruncha_store::Change::Upsert(c2)], "user:t", "longer still").await.unwrap();
        let rev_b = store.tag("Rev B", "", "user:t").await.unwrap().doc_version;
        drop(store);
        session.open(&path).await.unwrap();
        session.archive(rev_b).await.unwrap();
        let backend = AppBackend(Arc::new(crate::applog::SessionLock::new(session)), "ai:test".into(), None, None);

        let a = backend.archive(None).await.unwrap();
        assert_eq!(a.snapshots.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Rev A"]);
        assert!(a.saves.iter().any(|s| s.message == "longer span" && s.cells == [c.id.clone()]));
        assert_eq!(backend.archive(Some(c.id.clone())).await.unwrap().saves.last().unwrap().message, "longer span");

        // The archived snapshot reads with its results; the latest version is unchanged.
        let rev_a = backend.snapshot_named("Rev A".into()).await.unwrap();
        let latest = backend.snapshot(false).await.unwrap();
        let m = |d: &DocSnapshot| {
            let id = &d.cells.iter().find(|c| c.defines.contains(&"M".to_string())).unwrap().id;
            d.results[id].values[0].1.clone()
        };
        assert_ne!(m(&rev_a), m(&latest), "Rev A has the shorter span");
        assert!(backend.snapshot_named("Rev Z".into()).await.unwrap_err().contains("Rev A"));
    }
}
