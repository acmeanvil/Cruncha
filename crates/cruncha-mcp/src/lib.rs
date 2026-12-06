// SPDX-License-Identifier: GPL-3.0-or-later

//! Cruncha's MCP server (ADR-0009): the only way agents touch a document.
//!
//! The app (which holds the document's `Store`, the single writer) implements [`Backend`];
//! this crate turns it into MCP tools ([`tools::CrunchaTools`]) and serves them over
//! Streamable HTTP on 127.0.0.1 with a bearer token ([`http::serve`]).
//!
//! The tools follow `skills/cruncha-core`: the read tools `read_doc`, `explain`, `check`,
//! `history` and `run` (the engine's current results), and `propose_edit`, `proposals` and
//! `withdraw` (ADR-0016), `templates` and `propose_template` (ADR-0014 §7), and `view_image`
//! (ADR-0031 §9: an image block as shown, as MCP image content). Agents never
//! write the document, nor the template libraries: a proposal waits for a human to
//! accept or reject it in the app.
//!
//! The engine computes every number: tools return the engine's results verbatim, never a
//! value worked out here.

pub mod http;
pub mod mirror;
pub mod tools;

use std::collections::HashMap;
use std::future::Future;

use rmcp::schemars;
use serde::{Deserialize, Serialize};

/// One cell, as agents see it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CellView {
    pub id: String,
    /// `prose`, `calc`, `python`, `meta`, …
    pub kind: String,
    pub source: String,
    /// The calc's description (`attrs.description`), if any.
    pub description: String,
    pub defines: Vec<String>,
    pub reads: Vec<String>,
    /// `human`, `ai:proposed`, `ai:accepted`, `imported`.
    pub provenance: String,
    pub modified_by: String,
}

/// A cell's result, as the engine produced it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResultView {
    /// The plain-text result line (`M = w × L^2 / 8 = 108 kip·ft`).
    pub text: String,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    /// For `@test` calcs: whether the check holds.
    pub check: Option<bool>,
    /// Waiting for a Python cell upstream.
    pub pending: bool,
    /// For Python cells: `done`, `error`, `edited`, `untrusted`, … and why.
    pub python_state: Option<String>,
    pub python_note: Option<String>,
    /// Each defined name with its value as text (or what the Python object is).
    pub values: Vec<(String, String)>,
    /// Python output, summarized (`figure (plotly): …`, `table 51 × 2`, printed text).
    pub outputs: Vec<String>,
    /// Each figure trace's data range, for `explain` (ADR-0017 §5).
    pub figure_data: Vec<String>,
}

/// The latest version of the open document with its results.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DocSnapshot {
    pub name: String,
    pub id: String,
    pub version: u64,
    /// In document order.
    pub cells: Vec<CellView>,
    pub results: HashMap<String, ResultView>,
    /// How results show numbers (ADR-0034), when it isn't `1,234.56`: e.g. `1.234,56`.
    pub numbers: Option<String>,
}

/// One version in the history.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct VersionInfo {
    pub version: u64,
    /// ISO 8601, UTC.
    pub at: String,
    pub actor: String,
    pub message: String,
    pub kind: String,
    /// Snapshot names pointing at this version.
    pub snapshots: Vec<String>,
}

/// An open document (ADR-0024).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DocumentInfo {
    pub id: String,
    pub name: String,
    pub version: u64,
    /// The app's active tab.
    pub active: bool,
    /// This connection's own document (what tools act on without `document`).
    pub this: bool,
    /// Its code may run here (the document is trusted on this computer).
    pub can_run: bool,
}

/// What archiving and trimming removed (ADR-0023): the snapshots kept from removed history
/// and the save log.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ArchiveView {
    /// Oldest first.
    pub snapshots: Vec<ArchivedSnapshot>,
    /// Oldest first.
    pub saves: Vec<ArchivedSaveInfo>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ArchivedSnapshot {
    pub name: String,
    pub version: u64,
    /// ISO 8601, UTC.
    pub at: String,
    pub message: String,
}

/// One removed save.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ArchivedSaveInfo {
    pub version: u64,
    /// ISO 8601, UTC.
    pub at: String,
    pub actor: String,
    pub kind: String,
    pub message: String,
    /// The snapshot group it was in; `None` before the first snapshot.
    pub snapshot: Option<String>,
    /// IDs of the cells it changed.
    pub cells: Vec<String>,
}

/// A cell that changed between two versions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CellChange {
    pub id: String,
    pub kind: String,
    /// `added`, `removed` or `modified`.
    pub change: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// One change an agent proposes (`propose_edit`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Edit {
    /// A new cell after the cell `after` (omit `after` for the start of the document). To add
    /// several cells in a row, give each later one `after` = the id the reply gave the one
    /// before it, or list them in reverse order with the same `after`.
    Insert {
        #[serde(default)]
        after: Option<String>,
        /// `calc`, `python` or `prose`.
        kind: String,
        /// A calc statement, Python code, or one paragraph of prose (`## Title` for a heading).
        source: String,
        /// For calcs: what the defined quantity is (one line).
        #[serde(default)]
        description: Option<String>,
    },
    /// New source and/or description for an existing cell.
    Modify {
        id: String,
        #[serde(default)]
        source: Option<String>,
        #[serde(default)]
        description: Option<String>,
    },
    /// Remove a cell.
    Delete { id: String },
    /// Change an image block's caption, alt text, printed width or crop. The picture itself
    /// stays: agents can't add or replace images.
    Image {
        id: String,
        #[serde(default)]
        caption: Option<String>,
        /// What the image shows, for readers who can't see it.
        #[serde(default)]
        alt: Option<String>,
        /// Printed width as a fraction of the text width, 0.1 to 1.
        #[serde(default)]
        width: Option<f64>,
        /// `[x, y, width, height]` in pixels of the image as turned (read_doc's line gives its
        /// size); `[]` removes the crop.
        #[serde(default)]
        crop: Option<Vec<u32>>,
        /// In an image row: which image, counting from 0 (read_doc numbers them from 1).
        #[serde(default)]
        index: Option<usize>,
    },
}

/// An image block as shown (`view_image`): turned, mirrored and cropped, at most
/// [`VIEW_IMAGE_EDGE`] px on its longest edge.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImageData {
    /// `image/png` or `image/jpeg`.
    pub mime: String,
    pub bytes: Vec<u8>,
    /// The mirror's line for the block (`[image: …]`).
    pub line: String,
}

/// The longest edge `view_image` sends (what vision models take without scaling down).
pub const VIEW_IMAGE_EDGE: u32 = 1568;

/// A cell whose result a proposal changes: before (now) and after (if accepted).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Effect {
    pub id: String,
    pub kind: String,
    /// `None`: a new cell.
    pub before: Option<ResultView>,
    /// `None`: the cell is deleted.
    pub after: Option<ResultView>,
}

/// A proposal, as the agent sees it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ProposalInfo {
    pub id: String,
    /// `open`, `accepted`, `rejected`, `withdrawn`.
    pub status: String,
    pub proposed_by: String,
    pub message: String,
    pub base_version: u64,
    /// The cells it touches, as `op id` (`insert 01J…`, `modify 01J…`).
    pub changes: Vec<String>,
    /// Some cell changed since the proposal was made.
    pub stale: bool,
    /// The reviewer's note on a decision (a rejection's reason).
    pub decision_note: Option<String>,
    pub accepted_version: Option<u64>,
    /// "If accepted" results (open proposals).
    pub effects: Vec<Effect>,
}

/// A template or snippet in the libraries (ADR-0014), as `templates` lists it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TemplateInfo {
    pub id: String,
    pub version: String,
    pub title: String,
    pub summary: Option<String>,
    /// `builtin` (bundled with Cruncha, read-only) or `user` (the user's own library).
    pub library: String,
    pub category: Vec<String>,
    pub tags: Vec<String>,
    /// Names the template defines with a `_` placeholder: what the user fills in.
    pub inputs: Vec<String>,
    /// Names it promises.
    pub outputs: Vec<String>,
    /// A table template (ADR-0027): a standard's size table; one row inserts as named values.
    pub table: bool,
    /// A set of constants (ADR-0043): each constant inserts as a named calc.
    pub constants: bool,
    /// The names its figure labels (ADR-0049): inserting it puts the figure first, as an image,
    /// unless the user turned that off. Empty: it has no figure.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub figure: Vec<String>,
}

/// One template: its listing, its file and what validation found.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TemplateFile {
    pub info: TemplateInfo,
    /// The `.cruncha.md` file as it is.
    pub text: String,
    /// What validation found wrong (empty: valid).
    pub problems: Vec<String>,
    /// Its worked examples, run here: `PASS name`, `FAIL name: …`, `SKIPPED name: …`.
    pub tests: Vec<String>,
}

/// A material in a materials library (ADR-0051), as `materials` lists it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MaterialInfo {
    /// `<library key>/<material id>`: what `materials` reads and `propose_template` inserts
    /// (as `material:<id>`).
    pub id: String,
    pub name: String,
    /// Metal, Polymer, Ceramic, …
    pub kind: String,
    pub group: String,
    pub specification: String,
    /// The library's title.
    pub library: String,
    /// A library built on or added to this computer (its sources may be licensed).
    pub on_this_computer: bool,
    pub values: usize,
    pub curves: usize,
}

/// One thing a material can insert: a value, a curve, a fit or a fact.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MaterialItemInfo {
    /// `property`, `curve`, `fit`, `fact` or `model` (a stress–strain model, ADR-0053).
    pub kind: String,
    /// The calc name it inserts as (`E`, `E_T`), or the fact's label.
    pub name: String,
    pub title: String,
    /// The value with its unit, a curve's range, a fit's parameters, a fact's text.
    pub value: String,
    pub basis: String,
    pub source: String,
}

/// A material's page.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MaterialDetail {
    pub info: MaterialInfo,
    pub notes: String,
    pub items: Vec<MaterialItemInfo>,
}

/// How to insert a template (`propose_template`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TemplateInsert {
    pub id: String,
    /// Inputs bound to the document's own values: input → the document's name. The input's
    /// definition is left out and the template reads the document's name instead.
    pub bindings: std::collections::BTreeMap<String, String>,
    /// Other names renamed (old → new), for names the document already defines.
    pub rename: std::collections::BTreeMap<String, String>,
    /// The cell to insert after; `None`: the start of the document.
    pub after: Option<String>,
    pub message: String,
    /// A table template's row (its designation, ADR-0027).
    pub row: Option<String>,
    /// A table template's columns to insert (their names); `None`: all of them.
    pub columns: Option<Vec<String>>,
    /// A set of constants' constants to insert (ADR-0043), by the source's names or their
    /// calc names.
    pub constants: Option<Vec<String>>,
    /// Added to every name the insert defines (`S_y` → `S_(y,bolt1)`), before `rename`.
    pub suffix: Option<String>,
    /// For a material (`id` = `material:<library>/<material>`, ADR-0051): what to insert, by
    /// calc name (`E`, `S_y`, `E_T`) or title; `None`: the whole record.
    pub material_items: Option<Vec<String>>,
}

/// What the app provides. Every method acts on the document open in the app; an error
/// (such as "no document is open") is returned to the agent as the tool's error.
pub trait Backend: Clone + Send + Sync + 'static {
    /// The latest version and its results. `wait` asks to wait (bounded) for Python cells
    /// that are due to run, so their results are included.
    fn snapshot(&self, wait: bool) -> impl Future<Output = Result<DocSnapshot, String>> + Send;
    fn history(&self) -> impl Future<Output = Result<Vec<VersionInfo>, String>> + Send;
    fn diff(&self, from: u64, to: u64) -> impl Future<Output = Result<Vec<CellChange>, String>> + Send;
    /// Record a proposal by this server's agent against the latest version. `base_version`
    /// is the version the agent read; cells changed after it are refused.
    fn propose(
        &self,
        base_version: Option<u64>,
        message: String,
        edits: Vec<Edit>,
    ) -> impl Future<Output = Result<ProposalInfo, String>> + Send;
    /// The document's open proposals and this agent's decided ones (newest last).
    fn proposals(&self) -> impl Future<Output = Result<Vec<ProposalInfo>, String>> + Send;
    /// Withdraw one of this agent's open proposals.
    fn withdraw(&self, id: String) -> impl Future<Output = Result<ProposalInfo, String>> + Send;
    /// The document at a named snapshot, read-only, with its results (ADR-0023: archived
    /// snapshots too).
    fn snapshot_named(&self, name: String) -> impl Future<Output = Result<DocSnapshot, String>> + Send {
        async move { Err(format!("this server can't read snapshot “{name}”")) }
    }
    /// The documents open in the app (ADR-0024).
    fn documents(&self) -> impl Future<Output = Result<Vec<DocumentInfo>, String>> + Send {
        async { Ok(Vec::new()) }
    }
    /// This backend for the MCP client that named itself `name` in `initialize` (its
    /// `clientInfo.name`), so a shared server tells its clients apart (ADR-0032 AGENT-7).
    /// Unchanged by default.
    fn for_client(&self, name: &str) -> Self {
        let _ = name;
        self.clone()
    }
    /// This backend acting on another open document, named by ID or name.
    fn for_document(&self, document: String) -> impl Future<Output = Result<Self, String>> + Send {
        async move { Err(format!("this server can't act on another document ({document})")) }
    }
    /// Propose copying `cell_ids` from the open document `from` into this one, after `after`,
    /// with `rename` applied, as one proposal here.
    fn propose_copy(
        &self,
        from: String,
        cell_ids: Vec<String>,
        after: Option<String>,
        rename: std::collections::BTreeMap<String, String>,
        message: String,
    ) -> impl Future<Output = Result<ProposalInfo, String>> + Send {
        let _ = (cell_ids, after, rename, message);
        async move { Err(format!("this server can't copy from {from}")) }
    }
    /// The archive: snapshots kept from removed history and the save log; with `cell`, only
    /// saves that changed it.
    fn archive(&self, cell: Option<String>) -> impl Future<Output = Result<ArchiveView, String>> + Send {
        let _ = cell;
        async { Ok(ArchiveView::default()) }
    }
    /// The templates and snippets in both libraries (hidden built-in ones left out).
    fn templates(&self) -> impl Future<Output = Result<Vec<TemplateInfo>, String>> + Send {
        async { Ok(Vec::new()) }
    }
    /// One template by id.
    fn template(&self, id: String) -> impl Future<Output = Result<TemplateFile, String>> + Send {
        async move { Err(format!("no template {id}")) }
    }
    /// Every material in the materials libraries (ADR-0051).
    fn materials(&self) -> impl Future<Output = Result<Vec<MaterialInfo>, String>> + Send {
        async { Ok(Vec::new()) }
    }
    /// One material by `<library>/<material>` id.
    fn material(&self, id: String) -> impl Future<Output = Result<MaterialDetail, String>> + Send {
        async move { Err(format!("no material {id}")) }
    }
    /// Propose inserting a template (ADR-0014 §3, §7) into this document, as one proposal.
    /// The image block `cell` as shown, at the latest version, a past `version` or a
    /// `snapshot` (ADR-0031 §9): one image, or an image row's images (`index`: just that one,
    /// counting from 0).
    fn view_image(
        &self,
        cell: String,
        index: Option<usize>,
        version: Option<u64>,
        snapshot: Option<String>,
    ) -> impl Future<Output = Result<Vec<ImageData>, String>> + Send {
        let _ = (cell, index, version, snapshot);
        async { Err("images aren't available here".to_owned()) }
    }

    fn propose_template(&self, insert: TemplateInsert) -> impl Future<Output = Result<ProposalInfo, String>> + Send {
        async move { Err(format!("this server can't insert template {}", insert.id)) }
    }
}
