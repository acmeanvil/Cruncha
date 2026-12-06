// SPDX-License-Identifier: GPL-3.0-or-later
//! The app's state: the open document and the preferences. Tauri commands are thin wrappers
//! around these methods, so everything here can be tested without a window.
//!
//! The app process is the single writer of any document it has open (ADR-0003): it holds the
//! `Store` and its lock. The editor's edits arrive as batched change sets through
//! [`Session::commit`]: one commit per submitted calc or per idle pause in prose.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use cruncha_store::{
    ArchivePreview, ArchivedSave, Cell, CellKind, Change, CommitKind, Error, Provenance, PruneReport, Ref, Retention,
    RetentionPreview, Store, VersionInfo,
};
use serde::{Deserialize, Serialize};

use crate::engine::{CellResult, Engine};
use crate::proposals::{self, ProposalView};
use crate::report::{self, DocFacts, ReportSettings, ReportStyle};
use crate::python::{Notify, Python};

pub type Result<T> = std::result::Result<T, String>;

/// One change from the editor.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
#[allow(
    clippy::large_enum_variant,
    reason = "short-lived values from one IPC call; boxing would only hurt ergonomics"
)]
pub enum ChangeView {
    Upsert { cell: Cell },
    Delete { id: String },
}

/// What "Make multiplication and function calls explicit" did (ADR-0035 §8, ADR-0042).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplicitView {
    /// How many calcs were rewritten (all in one commit).
    pub changed: usize,
    /// Calcs left with their error, and why.
    pub left: Vec<ExplicitLeft>,
    pub commit: Option<CommitView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplicitLeft {
    pub id: String,
    pub note: String,
}

/// What a commit returns: the new document state and the results to show.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitView {
    pub info: DocInfo,
    pub results: HashMap<String, CellResult>,
    /// Things the user should know about what was saved (a pasted image whose file this
    /// document doesn't have, ADR-0032 UI-11).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// A commit for the debug log: how many changes of each kind (`3 change(s): 2 calc, 1 deleted`),
/// never what they say (ADR-0029's privacy rule; ADR-0032 AGENT-2).
fn change_kinds(changes: &[ChangeView]) -> String {
    let mut kinds: std::collections::BTreeMap<&str, usize> = Default::default();
    for c in changes {
        *kinds
            .entry(match c {
                ChangeView::Upsert { cell } => cell.kind.as_str(),
                ChangeView::Delete { .. } => "deleted",
            })
            .or_default() += 1;
    }
    let parts: Vec<String> = kinds.iter().map(|(k, n)| format!("{n} {k}")).collect();
    format!("{} change(s): {}", changes.len(), parts.join(", "))
}

/// A note for each saved prose cell that shows an image this document has no file for (with
/// [`Session::with_assets`], a hash it doesn't hold and no open document had): the block shows
/// a missing image, and the user is told why (ADR-0032 UI-11).
fn missing_images(changes: &[Change]) -> Vec<String> {
    let mut missing = 0;
    for c in changes {
        if let Change::Upsert(cell) = c
            && cell.kind == CellKind::Prose
        {
            missing += cruncha_prose::assets(&cruncha_prose::parse_json(&cell.source))
                .iter()
                .filter(|a| cruncha_store::valid_asset_hash(a) && !cell.assets.contains(a))
                .count();
        }
    }
    match missing {
        0 => Vec::new(),
        n => vec![format!(
            "{} saved without {} file: {} copied from a document that isn't open any more (or from another Cruncha). Open the document it came from and paste again.",
            if n == 1 { "An image was" } else { "Images were" },
            if n == 1 { "its" } else { "their" },
            if n == 1 { "it was" } else { "they were" },
        )],
    }
}

/// Which state of the document: the latest, a version, or a named version.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct At {
    pub version: Option<u64>,
    #[serde(rename = "ref")]
    pub ref_name: Option<String>,
}

/// The actor recorded on this user's commits.
pub(crate) fn local_actor() -> String {
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "local".into());
    format!("user:{user}")
}

fn err(e: Error) -> String {
    e.to_string()
}

/// App-wide preferences (the Preferences page).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prefs {
    /// Retention for documents that don't set their own (ADR-0011). Default: keep everything.
    #[serde(default)]
    pub default_retention: Retention,
    /// Recently opened documents, most recent first.
    #[serde(default)]
    pub recent: Vec<String>,
    /// Ids of documents trusted to run their code (documents created here are). Trust is
    /// bound to the code it was given for (ADR-0038): the approved code of each is in
    /// `trusted-code.json` beside this file ([`crate::trusted_code`]); other code in a
    /// trusted document waits for Run.
    #[serde(default)]
    pub trusted: Vec<String>,
    /// Where each trusted document was last opened (id → path), for the Settings page.
    #[serde(default)]
    pub trusted_paths: std::collections::BTreeMap<String, String>,
    /// Type sizes in the editor, in CSS pixels.
    #[serde(default)]
    pub text_sizes: TextSizes,
    /// The office's report style (company, logo, accent color, paper).
    #[serde(default)]
    pub report_style: ReportStyle,
    /// Agents: the default one, per-agent models and connections, provider accounts.
    #[serde(default)]
    pub agents: crate::agent_panel::AgentSettings,
    /// The open tabs (paths, in order) and the active one, reopened at the next launch
    /// (ADR-0024). Quitting leaves them as they are; closing a tab removes it.
    #[serde(default)]
    pub open_tabs: Vec<String>,
    #[serde(default)]
    pub active_tab: Option<String>,
    /// The user's template library (ADR-0014 §4); `None`: `<app data>/library/`.
    #[serde(default)]
    pub library_dir: Option<String>,
    /// Built-in templates the user hid, by id.
    #[serde(default)]
    pub hidden_templates: Vec<String>,
    /// Settings → Images (ADR-0031): large imports, the rendition cache.
    #[serde(default)]
    pub images: crate::images::ImagePrefs,
    /// Settings → Numbers (ADR-0034): decimal places and separators for documents that don't
    /// set their own.
    #[serde(default)]
    pub numbers: crate::engine::NumberFormat,
    /// Settings → Trusted documents (ADR-0042 §2): "Run code also runs new or changed code
    /// without asking". Off by default: ▶ Run code runs only code this computer approved and
    /// lists the rest. On this computer only: never read from a document, never set by an agent.
    #[serde(default)]
    pub run_code_runs_new_code: bool,
    /// The Templates and Tables tabs' "Insert the figure" unticked (ADR-0049 §4): templates
    /// insert without their figure. Off by default, so figures are inserted.
    #[serde(default)]
    pub leave_out_template_figures: bool,
}

/// An image stored in a document (ADR-0031): what the editor puts in the new block.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageView {
    pub asset: String,
    pub mime: String,
    pub px: [u32; 2],
    pub orient: u8,
    pub flip: bool,
    pub reduced: Option<[u32; 2]>,
    /// The file name it came from (no folders), or empty for a paste.
    pub origin: String,
    /// Bytes stored.
    pub bytes: u64,
}

impl ImageView {
    /// What `p` would be if stored (a preview: no asset yet).
    pub fn unstored(p: &crate::images::Prepared) -> ImageView {
        ImageView {
            asset: String::new(),
            mime: p.mime.into(),
            px: p.px,
            orient: p.orient,
            flip: p.flip,
            reduced: p.reduced,
            origin: String::new(),
            bytes: p.bytes.len() as u64,
        }
    }
}

/// What importing one image did.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ImportOutcome {
    Stored { image: ImageView },
    /// Large, and the settings ask: answer with [`Session::decide_images`] and the token.
    Ask { token: String, name: String, px: [u32; 2], bytes: u64, reduced_px: [u32; 2], reduced_bytes: u64 },
    Failed { name: String, reason: String },
}

/// What reloading an image from its file did (ADR-0031 §8).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ReloadOutcome {
    /// The file is as it was: nothing stored.
    Unchanged,
    /// A new image, stored; the block points at it once the editor applies it.
    Reloaded { image: ImageView },
}

/// The file an import was read from: its full path (kept on this computer only) and the
/// SHA-256 of its bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct FileOrigin {
    pub path: String,
    pub hash: String,
}

/// One image to import: its name (a path is cut to its file name), byte size, what
/// [`crate::images::plan`] decided, and the file it came from (none when pasted).
pub struct ImportFile {
    pub name: String,
    pub size: usize,
    pub plan: std::result::Result<crate::images::Planned, String>,
    pub from: Option<FileOrigin>,
}

/// Read and plan image files (blocking: run it off the session lock).
pub fn read_image_files(paths: Vec<String>, prefs: &crate::images::ImagePrefs, decision: Option<bool>) -> Vec<ImportFile> {
    paths
        .into_iter()
        .map(|p| match std::fs::read(&p) {
            Ok(bytes) => ImportFile {
                size: bytes.len(),
                plan: crate::images::plan(&bytes, prefs, decision),
                from: Some(FileOrigin { hash: crate::image_sources::file_hash(&bytes), path: p.clone() }),
                name: p,
            },
            Err(e) => ImportFile { name: p, size: 0, plan: Err(format!("can't read the file: {}", e.kind())), from: None },
        })
        .collect()
}

/// Read the file an image came from for "Reload from file" (blocking): `None` when it hasn't
/// changed. It's stored as it was the first time: reduced again if it was reduced, else kept.
pub fn read_reload(source: &crate::image_sources::Source, prefs: &crate::images::ImagePrefs) -> Result<Option<ImportFile>> {
    let bytes = std::fs::read(&source.path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("the file isn't there any more: {}", source.path),
        k => format!("can't read {}: {k}", source.path),
    })?;
    let hash = crate::image_sources::file_hash(&bytes);
    if hash == source.file_hash {
        return Ok(None);
    }
    Ok(Some(ImportFile {
        name: source.path.clone(),
        size: bytes.len(),
        plan: crate::images::plan(&bytes, prefs, Some(source.reduced)),
        from: Some(FileOrigin { path: source.path.clone(), hash }),
    }))
}

/// An import waiting for the answer to "reduce?", both versions prepared.
struct PendingImage {
    doc: String,
    name: String,
    original: crate::images::Prepared,
    reduced: crate::images::Prepared,
    from: Option<FileOrigin>,
}

/// The file name of `name` without its folders (`origin` never holds a path, ADR-0031 §8).
pub fn file_name_only(name: &str) -> String {
    name.rsplit(['/', '\\']).next().unwrap_or_default().chars().take(200).collect()
}

/// A document's own settings, kept in its meta cell (so they are versioned like any edit).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSettings {
    /// The report's title block and contents.
    pub report: ReportSettings,
    /// Type sizes for this document (`None`: the app's).
    pub text_sizes: Option<TextSizes>,
    /// How this document shows numbers (ADR-0034); each `None` is the app's.
    #[serde(default)]
    pub numbers: DocumentNumbers,
}

/// A document's own number display (meta cell `attrs.numbers`): each setting, or `None` for the
/// app's.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentNumbers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separators: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

/// The Python environment, independent of any document.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PythonEnv {
    pub available: bool,
    pub interpreter: Option<String>,
    /// The environment's name (it identifies the package lockfile).
    pub label: String,
    /// Where environments live.
    pub base: String,
}

/// Type sizes in the editor, in CSS pixels. Headings scale with `text` (H1 2×, H2 1.5×, …).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TextSizes {
    /// Prose and headings.
    pub text: f64,
    /// Calc cells: the typeset math, its source and description.
    pub calc: f64,
    /// Python and other code cells, and their output.
    pub code: f64,
}

impl Default for TextSizes {
    fn default() -> Self {
        TextSizes {
            text: 15.0,
            calc: 15.0,
            code: 13.0,
        }
    }
}

/// Fresh results of the latest version, computed in the background (Python cells finished).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultsEvent {
    pub doc_id: String,
    pub version: u64,
    pub results: HashMap<String, CellResult>,
}

/// Python, as the open document sees it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PythonStatus {
    /// The environment is set up.
    pub available: bool,
    pub interpreter: Option<String>,
    /// The open document may run code.
    pub trusted: bool,
    /// Code cells whose code this computer hadn't approved for the document when it was
    /// opened, restored or took a proposal, and still hasn't (ADR-0038): they wait for Run.
    pub unvetted: Vec<String>,
    /// Python and Rust cells run in a sandbox here (no files, network or other programs). Where
    /// this system can't provide one they don't run at all (ADR-0040), and `sandbox_error` says
    /// why.
    pub sandboxed: bool,
    /// Why this system can't sandbox cells (a Linux kernel without Landlock, …), if it can't.
    pub sandbox_error: Option<String>,
    /// The open document has Python cells.
    pub has_python: bool,
    /// Rust is set up (ADR-0006), and the document has Rust cells.
    pub rust_available: bool,
    pub has_rust: bool,
}

/// A cell's kind and source (pasted, copied, or to rename).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceView {
    pub kind: String,
    pub source: String,
}

/// What renaming a variable changes (ADR-0045 §3): the cells' sources with the name renamed
/// (in the order given), and what the confirmation says before anything is changed.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePlan {
    pub old: String,
    pub new: String,
    pub sources: Vec<String>,
    /// The cells (indices) whose source changes.
    pub changed: Vec<usize>,
    /// Cells that define the name, and cells that only read it.
    pub definitions: usize,
    pub uses: usize,
    /// Python and Rust cells that change: each waits for Run again (ADR-0038).
    pub code_cells: usize,
    pub warnings: Vec<String>,
}

/// A name near `name` that `taken` doesn't hold. It reads the same in every language: `M2`,
/// `M3`, … (in a calc `M_2` is the name `M₂`, in Python `M_2`), or `x1_b`, `x1_c`, … for a
/// name ending in a digit. A calc's parenthesized subscript takes the number inside:
/// `X_(CO2,dry,2)`.
fn free_name(name: &str, taken: &BTreeSet<String>) -> String {
    let candidates: Box<dyn Iterator<Item = String>> = if let Some(open) = name.strip_suffix(')').filter(|n| n.contains("_(")) {
        let open = open.to_owned();
        Box::new((2..).map(move |k| format!("{open},{k})")))
    } else if name.chars().last().is_some_and(char::is_numeric) {
        let name = name.to_owned();
        Box::new(('b'..='z').map(move |c| format!("{name}_{c}")))
    } else {
        let name = name.to_owned();
        Box::new((2..).map(move |k| format!("{name}{k}")))
    };
    candidates.into_iter().find(|n| !taken.contains(n)).unwrap_or_else(|| format!("{name}_copy"))
}

/// Whether `source` has `name` as a whole word (for a cell that can't be scanned).
fn mentions(source: &str, name: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    source.match_indices(name).any(|(i, m)| {
        !source[..i].chars().next_back().is_some_and(part) && !source[i + m.len()..].chars().next().is_some_and(part)
    })
}

/// A name pasted cells define that the document already defines (ADR-0024).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClashView {
    pub name: String,
    /// The pasted cells (indices) that define it.
    pub cells: Vec<usize>,
    /// A free name to rename it to.
    pub suggestion: String,
    /// Other names those cells define, which don't clash: such a cell can't just be left out.
    pub others: Vec<String>,
}

/// An open document, as the tab bar shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenDocView {
    pub id: String,
    pub name: String,
    pub path: String,
    pub version: u64,
    pub active: bool,
}

/// How many recent documents to remember.
const MAX_RECENT: usize = 8;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefView {
    pub name: String,
    pub version: u64,
    pub message: String,
    pub actor: String,
    pub created_at_ms: i64,
    /// The version itself was pruned; the ref is read from its pin.
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocInfo {
    pub path: String,
    pub name: String,
    pub id: String,
    pub version: u64,
    pub earliest_version: u64,
    pub history_bytes: u64,
    /// Of `history_bytes`, the images (ADR-0031), each stored once.
    pub assets_bytes: u64,
    /// Stored code-cell results (ADR-0018), counted apart from history.
    pub results_bytes: u64,
    /// The document's own policy; `None` means it uses the app default.
    pub retention: Option<Retention>,
    /// The policy that applies: the document's own or the app default.
    pub effective_retention: Retention,
    pub refs: Vec<RefView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionView {
    pub version: u64,
    pub timestamp_ms: i64,
    pub kind: CommitKind,
    pub actor: String,
    pub message: String,
    pub restored_from: Option<u64>,
    pub pruned_before: Option<u64>,
}

impl From<VersionInfo> for VersionView {
    fn from(v: VersionInfo) -> Self {
        VersionView {
            version: v.version,
            timestamp_ms: v.timestamp_ms,
            kind: v.kind,
            actor: v.actor,
            message: v.message,
            restored_from: v.restored_from,
            pruned_before: v.pruned_before,
        }
    }
}

/// What archiving the snapshot groups before `cutoff` would do (ADR-0023).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivePreviewView {
    pub from_version: u64,
    pub cutoff: u64,
    pub saves: usize,
    pub bytes_freed: u64,
    /// Snapshots archived (kept and restorable), oldest first.
    pub snapshots: Vec<String>,
}

impl From<ArchivePreview> for ArchivePreviewView {
    fn from(p: ArchivePreview) -> Self {
        ArchivePreviewView {
            from_version: p.from_version,
            cutoff: p.cutoff,
            saves: p.saves,
            bytes_freed: p.bytes_freed,
            snapshots: p.snapshots.into_iter().map(|r| r.name).collect(),
        }
    }
}

/// One row of the save log (ADR-0023).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedSaveView {
    pub version: u64,
    pub at_ms: i64,
    pub actor: String,
    pub message: String,
    pub kind: String,
    pub snapshot: Option<String>,
    pub cells: Vec<String>,
}

impl From<ArchivedSave> for ArchivedSaveView {
    fn from(s: ArchivedSave) -> Self {
        ArchivedSaveView {
            version: s.version,
            at_ms: s.at_us / 1000,
            actor: s.actor,
            message: s.message,
            kind: s.kind,
            snapshot: s.snapshot,
            cells: s.cells,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewView {
    pub earliest_version: u64,
    pub cutoff: Option<u64>,
    pub cutoff_timestamp_ms: Option<i64>,
    pub bytes_freed: u64,
    pub refs_to_pin: Vec<String>,
    pub waits_for_edit: bool,
}

impl From<RetentionPreview> for PreviewView {
    fn from(p: RetentionPreview) -> Self {
        PreviewView {
            earliest_version: p.earliest_version,
            cutoff: p.cutoff,
            cutoff_timestamp_ms: p.cutoff_timestamp_ms,
            bytes_freed: p.bytes_freed,
            refs_to_pin: p.refs_to_pin.into_iter().map(|r| r.name).collect(),
            waits_for_edit: p.waits_for_edit,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PruneView {
    pub pruned_before: u64,
    pub pinned: Vec<String>,
    pub data_files_deleted: usize,
    pub log_files_deleted: usize,
}

impl From<PruneReport> for PruneView {
    fn from(r: PruneReport) -> Self {
        PruneView {
            pruned_before: r.pruned_before,
            pinned: r.pinned,
            data_files_deleted: r.data_files_deleted,
            log_files_deleted: r.log_files_deleted,
        }
    }
}

struct OpenDoc {
    /// The container's id (its manifest's).
    id: String,
    store: Store,
    /// Evaluation state of the latest version (memoized results, current values). Shared with
    /// the Python run loop.
    engine: Arc<Mutex<Engine>>,
    /// The document's Python workers.
    python: Arc<Python>,
    /// This session committed edits, so the document is due a prune when it closes.
    edited: bool,
    /// Pruned already this session (at most once per session, ADR-0011).
    pruned: bool,
    /// The version after the last change to the cells the editor shows (the version at open,
    /// then each commit, accept or restore that changes them; not a settings-only commit, a
    /// snapshot or a prune). A page's save must be based on this version or a later one
    /// (ADR-0032 UI-1: a save is bound to the document and version it was made in).
    content_version: u64,
}

pub struct Session {
    /// The open documents, in tab order (ADR-0024). The app is the single writer of each.
    docs: Vec<OpenDoc>,
    /// The document the next call acts on: chosen per call with [`Session::select`].
    current: Option<String>,
    /// The tab the user is looking at: the default for calls that name no document (the
    /// external agent server's tools, for one).
    active: Option<String>,
    prefs: Prefs,
    prefs_path: Option<PathBuf>,
    /// Where Python environments live, and the worker package.
    python_base: PathBuf,
    /// Cruncha's Rust toolchain (ADR-0006) and the cells built with it, once set up.
    rust_base: PathBuf,
    /// Tests: a Rust cell cache and prelude of their own (`with_test_rust`), never the app's.
    rust_dirs: Option<(PathBuf, PathBuf)>,
    /// Tests on Windows: the build sandbox's launcher (`cruncha-build-sandbox`), since the test
    /// harness, unlike the app, doesn't answer `--build-sandbox`.
    rust_launcher: Option<cruncha_kernel_py::sandbox::Launcher>,
    rust_cells: Option<Arc<cruncha_kernel_rs::cells::Cells>>,
    /// Static renderings of figures for reports (ADR-0017).
    figures: crate::figures::Cache,
    worker_dir: PathBuf,
    /// Receives results computed in the background.
    on_results: Option<Arc<dyn Fn(ResultsEvent) + Send + Sync>>,
    /// Told (with the document id) when proposals change, also when an agent made them.
    on_proposals: Option<Arc<dyn Fn(String) + Send + Sync>>,
    /// The built-in templates, and the user's library unless the preferences say otherwise.
    templates_builtin: PathBuf,
    library_default: PathBuf,
    /// The materials libraries (ADR-0051): the built-in one and `<app data>/materials/`.
    materials: crate::materials::Materials,
    /// Images' renditions (ADR-0031 §4): shared with the `cruncha-image` scheme, which uses
    /// them off the session lock.
    renditions: Arc<crate::images::Renditions>,
    /// Imports waiting for "reduce?", by token.
    pending_images: HashMap<String, PendingImage>,
    /// Where imported images came from (ADR-0031 §8), shared with commands off the lock.
    image_sources: crate::image_sources::Shared,
    /// The stored results this installation computed (AGENT-3), shared by every document's
    /// engine.
    ran_here: crate::ran_here::Shared,
    /// The code this computer approved, by trusted document (ADR-0038).
    trusted_code: crate::trusted_code::TrustedCode,
}

/// Where the template libraries are (Settings).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryInfo {
    pub dir: String,
    pub default_dir: String,
    /// The preferences set `dir` (it isn't the default).
    pub custom: bool,
    pub builtin_dir: String,
}

impl Session {
    /// A session whose preferences live at `prefs_path` (none: in memory only).
    pub fn new(prefs_path: Option<PathBuf>) -> Session {
        let prefs = prefs_path
            .as_deref()
            .and_then(|p| fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let prefs_dir = prefs_path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        let sources_file = prefs_dir.as_ref().map(|d| d.join("image-sources.json"));
        Session {
            docs: Vec::new(),
            current: None,
            active: None,
            prefs,
            prefs_path,
            python_base: std::env::temp_dir().join("cruncha-no-python"),
            rust_base: std::env::temp_dir().join("cruncha-no-rust"),
            rust_dirs: None,
            rust_launcher: None,
            rust_cells: None,
            worker_dir: PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../python")),
            figures: crate::figures::Cache::new(std::env::temp_dir().join("cruncha-figures")),
            on_results: None,
            on_proposals: None,
            templates_builtin: PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../templates")),
            library_default: std::env::temp_dir().join("cruncha-library"),
            materials: crate::materials::Materials::new(
                PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../materials/cruncha.cruncha-materials.json")),
                std::env::temp_dir().join("cruncha-materials"),
            ),
            renditions: Arc::new(crate::images::Renditions::new(std::env::temp_dir().join("cruncha-renditions"), crate::images::ImagePrefs::default().cache_mb)),
            pending_images: HashMap::new(),
            image_sources: Arc::new(std::sync::Mutex::new(crate::image_sources::Sources::load(sources_file))),
            ran_here: crate::ran_here::for_prefs(prefs_dir.as_deref()),
            trusted_code: crate::trusted_code::TrustedCode::load(prefs_dir.as_ref().map(|d| d.join("trusted-code.json"))),
        }
    }

    /// Keep images' renditions in `dir` (ADR-0031 §4).
    pub fn with_image_cache(mut self, dir: PathBuf) -> Session {
        self.renditions = Arc::new(crate::images::Renditions::new(dir, self.prefs.images.cache_mb));
        self
    }

    /// The rendition cache, for use off the session lock.
    pub fn renditions(&self) -> Arc<crate::images::Renditions> {
        self.renditions.clone()
    }

    /// The selected document's ID.
    pub fn doc_id(&self) -> Result<String> {
        Ok(self.doc()?.id.clone())
    }

    pub fn image_sources(&self) -> crate::image_sources::Shared {
        self.image_sources.clone()
    }

    /// The file `asset` was imported from, if this computer knows it.
    pub fn image_source(&self, asset: &str) -> Option<crate::image_sources::Source> {
        self.image_sources.lock().ok()?.get(asset).cloned()
    }

    pub fn image_prefs(&self) -> crate::images::ImagePrefs {
        self.prefs.images.clone()
    }

    /// Import images into the selected document under the settings (`decision`: the answer to
    /// "reduce?", for every large one). Each comes back stored, waiting for that answer, or
    /// refused with its reason. Decoding happens here, under the lock, so the commands instead
    /// run [`crate::images::plan`] off it and call [`Session::store_planned`]; tests use this.
    #[cfg(test)]
    pub async fn import_images(&mut self, files: Vec<(String, Vec<u8>)>, decision: Option<bool>) -> Result<Vec<ImportOutcome>> {
        let prefs = self.image_prefs();
        let planned = files
            .into_iter()
            .map(|(name, bytes)| ImportFile { size: bytes.len(), plan: crate::images::plan(&bytes, &prefs, decision), name, from: None })
            .collect();
        self.store_planned(planned).await
    }

    /// Store what [`crate::images::plan`] decided for each file.
    pub async fn store_planned(&mut self, planned: Vec<ImportFile>) -> Result<Vec<ImportOutcome>> {
        let doc = self.doc()?.id.clone();
        let mut out = Vec::with_capacity(planned.len());
        for ImportFile { name, size, plan, from } in planned {
            let name = file_name_only(&name);
            match plan {
                Err(reason) => {
                    crate::applog::warn("image", format!("import refused ({size} bytes): {reason}"));
                    out.push(ImportOutcome::Failed { name, reason });
                }
                Ok(crate::images::Planned::Store(p)) => out.push(ImportOutcome::Stored { image: self.store_image(p, &name, from.as_ref()).await? }),
                Ok(crate::images::Planned::Ask { original, reduced }) => {
                    let token = ulid::Ulid::generate().to_string();
                    out.push(ImportOutcome::Ask {
                        token: token.clone(),
                        name: name.clone(),
                        px: original.px,
                        bytes: original.bytes.len() as u64,
                        reduced_px: reduced.px,
                        reduced_bytes: reduced.bytes.len() as u64,
                    });
                    // A few undecided imports at most: an abandoned question doesn't pile up.
                    if self.pending_images.len() >= 32 {
                        self.pending_images.clear();
                    }
                    self.pending_images.insert(token, PendingImage { doc: doc.clone(), name, original, reduced, from });
                }
            }
        }
        Ok(out)
    }

    /// Answer "reduce?" for imports that asked. Unknown tokens (answered already) are skipped.
    pub async fn decide_images(&mut self, tokens: Vec<String>, reduce: bool) -> Result<Vec<ImportOutcome>> {
        let mut out = Vec::new();
        for t in tokens {
            let Some(p) = self.pending_images.remove(&t) else { continue };
            self.select(Some(&p.doc))?;
            let chosen = if reduce { p.reduced } else { p.original };
            out.push(ImportOutcome::Stored { image: self.store_image(chosen, &p.name, p.from.as_ref()).await? });
        }
        Ok(out)
    }

    async fn store_image(&mut self, p: crate::images::Prepared, origin: &str, from: Option<&FileOrigin>) -> Result<ImageView> {
        let store = &self.doc()?.store;
        let asset = store.put_asset(&p.bytes).await.map_err(err)?;
        if let Some(f) = from
            && let Ok(mut sources) = self.image_sources.lock()
        {
            let source = crate::image_sources::Source {
                path: f.path.clone(),
                file_hash: f.hash.clone(),
                reduced: p.reduced.is_some(),
                at_ms: crate::image_sources::now_ms(),
            };
            sources.set(&asset, source);
        }
        crate::applog::info(
            "image",
            format!(
                "stored {} {} {}×{}{} ({} bytes)",
                &asset[..12],
                p.mime,
                p.px[0],
                p.px[1],
                p.reduced.map(|r| format!(", reduced from {}×{}", r[0], r[1])).unwrap_or_default(),
                p.bytes.len()
            ),
        );
        Ok(ImageView {
            asset,
            mime: p.mime.into(),
            px: p.px,
            orient: p.orient,
            flip: p.flip,
            reduced: p.reduced,
            origin: origin.to_owned(),
            bytes: p.bytes.len() as u64,
        })
    }

    /// Store "Reduce stored size…"'s image in the selected document (the old asset `from` stays
    /// while any kept version uses it; prune removes it after that).
    pub async fn store_reduced(&mut self, p: crate::images::Prepared, from: &str) -> Result<ImageView> {
        let v = self.store_image(p, "", None).await?;
        crate::applog::info("image", format!("reduced {} to {} ({} bytes)", &from[..from.len().min(12)], &v.asset[..12], v.bytes));
        Ok(v)
    }

    /// Store a reloaded file ([`read_reload`]) for the image `old`. A file whose image is the
    /// one already stored is unchanged too.
    pub async fn store_reload(&mut self, old: &str, file: ImportFile) -> Result<ReloadOutcome> {
        let p = match file.plan? {
            crate::images::Planned::Store(p) => p,
            crate::images::Planned::Ask { original, .. } => original, // not asked: the decision is given
        };
        let image = self.store_image(p, &file_name_only(&file.name), file.from.as_ref()).await?;
        if image.asset == old {
            return Ok(ReloadOutcome::Unchanged);
        }
        crate::applog::info("image", format!("reloaded {} as {} ({} bytes)", &old[..old.len().min(12)], &image.asset[..12], image.bytes));
        Ok(ReloadOutcome::Reloaded { image })
    }

    /// Bytes of renditions in the cache, and "Clear image cache".
    pub fn image_cache_bytes(&self) -> u64 {
        self.renditions.size_bytes()
    }

    pub fn clear_image_cache(&self) -> u64 {
        let freed = self.renditions.clear();
        crate::applog::info("image", format!("cleared the image cache ({freed} bytes)"));
        freed
    }

    /// The images cells for a snippet show (ADR-0031 item 13), read from the selected document,
    /// to keep in the template's file.
    pub async fn snippet_assets(&self, cells: &[crate::library::CellView]) -> Result<Vec<cruncha_templates::Asset>> {
        let mut mimes: Vec<(String, String)> = Vec::new();
        for c in cells.iter().filter(|c| c.kind == "prose") {
            let images = match cruncha_prose::parse_json(&c.source) {
                cruncha_prose::Block::Image(i) => vec![*i],
                cruncha_prose::Block::ImageRow(r) => r,
                _ => vec![],
            };
            for i in images {
                if !mimes.iter().any(|(h, _)| h == &i.asset) {
                    mimes.push((i.asset, i.mime));
                }
            }
        }
        let store = &self.doc()?.store;
        let mut out = Vec::new();
        let mut total = 0;
        for (hash, mime) in mimes {
            let bytes = store.read_asset(&hash).await.map_err(|e| format!("image {}: {e}", &hash[..hash.len().min(12)]))?;
            total += bytes.len();
            if total > cruncha_templates::MAX_ASSET_BYTES {
                return Err(format!("the images come to over {} MB, more than a template carries: reduce them first", cruncha_templates::MAX_ASSET_BYTES >> 20));
            }
            out.push(cruncha_templates::Asset::new(&bytes, &mime));
        }
        Ok(out)
    }

    /// Store a template's images in the selected document before its cells are inserted (or
    /// proposed): each checked against its name. Returns how many.
    pub async fn store_template_assets(&mut self, key: &str) -> Result<usize> {
        let text = self.library().text(key)?;
        let t = cruncha_templates::parse(&text)?;
        let store = &self.doc()?.store;
        for a in &t.manifest.assets {
            let bytes = a.bytes()?;
            store.put_asset(&bytes).await.map_err(err)?;
        }
        // Its figure (ADR-0049 §4), drawn as the document keeps it.
        let figure = crate::library::figure_image(&t).map(|(_, svg)| svg);
        if let Some(svg) = &figure {
            store.put_asset(svg).await.map_err(err)?;
        }
        Ok(t.manifest.assets.len() + usize::from(figure.is_some()))
    }

    /// A template's figure drawn with an insert's renames (ADR-0049 §4), stored in the document,
    /// as the image block the Templates tab inserts.
    pub async fn template_figure_cell(&mut self, key: &str, renames: &BTreeMap<String, String>) -> Result<crate::library::FigureCell> {
        let t = cruncha_templates::parse(&self.library().text(key)?)?;
        let (cell, svg) = crate::library::figure_image_with(&t, renames).ok_or_else(|| format!("{key} has no figure"))?;
        let asset = self.doc()?.store.put_asset(&svg).await.map_err(err)?;
        Ok(crate::library::FigureCell { cell, asset })
    }

    /// Whether the document's latest version shows the image `asset` (a table's figure goes in
    /// once, ADR-0049 §4).
    pub async fn shows_asset(&self, asset: &str) -> Result<bool> {
        Ok(self.cells(None).await?.iter().any(|c| c.assets.iter().any(|a| a == asset)))
    }

    /// The built-in templates in `builtin`; the user's library in `user` unless the
    /// preferences set another folder.
    pub fn with_library(mut self, builtin: PathBuf, user: PathBuf) -> Session {
        self.templates_builtin = builtin;
        self.library_default = user;
        self
    }

    /// The two template libraries (ADR-0014 §4).
    pub fn library(&self) -> crate::library::Library {
        let user = self.prefs.library_dir.as_deref().filter(|d| !d.trim().is_empty()).map(PathBuf::from);
        crate::library::Library { builtin: self.templates_builtin.clone(), user: user.unwrap_or_else(|| self.library_default.clone()) }
    }

    pub fn library_info(&self) -> LibraryInfo {
        let l = self.library();
        LibraryInfo {
            dir: l.user.display().to_string(),
            default_dir: self.library_default.display().to_string(),
            custom: l.user != self.library_default,
            builtin_dir: l.builtin.display().to_string(),
        }
    }

    /// Keep the user's library in `dir` (`None`: the default folder).
    pub fn set_library_dir(&mut self, dir: Option<String>) -> Result<LibraryInfo> {
        let mut prefs = self.prefs.clone();
        prefs.library_dir = dir.filter(|d| !d.trim().is_empty() && Path::new(d) != self.library_default);
        self.set_prefs(prefs)?;
        Ok(self.library_info())
    }

    fn hidden_templates(&self) -> BTreeSet<String> {
        self.prefs.hidden_templates.iter().cloned().collect()
    }

    pub fn templates(&self) -> Vec<crate::library::TemplateSummary> {
        self.library().list(&self.hidden_templates())
    }

    pub fn template(&self, key: &str) -> Result<crate::library::TemplateDetail> {
        self.library().detail(key, &self.hidden_templates())
    }

    /// A template's figure as a PNG data URL for the Templates and Tables tabs (ADR-0049 §3).
    pub fn template_figure(&self, key: &str, dark: bool, highlight: Option<&str>, scale: f64) -> Result<String> {
        use base64::Engine;
        let png = self.library().figure_png(key, dark, highlight, scale)?;
        Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
    }

    /// A table template's detail with the cells a row inserts (ADR-0027 §2).
    pub fn template_row(&self, key: &str, size: &str, columns: Option<&[String]>) -> Result<crate::library::TemplateDetail> {
        self.library().row_detail(key, size, columns, &self.hidden_templates())
    }

    /// A set of constants with the cells the named constants insert (ADR-0043 §1).
    pub fn template_constants(&self, key: &str, names: &[String]) -> Result<crate::library::TemplateDetail> {
        self.library().constants_detail(key, names, &self.hidden_templates())
    }

    /// The built-in materials library in `builtin` (a file) and the user's in `dir` (ADR-0051).
    pub fn with_materials(mut self, builtin: PathBuf, dir: PathBuf) -> Session {
        self.materials = crate::materials::Materials::new(builtin, dir);
        self
    }

    /// Every materials library with its materials (ADR-0051 §3).
    pub fn materials_list(&self) -> Vec<crate::materials::LibraryView> {
        let libs = self.materials.list();
        crate::applog::info("materials", format!("{} libraries, {} materials", libs.len(), libs.iter().map(|l| l.materials.len()).sum::<usize>()));
        libs
    }

    /// One material's page.
    pub fn material(&self, library: &str, id: &str) -> Result<crate::materials::MaterialView> {
        self.materials.material(library, id)
    }

    /// The cells a material's picks insert (its whole record when `picks` is `None`), as a
    /// template's detail for the insert path (ADR-0051 §4).
    pub fn material_insert(&self, library: &str, id: &str, picks: Option<&[String]>) -> Result<crate::library::TemplateDetail> {
        self.materials.insert(library, id, picks)
    }

    /// A material as a template for an agent's proposal (ADR-0051 item 8): `<library>/<material>`
    /// and the items to insert by calc name (`E`, `E_T` or `E_T(T)`), title or pick key;
    /// `None`: the whole record.
    pub fn material_template(&self, id: &str, items: Option<&[String]>) -> Result<crate::library::TemplateDetail> {
        let (key, mat) = id.split_once('/').ok_or_else(|| format!("{id} isn't a material id: `materials` lists them as <library>/<material>"))?;
        let picks = match items {
            None => None,
            Some([]) => return Err("give at least one of the material's items, or omit material_items for the whole record".into()),
            Some(names) => {
                let page = self.material(key, mat)?;
                let mut picks = Vec::new();
                for n in names {
                    let n = n.trim();
                    let dash = |s: &str| s.replace('–', "-").to_lowercase();
                    let found = page.items.iter().find(|x| {
                        x.pick == n || x.name == n || x.name.split('(').next() == Some(n) || x.title.eq_ignore_ascii_case(n) || dash(&x.name) == dash(n)
                    });
                    match found {
                        Some(x) if !picks.contains(&x.pick) => picks.push(x.pick.clone()),
                        Some(_) => {}
                        None => {
                            let names: Vec<&str> = page.items.iter().map(|x| x.name.as_str()).collect();
                            return Err(format!("{} has no item {n}; it has: {}", page.name, names.join(", ")));
                        }
                    }
                }
                Some(picks)
            }
        };
        self.material_insert(key, mat, picks.as_deref())
    }

    /// Copy a materials library into the user's folder (Add library…); its key.
    pub fn add_materials_library(&self, path: &str) -> Result<String> {
        self.materials.add(Path::new(path))
    }

    /// A template's file as it is.
    pub fn template_text(&self, key: &str) -> Result<String> {
        self.library().text(key)
    }

    /// A template by id (the user's library first), with its key.
    pub fn template_by_id(&self, id: &str) -> Result<crate::library::TemplateDetail> {
        let key = self
            .templates()
            .into_iter()
            .find(|t| t.id == id && !t.hidden && t.error.is_none())
            .map(|t| t.key)
            .ok_or_else(|| format!("no template {id}; templates lists them"))?;
        self.template(&key)
    }

    /// A template's cells for the selected document (ADR-0014 §3, §7), as a proposal's
    /// inserts after `after`: inputs in `bindings` (input → the document's name) lose their
    /// definition and read the document's name, `rename` renames other names, and any name
    /// still clashing with the document's is refused with suggestions. A table template
    /// (ADR-0027) inserts `row`'s values of `columns` (all when `None`) before its cells.
    /// (The tests' form: agents call [`Session::template_edits_with`].)
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub async fn template_edits(
        &mut self,
        id: &str,
        bindings: &BTreeMap<String, String>,
        rename: &BTreeMap<String, String>,
        after: Option<String>,
        row: Option<&str>,
        columns: Option<&[String]>,
        suffix: Option<&str>,
    ) -> Result<(crate::library::TemplateDetail, Vec<cruncha_mcp::Edit>)> {
        self.template_edits_with(id, bindings, rename, after, row, columns, suffix, None, None).await
    }

    /// [`Session::template_edits`], or for a set of constants (ADR-0043) the calcs of
    /// `constants` (by the source's names or their calc names).
    #[allow(clippy::too_many_arguments)]
    pub async fn template_edits_with(
        &mut self,
        id: &str,
        bindings: &BTreeMap<String, String>,
        rename: &BTreeMap<String, String>,
        after: Option<String>,
        row: Option<&str>,
        columns: Option<&[String]>,
        suffix: Option<&str>,
        constants: Option<&[String]>,
        material_items: Option<&[String]>,
    ) -> Result<(crate::library::TemplateDetail, Vec<cruncha_mcp::Edit>)> {
        let _op = crate::applog::Op::new("agent", format!("template {id} for a proposal{}", row.map(|r| format!(", row {r}")).unwrap_or_default()));
        let mut t = match id.strip_prefix("material:") {
            Some(m) if row.is_some() || columns.is_some() || constants.is_some() => {
                return Err(format!("material {m} takes `material_items`, not a row, columns or constants"));
            }
            Some(m) => self.material_template(m, material_items)?,
            None if material_items.is_some() => return Err(format!("{id} isn't a material, so it takes no material_items")),
            None => self.template_by_id(id)?,
        };
        match (&t.constants, constants) {
            (Some(_), Some(_)) if row.is_some() || columns.is_some() => {
                return Err(format!("{id} is a set of constants, so it takes no row or columns"));
            }
            (Some(_), Some(names)) => t = self.template_constants(&t.summary.key, names)?,
            (Some(set), None) => {
                let some: Vec<&str> = set.rows.iter().filter(|c| c.common).take(6).map(|c| c.name.as_str()).collect();
                return Err(format!("{id} is a set of constants: give the constants to insert (e.g. {})", some.join(", ")));
            }
            (None, Some(_)) => return Err(format!("{id} isn't a set of constants, so it takes no constants")),
            (None, None) => {}
        }
        match (&t.table, row) {
            (Some(_), Some(size)) => t = self.template_row(&t.summary.key, size, columns)?,
            (Some(table), None) => {
                let sizes: Vec<&str> = table.rows.iter().take(8).map(|r| r[0].as_str()).collect();
                return Err(format!("{id} is a table: give the row to insert (e.g. {})", sizes.join(", ")));
            }
            (None, Some(_)) => return Err(format!("{id} isn't a table template, so it takes no row")),
            (None, None) if columns.is_some() => return Err(format!("{id} isn't a table template, so it takes no columns")),
            (None, None) => {}
        }
        if !t.problems.is_empty() {
            return Err(format!("template {id} doesn't validate: {}", t.problems.join("; ")));
        }
        let existing: BTreeSet<String> = self.cells(None).await?.into_iter().flat_map(|c| c.defines).collect();
        for (input, target) in bindings {
            if !t.summary.inputs.contains(input) {
                return Err(format!("{input} isn't an input of {id} (its inputs: {})", t.summary.inputs.join(", ")));
            }
            if !existing.contains(target) {
                return Err(format!("the document doesn't define {target}, to bind {input} to"));
            }
            if rename.contains_key(input) {
                return Err(format!("{input} is both bound and renamed; give it in one of them"));
            }
        }
        // Leave out the cells that define only bound inputs.
        let code = |k: &str| matches!(k, "calc" | "python" | "rust");
        let mut kept: Vec<&crate::library::CellView> = Vec::new();
        for c in &t.cells {
            if code(&c.kind) {
                let kind = CellKind::parse(&c.kind).ok_or_else(|| format!("unknown kind {}", c.kind))?;
                let names = self.cell_names(kind, &c.source).await?;
                let bound: Vec<&String> = names.defines.iter().filter(|n| bindings.contains_key(*n)).collect();
                if !bound.is_empty() {
                    if bound.len() < names.defines.len() {
                        let others: Vec<&str> = names.defines.iter().filter(|n| !bindings.contains_key(*n)).map(String::as_str).collect();
                        return Err(format!(
                            "{} is defined in a cell that also defines {}, so it can't be bound; rename it instead",
                            bound[0],
                            others.join(", ")
                        ));
                    }
                    continue;
                }
            }
            kept.push(c);
        }
        let mut names = rename.clone();
        // A suffix renames every other name the kept cells define.
        if let Some(sfx) = suffix.filter(|s| !s.trim().is_empty()) {
            let views: Vec<SourceView> =
                kept.iter().filter(|c| code(&c.kind)).map(|c| SourceView { kind: c.kind.clone(), source: c.source.clone() }).collect();
            for (old, new) in self.suffix_names(&views, sfx).await? {
                if !bindings.contains_key(&old) {
                    names.entry(old).or_insert(new);
                }
            }
        }
        names.extend(bindings.iter().filter(|(a, b)| a != b).map(|(a, b)| (a.clone(), b.clone())));
        let views: Vec<SourceView> =
            kept.iter().filter(|c| code(&c.kind)).map(|c| SourceView { kind: c.kind.clone(), source: c.source.clone() }).collect();
        let sources = if names.is_empty() { views.iter().map(|v| v.source.clone()).collect() } else { self.rename_cells(views.clone(), names.clone()).await? };
        let renamed: Vec<SourceView> =
            views.iter().zip(&sources).map(|(v, s)| SourceView { kind: v.kind.clone(), source: s.clone() }).collect();
        let clashes = self.paste_clashes(renamed).await?;
        if !clashes.is_empty() {
            let (inputs, others): (Vec<_>, Vec<_>) = clashes.iter().partition(|c| t.summary.inputs.contains(&c.name));
            let mut hint = Vec::new();
            if !others.is_empty() {
                hint.push(format!(
                    "rename, e.g. {{{}}}",
                    others.iter().map(|c| format!("\"{}\": \"{}\"", c.name, c.suggestion)).collect::<Vec<_>>().join(", ")
                ));
            }
            if !inputs.is_empty() {
                hint.push(format!(
                    "bindings to use the document's value, e.g. {{{}}}, or rename",
                    inputs.iter().map(|c| format!("\"{0}\": \"{0}\"", c.name)).collect::<Vec<_>>().join(", ")
                ));
            }
            return Err(format!(
                "the document already defines {}; insert again with {}",
                clashes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "),
                hint.join(", and ")
            ));
        }
        // Prose travels as Markdown (proposals take prose as Markdown). Listed in reverse with
        // the same `after`, the cells land in order.
        let mut sources = sources.into_iter();
        let mut edits = Vec::with_capacity(kept.len() + 1);
        // The figure first, as the Templates tab inserts it (ADR-0049 §4): its SVG stored
        // before the proposal lists it; a table's only once per document.
        // Drawn with the insert's renames, so its labels are the names the document gets.
        if t.figure.is_some() && !self.prefs.leave_out_template_figures {
            let (cell, svg) = crate::library::figure_image_with(&cruncha_templates::parse(&self.library().text(&t.summary.key)?)?, &names)
                .ok_or("the figure didn't draw")?;
            let asset = cruncha_templates::Asset::new(&svg, "image/svg+xml").sha256;
            let shown = t.table.is_some() && self.shows_asset(&asset).await?;
            if !shown {
                self.doc()?.store.put_asset(&svg).await.map_err(err)?;
                edits.push(cruncha_mcp::Edit::Insert {
                    after: after.clone(),
                    kind: "prose".into(),
                    source: cruncha_prose::to_markdown(&cruncha_prose::parse_json(&cell.source)),
                    description: None,
                });
            }
            if let Some(f) = t.figure.as_mut() {
                f.cell = cell;
                f.asset = asset;
            }
        }
        for c in kept {
            let source = if code(&c.kind) {
                sources.next().expect("a source per code cell")
            } else if c.kind == "prose" {
                cruncha_prose::to_markdown(&cruncha_prose::parse_json(&c.source))
            } else {
                c.source.clone()
            };
            edits.push(cruncha_mcp::Edit::Insert {
                after: after.clone(),
                kind: c.kind.clone(),
                source,
                description: c.attrs.get("description").and_then(|d| d.as_str()).map(str::to_owned),
            });
        }
        edits.reverse();
        Ok((t, edits))
    }

    /// Hide a built-in template from the Templates tab, or show it again.
    pub fn hide_template(&mut self, id: &str, hidden: bool) -> Result<()> {
        let mut prefs = self.prefs.clone();
        prefs.hidden_templates.retain(|x| x != id);
        if hidden {
            prefs.hidden_templates.push(id.to_owned());
        }
        self.set_prefs(prefs)
    }

    /// Keep figures' static renderings (ADR-0017 §4) in `dir`.
    pub fn with_figure_cache(mut self, dir: PathBuf) -> Session {
        self.figures = crate::figures::Cache::new(dir);
        self
    }

    /// The figures a report of `at` needs drawn by the app before export (none cached).
    pub async fn figures_to_render(&mut self, at: &At) -> Result<Vec<crate::figures::FigureJob>> {
        let results = self.results(at).await?;
        Ok(crate::figures::missing(&results, &self.figures))
    }

    /// Keep the app's static rendering of a figure.
    pub fn put_figure(&self, key: &str, svg: &str) -> Result<()> {
        self.figures.put(key, svg)
    }

    /// Use the Python environments under `base` and the worker package in `worker_dir`.
    /// Use Cruncha's Rust toolchain under `base` for Rust cells.
    pub fn with_rust(mut self, base: PathBuf) -> Session {
        self.rust_base = base;
        self
    }

    /// Tests: Cruncha's Rust toolchain under `base`, with a fresh cell cache and the tests'
    /// shared prelude (built once, before any cell runs, so no cell waits on it), under the
    /// temp folder: never the work folder of the app that may be running (ADR-0037).
    #[cfg(test)]
    pub(crate) async fn with_test_rust(mut self, base: PathBuf) -> Session {
        static WARM: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join("cruncha-app-test-rust");
        let prelude = root.join("prelude");
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let work = root.join(format!("cells-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&work);
        if let Some(tc) = cruncha_kernel_rs::env::ready(&base) {
            WARM.get_or_init(|| async {
                let c = cruncha_kernel_rs::cells::Cells::new(tc, prelude.clone()).expect("a Rust runner");
                c.prelude().await.expect("the tests' Rust prelude builds");
            })
            .await;
        }
        self.rust_base = base;
        self.rust_dirs = Some((work, prelude));
        self.rust_launcher = test_build_launcher();
        self
    }

    pub fn rust_base(&self) -> PathBuf {
        self.rust_base.clone()
    }

    /// The Rust cell runner, if Rust is set up (made once, shared by documents).
    fn rust_cells(&mut self) -> Option<Arc<cruncha_kernel_rs::cells::Cells>> {
        if self.rust_cells.is_none()
            && let Some(tc) = cruncha_kernel_rs::env::ready(&self.rust_base)
        {
            let (work, prelude) = match &self.rust_dirs {
                Some((w, p)) => (w.clone(), Some(p.clone())),
                None => (cruncha_kernel_rs::env::work_dir(&self.rust_base), None),
            };
            match cruncha_kernel_rs::cells::Cells::new(tc, work) {
                // A cell's build runs confined (ADR-0037); on Windows this executable starts it in
                // its AppContainer (`--build-sandbox`, main.rs), and without that it doesn't build.
                Ok(c) => {
                    let launcher = self.rust_launcher.clone().or_else(|| {
                        cfg!(windows)
                            .then(|| std::env::current_exe().ok())
                            .flatten()
                            .map(|program| cruncha_kernel_py::sandbox::Launcher { program, args: vec!["--build-sandbox".into()] })
                    });
                    let c = c.with_launcher(launcher);
                    let c = match prelude {
                        Some(p) => c.with_prelude_root(p),
                        None => c,
                    };
                    self.rust_cells = Some(Arc::new(c))
                }
                Err(e) => crate::applog::warn("rust", format!("Rust cells unavailable: {e}")),
            }
        }
        self.rust_cells.clone()
    }

    pub fn with_python(mut self, base: PathBuf, worker_dir: PathBuf) -> Session {
        self.python_base = base;
        self.worker_dir = worker_dir;
        self
    }

    /// Receive results that are computed in the background (after Python cells run).
    pub fn on_proposals(&mut self, f: impl Fn(String) + Send + Sync + 'static) {
        self.on_proposals = Some(Arc::new(f));
    }

    fn proposals_changed(&self) {
        if let (Some(f), Ok(doc)) = (&self.on_proposals, self.doc()) {
            f(doc.id.clone());
        }
    }

    pub fn on_results(&mut self, f: impl Fn(ResultsEvent) + Send + Sync + 'static) {
        self.on_results = Some(Arc::new(f));
    }

    pub fn python_base(&self) -> PathBuf {
        self.python_base.clone()
    }

    /// The open document's engine, for tests that set it up by hand.
    #[cfg(test)]
    pub fn engine_for_tests(&self) -> Arc<Mutex<Engine>> {
        self.doc().expect("a document is open").engine.clone()
    }

    fn doc(&self) -> Result<&OpenDoc> {
        let id = self.current.as_deref().ok_or("no document is open")?;
        self.docs
            .iter()
            .find(|d| d.id == id)
            .ok_or_else(|| "no document is open".into())
    }

    fn doc_mut(&mut self) -> Result<&mut OpenDoc> {
        let id = self.current.clone().ok_or("no document is open")?;
        self.docs
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| "no document is open".into())
    }

    /// Choose the document the following calls act on: `Some(id)` an open document, `None` the
    /// active tab. Every command that acts on a document calls this first (ADR-0024).
    pub fn select(&mut self, doc: Option<&str>) -> Result<()> {
        match doc {
            Some(id) => {
                if !self.docs.iter().any(|d| d.id == id) {
                    return Err(format!("document {id} isn't open"));
                }
                self.current = Some(id.to_owned());
            }
            None => self.current = self.active.clone(),
        }
        Ok(())
    }

    /// [`Session::select`], for chaining: `session.on(doc)?.info()`.
    pub fn on(&mut self, doc: Option<&str>) -> Result<&mut Session> {
        self.select(doc)?;
        Ok(self)
    }

    /// Stop the Python workers of tabs that aren't active and have been idle for `idle`
    /// (ADR-0024: 10 minutes). Their values are gone, so their engines forget them; results
    /// stay on screen and come back from the stored results when the tab shows again. Returns
    /// the documents whose workers stopped.
    pub async fn sleep_idle_workers(&mut self, idle: std::time::Duration) -> Vec<String> {
        let mut stopped = Vec::new();
        for doc in self.docs.iter().filter(|d| Some(&d.id) != self.active.as_ref()) {
            if doc.python.sleep_if_idle(idle).await {
                doc.engine.lock().unwrap().python_restarted();
                stopped.push(doc.id.clone());
            }
        }
        stopped
    }

    /// The names a cell defines and reads: calcs prepared by the engine, Python scanned by
    /// the worker (nothing when Python isn't set up), Rust by `syn`.
    async fn cell_names(&self, kind: CellKind, source: &str) -> Result<crate::rename::CellNames> {
        let doc = self.doc()?;
        Ok(match kind {
            CellKind::Calc => {
                let (d, r) = doc.engine.lock().unwrap().names(source);
                crate::rename::CellNames::new(&d, &r)
            }
            CellKind::Python => {
                let scanned = doc.python.scan(&[source]).await;
                match scanned.into_iter().next() {
                    Some((_, n)) => crate::rename::CellNames::new(&n.defines, &n.reads),
                    None => crate::rename::CellNames::new(&[], &[]),
                }
            }
            CellKind::Rust => {
                let n = doc.engine.lock().unwrap().rust_names(source).clone();
                crate::rename::CellNames::new(&n.defines, &n.reads)
            }
            _ => crate::rename::CellNames::new(&[], &[]),
        })
    }

    /// Names that pasted (or copied) cells define and the selected document already defines
    /// (ADR-0024), with a free name to rename each to (`M_2`, `M_3`, …).
    pub async fn paste_clashes(&mut self, cells: Vec<SourceView>) -> Result<Vec<ClashView>> {
        let existing: BTreeSet<String> = self.cells(None).await?.into_iter().flat_map(|c| c.defines).collect();
        let mut taken = existing.clone();
        let mut out: Vec<ClashView> = Vec::new();
        for (i, c) in cells.iter().enumerate() {
            let kind = CellKind::parse(&c.kind).ok_or_else(|| format!("unknown kind {}", c.kind))?;
            let names = self.cell_names(kind, &c.source).await?;
            taken.extend(names.defines.iter().cloned());
            for name in names.defines.iter().filter(|n| existing.contains(*n)) {
                match out.iter_mut().find(|x| &x.name == name) {
                    Some(x) => x.cells.push(i),
                    None => out.push(ClashView { name: name.clone(), cells: vec![i], suggestion: String::new(), others: Vec::new() }),
                }
            }
            // A cell that also defines names that don't clash can't simply be left out.
            for x in out.iter_mut().filter(|x| x.cells.contains(&i)) {
                for n in names.defines.iter().filter(|n| !existing.contains(*n)) {
                    if !x.others.contains(n) {
                        x.others.push(n.clone());
                    }
                }
            }
        }
        // A suggestion reads the same in every language: `M2`, `M3`, … (in a calc `M_2` is
        // the name `M₂`, in Python `M_2`), or `x1_b`, `x1_c`, … for a name ending in a digit.
        // A calc's parenthesized subscript takes the number inside: `X_(CO2,dry,2)`.
        for x in &mut out {
            x.suggestion = free_name(&x.name, &taken);
            taken.insert(x.suggestion.clone());
        }
        Ok(out)
    }

    /// What renaming the variable `old` to `new` changes in `cells` (every calc and code cell
    /// of the document as the editor has it), or why it can't be done (ADR-0045 §3). The
    /// rename is the insert's: each language's own tools, then every changed cell scanned
    /// again (`rename_cells`), so it changes every definition and use or nothing. The checks
    /// are the insert's too: a name the document already uses is refused with a free one, a
    /// name a calc can't define (or code cells that use it can't spell) is refused with the
    /// reason, and a name that shadows a built-in is warned about.
    pub async fn rename_variable(&mut self, cells: Vec<SourceView>, old: &str, new: &str) -> Result<RenamePlan> {
        let _op = crate::applog::Op::new("edit", format!("plan a variable rename over {} cells", cells.len()));
        let (old, new) = (old.trim(), new.trim());
        let (old_c, new_c) = (crate::rename::canonical(old), crate::rename::canonical(new));
        if new.is_empty() {
            return Err("give the new name".into());
        }
        if new_c == old_c {
            return Err(format!("{old} is its name already"));
        }
        let defined = self.cell_names(CellKind::Calc, &format!("{new} = 1")).await?;
        if defined.defines.len() != 1 || !defined.defines.contains(&new_c) {
            return Err(format!("{new} isn't a name a calc can define: a letter, then letters and digits, with a subscript after _ (M_max, d_(k,max))"));
        }
        let builtin = |n: &str| cruncha_lang::hurmet::BUILT_IN_FUNCTIONS.contains(&n) || cruncha_lang::hurmet::BUILT_IN_REDUCER_FUNCTIONS.contains(&n);
        if builtin(new) {
            return Err(format!("{new} is a built-in function"));
        }
        // A calc's reads come as written (`g_0`), its defines as the engine names them (`g₀`):
        // one variable, so every spelling of it found in the cells is renamed.
        let is_old = |n: &String| crate::rename::canonical(n) == old_c;
        // The name as it is typed when the engine shows subscript digits: `g₀` is typed `g_0`.
        let typed = {
            let digits: String = old_c.chars().rev().take_while(|c| ('₀'..='₉').contains(c)).collect();
            let base: String = old_c.chars().take(old_c.chars().count() - digits.chars().count()).collect();
            let plain: String = digits.chars().rev().map(|c| char::from_digit(c as u32 - '₀' as u32, 10).unwrap()).collect();
            if plain.is_empty() { old_c.clone() } else { format!("{base}_{plain}") }
        };
        let mut spellings: BTreeSet<String> = BTreeSet::from([old.to_owned(), old_c.clone()]);
        let mut all: BTreeSet<String> = BTreeSet::new();
        let (mut definitions, mut uses, mut code_uses) = (0usize, 0usize, 0usize);
        for c in &cells {
            let kind = CellKind::parse(&c.kind).ok_or_else(|| format!("unknown kind {}", c.kind))?;
            // A Python cell that can't be scanned here (Python isn't set up) can't be renamed
            // or checked: if it mentions the name, the rename would leave it behind.
            if kind == CellKind::Python && self.doc()?.python.scan(&[&c.source]).await.is_empty() && mentions(&c.source, old) {
                return Err(format!(
                    "Python isn't set up on this computer, so the Python cell “{}” can't be checked for {old}: set Python up, or rename by hand",
                    c.source.lines().next().unwrap_or_default()
                ));
            }
            let n = self.cell_names(kind, &c.source).await?;
            // A calc that doesn't read (an error in it) has no names to go by: if it mentions
            // the name, the rename would leave it behind without saying so.
            if kind == CellKind::Calc && n.defines.is_empty() && n.reads.is_empty() && (mentions(&c.source, old) || mentions(&c.source, &typed)) {
                return Err(format!(
                    "the calc “{}” has an error, so it can't be checked for {old}: correct it first, or rename by hand",
                    c.source.lines().next().unwrap_or_default()
                ));
            }
            let (defines, reads) = (n.defines.iter().any(is_old), n.reads.iter().any(is_old));
            definitions += defines as usize;
            uses += (reads && !defines) as usize;
            code_uses += ((defines || reads) && kind != CellKind::Calc) as usize;
            for name in n.defines.into_iter().chain(n.reads) {
                if is_old(&name) {
                    spellings.insert(name.clone());
                }
                all.insert(crate::rename::canonical(&name));
            }
        }
        if definitions == 0 {
            return Err(format!("the document doesn't define {old}"));
        }
        if all.contains(&new_c) {
            return Err(format!("the document already uses {new}, and a rename never merges two names. A free name: {}", free_name(new, &all)));
        }
        // Python and Rust spell a name with letters, digits and _; and a calc's `g_0` is the
        // name `g₀`, which code can't spell, so calcs and code would stop sharing the variable.
        let plain = new.chars().all(|c| c.is_alphanumeric() || c == '_') && !new.starts_with(|c: char| c.is_numeric()) && new_c == new;
        if code_uses > 0 && !plain {
            return Err(format!(
                "{code_uses} Python or Rust {} {old}, and can't spell {new}: use letters, digits and _ only, not ending in _ and a number",
                if code_uses == 1 { "cell uses" } else { "cells use" }
            ));
        }
        let names: BTreeMap<String, String> = spellings.into_iter().map(|s| (s, new.to_owned())).collect();
        let sources = self.rename_cells(cells.clone(), names).await?;
        let changed: Vec<usize> = (0..cells.len()).filter(|&i| cells[i].source != sources[i]).collect();
        let code_cells = changed.iter().filter(|&&i| cells[i].kind != "calc").count();
        let mut warnings = Vec::new();
        for (name, what) in [("e", "Euler's number"), ("j", "the imaginary unit")] {
            if new == name {
                warnings.push(format!("{name} will be this document's value, not {what}"));
            }
        }
        Ok(RenamePlan { old: old.to_owned(), new: new.to_owned(), sources, changed, definitions, uses, code_cells, warnings })
    }

    /// These cells' sources with `names` renamed (old → new), each checked by scanning it
    /// again (`rename::check`): a rename that can't be done safely is refused.
    /// The renames that add `suffix` to every name the cells define (old → new): into a calc
    /// name's subscript, or plainly for names a Python or Rust cell uses (`rename::suffixed`).
    pub async fn suffix_names(&mut self, cells: &[SourceView], suffix: &str) -> Result<BTreeMap<String, String>> {
        if !crate::rename::valid_suffix(suffix) {
            return Err(format!("“{suffix}” can't go into a name: use letters and digits"));
        }
        let mut defines = BTreeSet::new();
        let mut code = BTreeSet::new();
        for c in cells {
            let kind = CellKind::parse(&c.kind).ok_or_else(|| format!("unknown kind {}", c.kind))?;
            if !matches!(kind, CellKind::Calc | CellKind::Python | CellKind::Rust) {
                continue;
            }
            let n = self.cell_names(kind, &c.source).await?;
            if kind != CellKind::Calc {
                code.extend(n.defines.iter().chain(&n.reads).cloned());
            }
            defines.extend(n.defines);
        }
        Ok(defines.into_iter().map(|n| {
            let new = crate::rename::suffixed(&n, suffix, code.contains(&n));
            (n, new)
        }).collect())
    }

    pub async fn rename_cells(&mut self, cells: Vec<SourceView>, names: BTreeMap<String, String>) -> Result<Vec<String>> {
        let mut out = Vec::with_capacity(cells.len());
        for c in cells {
            let kind = CellKind::parse(&c.kind).ok_or_else(|| format!("unknown kind {}", c.kind))?;
            let before = self.cell_names(kind, &c.source).await?;
            if !before.defines.iter().chain(&before.reads).any(|n| names.contains_key(n)) {
                out.push(c.source);
                continue;
            }
            let renamed = match kind {
                CellKind::Calc => crate::rename::rename_calc(&c.source, &names, &before.reads),
                CellKind::Python => self.doc()?.python.rename(&c.source, &names).await?,
                CellKind::Rust => cruncha_kernel_rs::rename::rename(&c.source, &names)?,
                _ => c.source.clone(),
            };
            let after = self.cell_names(kind, &renamed).await?;
            crate::rename::check(kind, &c.source, &before, &after, &names)?;
            out.push(renamed);
        }
        Ok(out)
    }

    /// Make `id` the active tab.
    pub async fn activate(&mut self, id: &str) -> Result<DocInfo> {
        self.select(Some(id))?;
        self.active = Some(id.to_owned());
        self.remember_tabs();
        self.info().await
    }

    /// The open documents, in tab order.
    pub fn documents(&self) -> Vec<OpenDocView> {
        self.docs
            .iter()
            .map(|d| OpenDocView {
                id: d.id.clone(),
                name: d
                    .store
                    .root()
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path: d.store.root().display().to_string(),
                version: d.store.version(),
                active: self.active.as_deref() == Some(d.id.as_str()),
            })
            .collect()
    }

    fn effective_retention(&self, store: &Store) -> Retention {
        store
            .retention()
            .cloned()
            .unwrap_or_else(|| self.prefs.default_retention.clone())
    }

    /// Open the document at `path` in a new tab, or switch to its tab if it's open already.
    pub async fn open(&mut self, path: &Path) -> Result<DocInfo> {
        let _op = crate::applog::Op::new("store", format!("open {}", path.display()));
        let root = path.canonicalize().map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some(id) = self.docs.iter().find(|d| d.store.root() == root).map(|d| d.id.clone()) {
            self.remember_recent(&root.display().to_string());
            return self.activate(&id).await;
        }
        let store = Store::open(path).await.map_err(err)?;
        self.opened(store, false, false).await
    }

    /// Hold `store` as the open document and remember it in the recent list. `created`: made
    /// here (a new or sample document), so it is trusted to run its Python cells.
    async fn opened(&mut self, store: Store, edited: bool, created: bool) -> Result<DocInfo> {
        let path = store.root().display().to_string();
        let path_shown = path.clone();
        let id = store.manifest().id.clone();
        let python = Python::new(&self.python_base, &self.worker_dir);
        let rust = self.rust_cells();
        let mut engine = Engine::new();
        engine.numbers = self.prefs.numbers.clone();
        engine.python_available = python.interpreter().is_some();
        engine.rust_available = rust.is_some();
        engine.rust_env = rust.as_ref().map(|r| r.env_label()).unwrap_or_default();
        python.set_rust(rust);
        engine.env = crate::python::env_label(&self.python_base, &self.worker_dir);
        engine.computed_by = crate::stored::this_computer(&local_actor());
        engine.here = self.ran_here.clone();
        engine.doc_id = id.clone();
        if self.docs.iter().any(|d| d.id == id) {
            return Err(format!(
                "a document with the same identity is already open ({}); is this a copy of it?",
                path_shown
            ));
        }
        self.renditions.set_root(&id, Some(store.root().to_path_buf()));
        self.docs.push(OpenDoc {
            id: id.clone(),
            engine: Arc::new(Mutex::new(engine)),
            content_version: store.version(),
            store,
            python,
            edited,
            pruned: false,
        });
        self.current = Some(id.clone());
        self.active = Some(id.clone());
        self.remember_recent(&path);
        self.remember_tabs();
        let mut prefs = self.prefs.clone();
        if created && !prefs.trusted.contains(&id) {
            prefs.trusted.push(id.clone());
        }
        if prefs.trusted.contains(&id) {
            prefs.trusted_paths.insert(id.clone(), path_shown.clone());
        }
        if let Err(e) = self.set_prefs(prefs) {
            crate::applog::warn("app", format!("could not save preferences: {e}"));
        }
        let trusted = self.prefs.trusted.contains(&id);
        let cells = self.cells(None).await?;
        self.scan_python(&cells).await?;
        let created_code = {
            let mut e = self.doc()?.engine.lock().unwrap();
            e.trusted = trusted;
            // Code runs at open only if this computer approved it for this document: the id
            // alone travels with every copy (ADR-0038, SBX-1). Made here: its code is ours.
            if trusted {
                e.approve_codes(self.trusted_code.of(&id));
            }
            if created {
                e.approve(&cells)
            } else {
                if trusted {
                    e.mark_unvetted(&cells);
                }
                Vec::new()
            }
        };
        if !created_code.is_empty() {
            self.trusted_code.add(&id, created_code);
        }
        self.info().await
    }

    /// Record the open tabs and the active one in the preferences (reopened at launch).
    fn remember_tabs(&mut self) {
        let mut prefs = self.prefs.clone();
        prefs.open_tabs = self.docs.iter().map(|d| d.store.root().display().to_string()).collect();
        prefs.active_tab = self
            .active
            .as_deref()
            .and_then(|id| self.docs.iter().find(|d| d.id == id))
            .map(|d| d.store.root().display().to_string());
        if (prefs.open_tabs != self.prefs.open_tabs || prefs.active_tab != self.prefs.active_tab)
            && let Err(e) = self.set_prefs(prefs)
        {
            crate::applog::warn("app", format!("could not save preferences: {e}"));
        }
    }

    /// Put `path` first in the recent list.
    fn remember_recent(&mut self, path: &str) {
        let mut prefs = self.prefs.clone();
        prefs.recent.retain(|p| p != path);
        prefs.recent.insert(0, path.to_owned());
        prefs.recent.truncate(MAX_RECENT);
        if let Err(e) = self.set_prefs(prefs) {
            crate::applog::warn("app", format!("could not save preferences: {e}"));
        }
    }

    /// Have the worker scan Python sources the engine hasn't seen.
    async fn scan_python(&self, cells: &[Cell]) -> Result<()> {
        let doc = self.doc()?;
        let todo: Vec<String> = doc
            .engine
            .lock()
            .unwrap()
            .unscanned(cells)
            .into_iter()
            .map(str::to_owned)
            .collect();
        let refs: Vec<&str> = todo.iter().map(String::as_str).collect();
        let scanned = doc.python.scan(&refs).await;
        let mut e = doc.engine.lock().unwrap();
        for (source, names) in scanned {
            e.set_py_names(&source, names);
        }
        Ok(())
    }

    /// Evaluate the latest version and start running the Python cells that are due.
    async fn latest_results(&mut self) -> Result<HashMap<String, CellResult>> {
        let cells = self.cells(None).await?;
        self.scan_python(&cells).await?;
        self.flush_results().await?;
        let doc = self.doc()?;
        doc.engine.lock().unwrap().doc_version = doc.store.version();
        let run = crate::stored::evaluate(&doc.store, &doc.engine, &cells).await.map_err(err)?;
        // With a cell still running, a newer loop takes over even with nothing due yet: a cell
        // queued behind the running one (an edit that reads its value) would otherwise wait
        // until something else made the document evaluate, since the older loop runs the
        // older cells (found by package 10's limit test).
        let running = doc.engine.lock().unwrap().is_running();
        if !run.jobs.is_empty() || !run.sym_jobs.is_empty() || running {
            let doc_id = doc.store.manifest().id.clone();
            let version = doc.store.version();
            let sink = self.on_results.clone();
            let notify: Notify = Arc::new(move |results| {
                if let Some(f) = &sink {
                    f(ResultsEvent {
                        doc_id: doc_id.clone(),
                        version,
                        results,
                    });
                }
            });
            doc.python
                .start(doc.engine.clone(), Arc::new(cells), notify);
        }
        Ok(run.results)
    }

    /// Python for the open document.
    pub fn python_status(&self) -> Result<PythonStatus> {
        let doc = self.doc()?;
        let interpreter = doc.python.interpreter();
        let trusted = doc.engine.lock().unwrap().trusted;
        let sandbox = cruncha_kernel_py::sandbox::available();
        Ok(PythonStatus {
            available: interpreter.is_some(),
            interpreter: interpreter.map(|p| p.display().to_string()),
            trusted,
            unvetted: Vec::new(),
            sandboxed: sandbox.is_ok(),
            sandbox_error: sandbox.err(),
            has_python: false,
            rust_available: doc.python.rust().is_some(),
            has_rust: false,
        })
    }

    /// Python for the open document, including whether it has Python cells.
    pub async fn python_status_full(&self) -> Result<PythonStatus> {
        let mut st = self.python_status()?;
        let cells = self.cells(None).await?;
        st.has_python = cells.iter().any(|c| c.kind == CellKind::Python);
        st.has_rust = cells.iter().any(|c| c.kind == CellKind::Rust);
        st.unvetted = self.doc()?.engine.lock().unwrap().unvetted(&cells);
        Ok(st)
    }

    /// The environment was just set up: Python cells can run now.
    pub async fn python_ready(&mut self) -> Result<HashMap<String, CellResult>> {
        let available = self.doc()?.python.interpreter().is_some();
        self.doc()?.engine.lock().unwrap().python_available = available;
        self.latest_results().await
    }

    /// Rust was just set up: Rust cells can run now.
    pub async fn rust_ready(&mut self) -> Result<HashMap<String, CellResult>> {
        let rust = self.rust_cells();
        {
            let doc = self.doc()?;
            let mut e = doc.engine.lock().unwrap();
            e.rust_available = rust.is_some();
            e.rust_env = rust.as_ref().map(|r| r.env_label()).unwrap_or_default();
            doc.python.set_rust(rust);
        }
        self.latest_results().await
    }

    /// Let the open document run its code as it is now. `remember`: "Always trust this
    /// document": its code now is approved on this computer (ADR-0038), and code approved
    /// later in it (Run) is remembered too; otherwise "Run this time": only this session.
    pub async fn trust_document(&mut self, remember: bool) -> Result<HashMap<String, CellResult>> {
        let id = self.doc()?.store.manifest().id.clone();
        if remember && !self.prefs.trusted.contains(&id) {
            let mut prefs = self.prefs.clone();
            prefs.trusted.push(id.clone());
            prefs.trusted_paths.insert(id.clone(), self.doc()?.store.root().display().to_string());
            self.set_prefs(prefs)?;
        }
        let cells = self.cells(None).await?;
        let approved = {
            let mut e = self.doc()?.engine.lock().unwrap();
            e.trusted = true;
            e.approve(&cells)
        };
        if remember {
            self.trusted_code.add(&id, approved);
        }
        crate::applog::info("python", format!("trusted {id} ({})", if remember { "always" } else { "this time" }));
        self.latest_results().await
    }

    /// Run code cells: these ids (Run on a cell, the banner's "Run it/them": that approves
    /// their code), or all of them (▶ Run code, "Run all here"). They run even if nothing
    /// changed. Run all leaves out the cells whose code is new or changed since the document
    /// last ran here (`PythonStatus.unvetted`): it neither runs nor approves code the user
    /// hasn't been shown, unless Settings say so (`Prefs::run_code_runs_new_code`, ADR-0042 §2).
    pub async fn run_python(
        &mut self,
        ids: Option<Vec<String>>,
    ) -> Result<HashMap<String, CellResult>> {
        let _op = crate::applog::Op::new("python", "run");
        let cells = self.cells(None).await?;
        let skip: Vec<String> = if ids.is_none() && !self.prefs.run_code_runs_new_code {
            self.doc()?.engine.lock().unwrap().unvetted(&cells)
        } else {
            Vec::new()
        };
        if !skip.is_empty() {
            crate::applog::info("python", format!("run all: {} new or changed code cells not run", skip.len()));
        }
        let chosen: Vec<&Cell> = cells
            .iter()
            .filter(|c| {
                matches!(c.kind, CellKind::Python | CellKind::Rust)
                    && ids.as_ref().is_none_or(|ids| ids.contains(&c.id))
                    && !skip.contains(&c.id)
            })
            .collect();
        let approved = {
            let mut e = self.doc()?.engine.lock().unwrap();
            let approved = e.approve(chosen.iter().copied());
            e.rerun(&chosen.iter().map(|c| c.id.clone()).collect::<Vec<_>>());
            // Run in an untrusted document approves nothing: nothing runs there.
            if e.trusted { approved } else { Vec::new() }
        };
        // Run is the approval of that code; remembered in a document this computer trusts.
        let id = self.doc()?.id.clone();
        if self.prefs.trusted.contains(&id) {
            self.trusted_code.add(&id, approved);
        }
        self.latest_results().await
    }

    /// Stop the running Python cell, and anything queued.
    /// Wait until a cell of the selected document is running in its worker (tests: "running"
    /// is shown before a starting worker has the cell). Returns whether one did in time.
    #[cfg(test)]
    pub fn wait_in_worker(&self, within: std::time::Duration) -> bool {
        let deadline = std::time::Instant::now() + within;
        while std::time::Instant::now() < deadline {
            if self.doc().is_ok_and(|d| d.python.in_worker()) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    /// The selected document's worker limits from its next start (tests lower them).
    #[cfg(test)]
    pub fn set_python_limits(&self, limits: cruncha_kernel_py::limits::Limits) -> Result<()> {
        self.doc()?.python.set_limits(limits);
        Ok(())
    }

    pub fn stop_python(&self) -> Result<()> {
        self.doc()?.python.stop();
        Ok(())
    }

    /// Restart the Python worker, then rerun what's approved.
    pub async fn restart_python(&mut self) -> Result<HashMap<String, CellResult>> {
        let doc = self.doc()?;
        doc.python.restart(&doc.engine).await;
        self.latest_results().await
    }

    /// Forget a recent document (it was moved or deleted).
    /// Stop trusting a document to run its Python cells (it asks again next time it opens).
    pub fn forget_trusted(&mut self, id: &str) -> Result<()> {
        let mut prefs = self.prefs.clone();
        prefs.trusted.retain(|t| t != id);
        prefs.trusted_paths.remove(id);
        self.set_prefs(prefs)?;
        self.trusted_code.forget(id);
        for doc in self.docs.iter().filter(|d| d.id == id) {
            doc.engine.lock().unwrap().trusted = false;
        }
        Ok(())
    }

    pub fn forget_recent(&mut self, path: &str) -> Result<()> {
        let mut prefs = self.prefs.clone();
        prefs.recent.retain(|p| p != path);
        self.set_prefs(prefs)
    }

    /// Create a new, empty document at `path` and open it.
    pub async fn create(&mut self, path: &Path) -> Result<DocInfo> {
        let _op = crate::applog::Op::new("store", format!("create {}", path.display()));
        let store = Store::create(path, &local_actor()).await.map_err(err)?;
        self.opened(store, false, true).await
    }

    /// Create a small example worksheet with some history.
    pub async fn create_sample(&mut self, path: &Path) -> Result<DocInfo> {
        let store = sample_document(path).await.map_err(err)?;
        self.opened(store, true, true).await
    }

    /// Close every open document (the app is quitting).
    pub async fn close_all(&mut self) {
        while let Some(id) = self.docs.first().map(|d| d.id.clone()) {
            self.current = Some(id);
            self.close_tab(false).await;
        }
    }

    /// Close the selected document (its tab). If this session edited it, apply its retention
    /// policy first; `Store::prune` itself refuses when there were no edits since the last
    /// prune. The next tab (or the previous) becomes active if this one was.
    pub async fn close(&mut self) -> Option<PruneView> {
        self.close_tab(true).await
    }

    /// Close the selected document; `forget`: also drop it from the tabs reopened at launch.
    async fn close_tab(&mut self, forget: bool) -> Option<PruneView> {
        let id = self.current.clone()?;
        let at = self.docs.iter().position(|d| d.id == id)?;
        let mut doc = self.docs.remove(at);
        self.renditions.set_root(&id, None);
        if self.active.as_deref() == Some(id.as_str()) {
            self.active = self.docs.get(at).or_else(|| self.docs.last()).map(|d| d.id.clone());
        }
        self.current = self.active.clone();
        if forget {
            self.remember_tabs();
        }
        doc.python.shutdown().await;
        if let Err(e) = crate::stored::flush(&mut doc.store, &doc.engine, &local_actor()).await {
            crate::applog::warn("app", format!("storing results on close failed: {e}"));
        }
        if !doc.edited || doc.pruned {
            return None;
        }
        let policy = self.effective_retention(&doc.store);
        match doc.store.prune(&policy, "system").await {
            Ok(r) => {
                if r.is_some()
                    && let Err(e) = crate::stored::retain_after_prune(&mut doc.store, &doc.engine, "system").await
                {
                    crate::applog::warn("app", format!("trimming stored results failed: {e}"));
                }
                r.map(Into::into)
            }
            Err(e) => {
                crate::applog::warn("app", format!("pruning on close failed: {e}"));
                None
            }
        }
    }

    pub async fn info(&self) -> Result<DocInfo> {
        let doc = self.doc()?;
        let s = &doc.store;
        let earliest = s.earliest_version();
        let refs = s
            .refs()
            .await
            .map_err(err)?
            .into_iter()
            .map(|r: Ref| RefView {
                pinned: r.doc_version < earliest,
                name: r.name,
                version: r.doc_version,
                message: r.message,
                actor: r.actor,
                created_at_ms: r.created_at_us / 1000,
            })
            .collect();
        Ok(DocInfo {
            path: s.root().display().to_string(),
            name: s
                .root()
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            id: s.manifest().id.clone(),
            version: s.version(),
            earliest_version: earliest,
            history_bytes: s.history_size_bytes().map_err(err)?,
            assets_bytes: s.assets_size_bytes().map_err(err)?,
            results_bytes: s.results_size_bytes().map_err(err)?,
            retention: s.retention().cloned(),
            effective_retention: self.effective_retention(s),
            refs,
        })
    }

    /// Is a document selected (and open)?
    pub fn is_open(&self) -> bool {
        self.doc().is_ok()
    }

    /// Cells of `version` (default: the latest).
    pub async fn cells(&self, version: Option<u64>) -> Result<Vec<Cell>> {
        let s = &self.doc()?.store;
        match version {
            None => s.cells().await,
            Some(v) => s.cells_at(v).await,
        }
        .map_err(err)
    }

    pub async fn cells_at_ref(&self, name: &str) -> Result<Vec<Cell>> {
        self.doc()?.store.cells_at_ref(name).await.map_err(err)
    }

    pub async fn cells_at(&self, at: &At) -> Result<Vec<Cell>> {
        match &at.ref_name {
            Some(name) => self.cells_at_ref(name).await,
            None => self.cells(at.version).await,
        }
    }

    /// The page's save (ADR-0032 UI-1): `changes` made in an editor that showed version `base`
    /// of this document, or that committed it. Refused, with nothing written, unless `base` is
    /// a version this document has and none of its shown cells changed after it: a save made
    /// in another document (whose versions differ) or over edits the page didn't load can't
    /// land here. A settings-only commit, a snapshot or a prune since `base` doesn't count.
    pub async fn commit_seen(&mut self, changes: Vec<ChangeView>, message: &str, base: u64) -> Result<CommitView> {
        let doc = self.doc()?;
        let (head, changed) = (doc.store.version(), doc.content_version);
        if base > head || base < changed {
            crate::applog::warn(
                "store",
                format!("commit refused: based on version {base}, document {} at {head} (cells changed at {changed})", doc.id),
            );
            return Err(format!(
                "these edits were made in version {base}, but this document is at version {head}{}: they may belong to another document. Nothing was saved",
                if base > head { "" } else { " and changed since" }
            ));
        }
        self.commit(changes, message).await
    }

    /// "Make multiplication and function calls explicit" (ADR-0035 §8, ADR-0042 §1): every
    /// calc of the open document whose source has an implied product or a function called
    /// without parentheses (`sin x` → `sin(x)`), rewritten by `cruncha_eval::explicit_products_checked` so
    /// it keeps the value Hurmet's reading gave, committed as one version. Calcs the rewriter
    /// leaves (`2h`, `12 500`) keep their error and are listed.
    pub async fn make_products_explicit(&mut self) -> Result<ExplicitView> {
        let _op = crate::applog::Op::new("calc", "make products explicit");
        let mut cells = self.cells(None).await?;
        cells.sort_by(|a, b| a.order_key.cmp(&b.order_key));
        let opts = cruncha_eval::Options { unit_aware: cruncha_eval::UnitAware::Always, ..Default::default() };
        let mut vars = cruncha_eval::Vars::new();
        let (mut changes, mut left) = (Vec::new(), Vec::new());
        for cell in cells.into_iter().filter(|c| c.kind == CellKind::Calc) {
            let e = cruncha_eval::explicit_products_checked(&cell.source, &vars, &opts);
            // The values later calcs read, in the reading the document was written for.
            let run = || {
                cruncha_eval::prepare(&cell.source, &opts)
                    .map(|st| cruncha_eval::evaluate(&st, &vars, &opts).values)
                    .unwrap_or_default()
            };
            for (n, v) in cruncha_lang::hurmet::with_implied(run).0 {
                vars.insert(n, v);
            }
            for l in &e.left {
                left.push(ExplicitLeft { id: cell.id.clone(), note: l.clone() });
            }
            if e.changed() {
                let mut c = cell.clone();
                c.source = e.source;
                changes.push(ChangeView::Upsert { cell: c });
            }
        }
        let changed = changes.len();
        let commit = if changed == 0 {
            None
        } else {
            let message = format!(
                "Make multiplication and function calls explicit (ADR-0035, ADR-0042): {changed} calc{}",
                if changed == 1 { "" } else { "s" }
            );
            Some(self.commit(changes, &message).await?)
        };
        Ok(ExplicitView { changed, left, commit })
    }

    /// Commit the editor's changes as one new version. Returns the new state and its results.
    /// A calc cell's `defines` and `reads` are recomputed from its source, so the stored names
    /// are always the evaluator's.
    pub async fn commit(&mut self, changes: Vec<ChangeView>, message: &str) -> Result<CommitView> {
        // Counts and kinds only: the message quotes the cell it changed (ADR-0032 AGENT-2), and
        // stays in the history, where it belongs.
        let _op = crate::applog::Op::new("store", format!("commit {}", change_kinds(&changes)));
        let changes: Vec<Change> = changes
            .into_iter()
            .map(|c| match c {
                ChangeView::Upsert { cell } => Change::Upsert(cell),
                ChangeView::Delete { id } => Change::Delete(id),
            })
            .collect();
        let changes = self.edited_by_hand(changes).await?;
        let changes = self.with_names(changes).await?;
        let notes = missing_images(&changes);
        let doc = self.doc_mut()?;
        if !changes.is_empty() {
            let message = if message.trim().is_empty() {
                "edit"
            } else {
                message
            };
            doc.store
                .commit(&changes, &local_actor(), message)
                .await
                .map_err(err)?;
            // The save stands; a failed squash after it is tried again on the next one.
            if let Some(e) = doc.store.take_maintenance_error() {
                crate::applog::warn("store", e);
            }
            doc.edited = true;
            // The editor's cells are all but the meta cell (document settings).
            if changes.iter().any(|c| !matches!(c, Change::Upsert(cell) if cell.kind == CellKind::Meta)) {
                doc.content_version = doc.store.version();
            }
        }
        let results = self.results(&At::default()).await?;
        Ok(CommitView {
            info: self.info().await?,
            results,
            notes,
        })
    }

    /// A cell from a template, a pasted document or an accepted proposal whose content the user
    /// then changed is the user's (ADR-0032 UI-10): provenance says who produced or last
    /// approved a cell's content (`cruncha_store::Provenance`), so an edit of its source makes
    /// it `Human`. Where it came from stays in the history. Moving it, or changing only its
    /// attributes (a description), keeps its provenance.
    async fn edited_by_hand(&mut self, changes: Vec<Change>) -> Result<Vec<Change>> {
        let inherited = |c: &Change| {
            matches!(c, Change::Upsert(cell) if matches!(cell.provenance, Provenance::Imported { .. } | Provenance::AiAccepted { .. }))
        };
        if !changes.iter().any(inherited) {
            return Ok(changes);
        }
        let stored: HashMap<String, Cell> = self.cells(None).await?.into_iter().map(|c| (c.id.clone(), c)).collect();
        Ok(changes
            .into_iter()
            .map(|c| match c {
                Change::Upsert(mut cell) => {
                    if let Some(before) = stored.get(&cell.id)
                        && before.source != cell.source
                        && before.provenance == cell.provenance
                        && matches!(cell.provenance, Provenance::Imported { .. } | Provenance::AiAccepted { .. })
                    {
                        cell.provenance = Provenance::Human;
                    }
                    Change::Upsert(cell)
                }
                d => d,
            })
            .collect())
    }

    /// Set the stored names of the cells in `changes`: a calc's from its prepared statement,
    /// a Python cell's from the worker's scan (when Python is set up).
    async fn with_names(&mut self, changes: Vec<Change>) -> Result<Vec<Change>> {
        let python: Vec<Cell> = changes
            .iter()
            .filter_map(|c| match c {
                Change::Upsert(cell) if cell.kind == CellKind::Python => Some(cell.clone()),
                _ => None,
            })
            .collect();
        self.scan_python(&python).await?;
        let changes = self.with_assets(changes).await?;
        let mut engine = self.doc()?.engine.lock().unwrap();
        Ok(changes
            .into_iter()
            .map(|c| match c {
                Change::Upsert(mut cell) => {
                    match cell.kind {
                        CellKind::Calc => (cell.defines, cell.reads) = engine.names(&cell.source),
                        CellKind::Python => {
                            if let Some(n) = engine.py_names(&cell.source) {
                                (cell.defines, cell.reads) = (n.defines.clone(), n.reads.clone());
                            }
                        }
                        CellKind::Rust => {
                            let n = engine.rust_names(&cell.source);
                            (cell.defines, cell.reads) = (n.defines.clone(), n.reads.clone());
                        }
                        _ => {}
                    }
                    Change::Upsert(cell)
                }
                d => d,
            })
            .collect())
    }

    /// Set each proposed prose source's `assets` from its content, as [`Session::with_assets`]
    /// does for a commit, so a prune keeps them while the proposal is open (ADR-0032 STORE-1).
    async fn list_proposed_assets(&self, changes: &mut [cruncha_store::ProposedChange]) -> Result<()> {
        use cruncha_store::ProposedChange as P;
        let store = &self.doc()?.store;
        let kinds: HashMap<String, CellKind> =
            store.cells().await.map_err(err)?.into_iter().map(|c| (c.id, c.kind)).collect();
        for c in changes.iter_mut() {
            let (kind, source, assets) = match c {
                P::Insert { cell, .. } => (Some(cell.kind), Some(cell.source.as_str()), &mut cell.assets),
                P::Modify { id, source, assets, .. } => (kinds.get(id.as_str()).copied(), source.as_deref(), assets),
                P::Delete { .. } => continue,
            };
            let (Some(CellKind::Prose), Some(source)) = (kind, source) else { continue };
            let mut found = Vec::new();
            for a in cruncha_prose::assets(&cruncha_prose::parse_json(source)) {
                if cruncha_store::valid_asset_hash(&a) && store.asset_path(&a).await.map_err(err)?.is_some() {
                    found.push(a);
                }
            }
            *assets = found;
        }
        Ok(())
    }

    /// Set each cell's `assets` (ADR-0031) from its content: a prose cell's images, by hash.
    /// The editor's (or an agent's) value is ignored, so the stored list is always what the
    /// content uses and prune keeps exactly those. A hash this document doesn't hold (pasted
    /// Markdown from another document) isn't listed: the block shows the image as missing.
    async fn with_assets(&self, changes: Vec<Change>) -> Result<Vec<Change>> {
        let store = &self.doc()?.store;
        let mut out = Vec::with_capacity(changes.len());
        for c in changes {
            out.push(match c {
                Change::Upsert(mut cell) => {
                    let mut assets = Vec::new();
                    if cell.kind == CellKind::Prose {
                        for a in cruncha_prose::assets(&cruncha_prose::parse_json(&cell.source)) {
                            if !cruncha_store::valid_asset_hash(&a) {
                                continue;
                            }
                            if store.asset_path(&a).await.map_err(err)?.is_some() || self.copy_asset_from_open(&a).await? {
                                assets.push(a);
                            }
                        }
                    }
                    cell.assets = assets;
                    Change::Upsert(cell)
                }
                d => d,
            });
        }
        Ok(out)
    }

    /// Copy asset `hash` into the selected document from another open document that has it
    /// (a pasted image cell, ADR-0031 §7). Assets are immutable files, so reading one doesn't
    /// touch the other document's tables. Returns whether it was found.
    async fn copy_asset_from_open(&self, hash: &str) -> Result<bool> {
        let here = &self.doc()?.id;
        for d in self.docs.iter().filter(|d| &d.id != here) {
            if d.store.asset_path(hash).await.map_err(err)?.is_some() {
                let bytes = d.store.read_asset(hash).await.map_err(err)?;
                self.doc()?.store.put_asset(&bytes).await.map_err(err)?;
                crate::applog::info("image", format!("copied {} from another open document ({} bytes)", &hash[..12], bytes.len()));
                return Ok(true);
            }
        }
        Ok(false)
    }

    // ---- Proposals (ADR-0016) ----

    /// Every proposal of the open document, newest first. Open ones carry their "if accepted"
    /// results, evaluated on a scratch copy of the latest version.
    pub async fn proposals(&mut self) -> Result<Vec<ProposalView>> {
        let list = self.doc()?.store.proposals().await.map_err(err)?;
        let cells = self.cells(None).await?;
        let revs = self.doc()?.store.cell_revs().await.map_err(err)?;
        let before = self.latest_results().await?;
        let mut out = Vec::with_capacity(list.len());
        for p in list.iter().rev() {
            let after = if p.status == cruncha_store::ProposalStatus::Open {
                Some(self.what_if(&cells, p).await?)
            } else {
                None
            };
            out.push(proposals::view(p, &cells, &revs, &before, after.as_ref()));
        }
        Ok(out)
    }

    /// The results of the latest version with `p` applied (nothing is committed).
    async fn what_if(
        &mut self,
        cells: &[Cell],
        p: &cruncha_store::Proposal,
    ) -> Result<HashMap<String, CellResult>> {
        let provenance = cruncha_store::Provenance::AiProposed { session: proposals::session_of(&p.proposed_by) };
        let (applied, _) = proposals::apply(cells, p, &provenance);
        self.scan_python(&applied).await?;
        Ok(self.doc()?.engine.lock().unwrap().what_if(&applied))
    }

    /// Record an agent's proposal against the latest version. Refused if a cell it touches
    /// changed after `base_version`, or if it would leave a duplicate name or a cycle.
    pub async fn propose(
        &mut self,
        actor: &str,
        base_version: Option<u64>,
        message: &str,
        edits: Vec<cruncha_mcp::Edit>,
    ) -> Result<ProposalView> {
        self.propose_with(actor, base_version, message, edits, &[]).await
    }

    /// [`Session::propose`], the edits allowed to insert the images `figures`: the figure of the
    /// template an agent inserts (ADR-0049 §4), stored by [`Session::template_edits_with`].
    pub async fn propose_with(
        &mut self,
        actor: &str,
        base_version: Option<u64>,
        message: &str,
        edits: Vec<cruncha_mcp::Edit>,
        figures: &[String],
    ) -> Result<ProposalView> {
        let _op = crate::applog::Op::new("agent", format!("proposal from {actor}: {} edit(s)", edits.len()));
        if message.trim().is_empty() {
            return Err("a proposal needs a message saying what it does and why".into());
        }
        let cells = self.cells(None).await?;
        let revs = self.doc()?.store.cell_revs().await.map_err(err)?;
        let mut changes = proposals::to_changes(edits, &cells, &revs, base_version, figures)?;
        self.list_proposed_assets(&mut changes).await?;
        // Names and cycles are checked on the combined document.
        let draft = cruncha_store::Proposal {
            id: String::new(),
            status: cruncha_store::ProposalStatus::Open,
            proposed_by: actor.to_owned(),
            message: message.to_owned(),
            base_version: self.doc()?.store.version(),
            changes: changes.clone(),
            created_at_us: 0,
            decided_by: None,
            decided_at_us: None,
            decision_note: None,
            accepted_version: None,
            seq: 0,
        };
        let provenance = cruncha_store::Provenance::AiProposed { session: proposals::session_of(actor) };
        let (applied, _) = proposals::apply(&cells, &draft, &provenance);
        self.scan_python(&applied).await?;
        {
            let mut e = self.doc()?.engine.lock().unwrap();
            let now = e.graph(&cells);
            let then = e.graph(&applied);
            let mut problems = Vec::new();
            for c in &applied {
                for issue in then.issues(&c.id) {
                    let structural = matches!(
                        issue,
                        cruncha_graph::Issue::DuplicateDefinition { .. } | cruncha_graph::Issue::Cycle { .. }
                    );
                    if structural && !now.issues(&c.id).contains(issue) {
                        problems.push(format!("{}: {issue}", c.id));
                    }
                }
            }
            if !problems.is_empty() {
                return Err(format!("the proposal would break the document: {}", problems.join("; ")));
            }
        }
        let p = self
            .doc_mut()?
            .store
            .propose(changes, message.trim(), actor)
            .await
            .map_err(err)?;
        self.proposals_changed();
        self.proposals()
            .await?
            .into_iter()
            .find(|v| v.id == p.id)
            .ok_or_else(|| "the proposal vanished".into())
    }

    /// Accept an open proposal: one commit by this user, with the proposal's cells marked
    /// `ai:accepted`. A stale proposal (a cell changed since) needs `force`, which replaces
    /// the current source. Changed Python cells still wait for Run (ADR-0005).
    pub async fn accept_proposal(&mut self, id: &str, force: bool) -> Result<CommitView> {
        let _op = crate::applog::Op::new("agent", format!("accept proposal {id}{}", if force { " (forced)" } else { "" }));
        let actor = local_actor();
        let p = self.doc()?.store.proposal(id).await.map_err(err)?;
        if p.status != cruncha_store::ProposalStatus::Open {
            return Err(format!("this proposal is already {}", p.status.as_str()));
        }
        let cells = self.cells(None).await?;
        let revs = self.doc()?.store.cell_revs().await.map_err(err)?;
        let stale = proposals::stale_ids(&p, &cells, &revs);
        if !stale.is_empty() && !force {
            return Err(format!(
                "cells changed since the agent proposed this: {}; review and accept anyway, or reject it",
                stale.join(", ")
            ));
        }
        let provenance = cruncha_store::Provenance::AiAccepted {
            session: proposals::session_of(&p.proposed_by),
            by: actor.clone(),
        };
        let (_, changes) = proposals::apply(&cells, &p, &provenance);
        let changes = self.with_names(changes).await?;
        let message = format!("accept proposal: {}", p.message.lines().next().unwrap_or_default());
        let doc = self.doc_mut()?;
        doc.store.accept(id, &changes, &actor, &message).await.map_err(err)?;
        doc.edited = true;
        doc.content_version = doc.store.version();
        // Code an agent wrote waits for Run, and is listed until it's approved (ADR-0038).
        let changed: HashSet<&str> = changes.iter().map(|c| c.id()).collect();
        let cells = self.cells(None).await?;
        self.doc()?.engine.lock().unwrap().mark_unvetted(cells.iter().filter(|c| changed.contains(c.id.as_str())));
        self.proposals_changed();
        let results = self.results(&At::default()).await?;
        Ok(CommitView { info: self.info().await?, results, notes: Vec::new() })
    }

    /// Reject an open proposal, with an optional note the agent can read.
    pub async fn reject_proposal(&mut self, id: &str, note: &str) -> Result<ProposalView> {
        let _op = crate::applog::Op::new("agent", format!("reject proposal {id}"));
        self.decide(id, cruncha_store::ProposalStatus::Rejected, &local_actor(), note).await
    }

    /// Withdraw one of `actor`'s own open proposals.
    pub async fn withdraw_proposal(&mut self, actor: &str, id: &str) -> Result<ProposalView> {
        let p = self.doc()?.store.proposal(id).await.map_err(err)?;
        if p.proposed_by != actor {
            return Err(format!("proposal {id} isn't yours to withdraw"));
        }
        self.decide(id, cruncha_store::ProposalStatus::Withdrawn, actor, "").await
    }

    async fn decide(
        &mut self,
        id: &str,
        status: cruncha_store::ProposalStatus,
        actor: &str,
        note: &str,
    ) -> Result<ProposalView> {
        self.doc_mut()?.store.decide(id, status, actor, note).await.map_err(err)?;
        self.proposals_changed();
        self.proposals()
            .await?
            .into_iter()
            .find(|v| v.id == id)
            .ok_or_else(|| "the proposal vanished".into())
    }

    /// Take a snapshot: name the latest version as a known-good point (a store tag; it
    /// survives history trimming). Names are unique within a document.
    pub async fn snapshot(&mut self, name: &str, note: &str) -> Result<DocInfo> {
        let name = name.trim();
        if name.is_empty() {
            return Err("a snapshot needs a name".into());
        }
        let doc = self.doc_mut()?;
        doc.store
            .tag(name, note.trim(), &local_actor())
            .await
            .map_err(|e| match e {
                Error::RefExists(n) => format!("there is already a snapshot named “{n}”"),
                e => err(e),
            })?;
        self.info().await
    }

    /// Make an earlier version (or snapshot) the latest again, as a new version: history is
    /// never rewritten, so a restore can be undone the same way.
    pub async fn restore(&mut self, at: &At) -> Result<CommitView> {
        let _op = crate::applog::Op::new("store", "restore");
        let actor = local_actor();
        let doc = self.doc_mut()?;
        let before = doc.store.version();
        let after = match (&at.ref_name, at.version) {
            (Some(name), _) => doc.store.restore_ref(name, &actor).await,
            (None, Some(v)) => doc.store.restore(v, &actor).await,
            (None, None) => Ok(before),
        }
        .map_err(err)?;
        if after != before {
            doc.edited = true;
            doc.content_version = doc.store.version();
        }
        // The restored code runs on its own only if this computer approved it before: an
        // older version may hold code that came from elsewhere (ADR-0038). The rest waits
        // for Run and is listed.
        let cells = self.cells(None).await?;
        self.doc()?.engine.lock().unwrap().mark_unvetted(&cells);
        let results = self.results(&At::default()).await?;
        Ok(CommitView {
            info: self.info().await?,
            results,
            notes: Vec::new(),
        })
    }

    /// Results for every calc cell at `at`. The latest version uses the document's engine
    /// (memoized); history is evaluated afresh.
    pub async fn results(&mut self, at: &At) -> Result<HashMap<String, CellResult>> {
        let _op = crate::applog::Op::new("engine", "evaluate");
        let cells = self.cells_at(at).await?;
        let current = self.doc()?.store.version();
        let latest = at.ref_name.is_none() && at.version.is_none_or(|v| v == current);
        if latest {
            self.latest_results().await
        } else {
            // History is evaluated afresh; Python cells show their stored results (ADR-0018).
            let doc = self.doc()?;
            let past = Mutex::new(doc.engine.lock().unwrap().for_past());
            Ok(crate::stored::evaluate(&doc.store, &past, &cells).await.map_err(err)?.results)
        }
    }

    /// Write the Python runs finished since the last call to the document's stored results.
    /// Never a document version. Returns how many were stored.
    pub async fn flush_results(&mut self) -> Result<usize> {
        let Ok(doc) = self.doc_mut() else { return Ok(0) };
        crate::stored::flush(&mut doc.store, &doc.engine, &local_actor()).await.map_err(err)
    }

    /// Drop every stored result of the open document ("Clear stored results"). This session's
    /// outcomes stay on screen; they are stored again when cells next run.
    pub async fn clear_results(&mut self) -> Result<DocInfo> {
        let doc = self.doc_mut()?;
        doc.store.clear_results(&local_actor()).await.map_err(err)?;
        self.info().await
    }

    /// Evaluate a calc source while it is being typed, against the latest values (nothing is
    /// committed).
    /// A chart read at `x` (ADR-0050 §4), against the open document's last evaluation.
    pub fn chart_probe(&self, source: &str, x: f64) -> Result<crate::engine::ProbeView> {
        self.doc()?.engine.lock().unwrap().chart_probe(source, x)
    }

    pub fn preview_calc(&mut self, source: &str) -> Result<CellResult> {
        Ok(self.doc()?.engine.lock().unwrap().preview(source))
    }

    /// Cells that changed between two versions of the open document.
    pub async fn diff(&self, from: u64, to: u64) -> Result<Vec<cruncha_store::CellDiff>> {
        self.doc()?.store.diff(from, to).await.map_err(err)
    }

    pub async fn history(&self) -> Result<Vec<VersionView>> {
        let h = self.doc()?.store.history().await.map_err(err)?;
        Ok(h.into_iter().map(Into::into).collect())
    }

    /// The document's report settings (title block and options), from its meta cell.
    pub async fn report_settings(&self) -> Result<ReportSettings> {
        Ok(report::settings_of(&self.cells(None).await?))
    }

    /// Save the report settings into the meta cell (created if the document has none): one
    /// commit, so the title block has history like everything else.
    pub async fn set_report_settings(&mut self, settings: ReportSettings) -> Result<CommitView> {
        let mut d = self.document_settings().await?;
        d.report = settings;
        self.set_document_settings(d).await
    }

    /// The document's own settings (from its meta cell).
    pub async fn document_settings(&self) -> Result<DocumentSettings> {
        let cells = self.cells(None).await?;
        let text_sizes = cells
            .iter()
            .find(|c| c.kind == CellKind::Meta)
            .and_then(|c| c.attrs.get("textSizes"))
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        let numbers = cells
            .iter()
            .find(|c| c.kind == CellKind::Meta)
            .and_then(|c| c.attrs.get("numbers"))
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        Ok(DocumentSettings { report: report::settings_of(&cells), text_sizes, numbers })
    }

    /// Save the document's settings into its meta cell (created if it has none), as one
    /// commit. Nothing is committed if they didn't change.
    pub async fn set_document_settings(&mut self, settings: DocumentSettings) -> Result<CommitView> {
        if settings == self.document_settings().await? {
            let results = self.results(&At::default()).await?;
            return Ok(CommitView { info: self.info().await?, results, notes: Vec::new() });
        }
        let cells = self.cells(None).await?;
        let mut cell = match cells.into_iter().find(|c| c.kind == CellKind::Meta) {
            Some(c) => c,
            None => Cell::new(CellKind::Meta, "0", ""),
        };
        if !cell.attrs.is_object() {
            cell.attrs = serde_json::json!({});
        }
        cell.attrs["report"] = serde_json::to_value(&settings.report).map_err(|e| e.to_string())?;
        match &settings.text_sizes {
            Some(t) => cell.attrs["textSizes"] = serde_json::to_value(t).map_err(|e| e.to_string())?,
            None => {
                cell.attrs.as_object_mut().map(|o| o.remove("textSizes"));
            }
        }
        let n = &settings.numbers;
        if let Some(sep) = n.separators.as_deref().filter(|s| !crate::engine::SEPARATORS.contains(s)) {
            return Err(format!("unknown separator style {sep:?}"));
        }
        if let Some(f) = n.format.as_deref().filter(|f| !crate::engine::valid_format(f)) {
            return Err(format!("unknown number format {f:?}"));
        }
        if n == &DocumentNumbers::default() {
            cell.attrs.as_object_mut().map(|o| o.remove("numbers"));
        } else {
            cell.attrs["numbers"] = serde_json::to_value(n).map_err(|e| e.to_string())?;
        }
        self.commit(vec![ChangeView::Upsert { cell }], "edit document settings")
            .await
    }

    /// The Python environment (whether it is set up), with no document needed.
    pub fn python_env(&self) -> PythonEnv {
        let interpreter = cruncha_kernel_py::env::ready(&self.python_base, crate::python::LOCK);
        PythonEnv {
            available: interpreter.is_some(),
            interpreter: interpreter.map(|p| p.display().to_string()),
            label: crate::python::env_label(&self.python_base, &self.worker_dir),
            base: self.python_base.display().to_string(),
        }
    }

    /// Python cells of the latest version that are due to run or running. Evaluates only:
    /// nothing is started.
    pub async fn python_busy(&self) -> Result<bool> {
        let cells = self.cells(None).await?;
        let doc = self.doc()?;
        let jobs = doc.engine.lock().unwrap().evaluate(&cells).jobs;
        Ok(!jobs.is_empty() && doc.python.interpreter().is_some())
    }

    /// The latest version as a report, with the figures and logo it refers to.
    /// The version or snapshot `at` as a report (ADR-0015, ADR-0018). A past version prints
    /// its own cells, title block and options, the snapshots taken up to it, and its Python
    /// cells' stored results; nothing runs for it. Same version, same results → same PDF.
    pub async fn report_at(&mut self, at: &At) -> Result<(cruncha_report::Report, Vec<(String, Vec<u8>)>)> {
        let cells = self.cells_at(at).await?;
        let results = self.results(at).await?;
        let info = self.info().await?;
        let version = match (&at.ref_name, at.version) {
            (Some(name), _) => info
                .refs
                .iter()
                .find(|r| &r.name == name)
                .map(|r| r.version)
                .ok_or_else(|| format!("no snapshot named {name}"))?,
            (None, Some(v)) => v,
            (None, None) => info.version,
        };
        // When that version was committed; a pinned snapshot's history may be pruned, so
        // fall back to when it was taken.
        let committed_ms = self
            .history()
            .await?
            .iter()
            .find(|v| v.version == version)
            .map(|v| v.timestamp_ms)
            .or_else(|| info.refs.iter().find(|r| r.version == version).map(|r| r.created_at_ms))
            .unwrap_or_default();
        let has_python = cells.iter().any(|c| c.kind == CellKind::Python);
        // The environments the Python output came from: stored runs say theirs.
        let mut envs: Vec<String> = results
            .values()
            .filter_map(|r| r.python.as_ref()?.stored.as_ref().map(|f| f.env.clone()))
            .filter(|e| !e.is_empty())
            .collect();
        envs.sort();
        envs.dedup();
        let python_env = has_python.then(|| {
            let here = crate::python::env_label(&self.python_base, &self.worker_dir);
            let live = version == info.version
                && results.values().any(|r| r.python.as_ref().is_some_and(|p| p.stored.is_none() && p.ms.is_some()));
            if live && !envs.contains(&here) {
                envs.push(here.clone());
            }
            if envs.is_empty() { here } else { envs.join(", ") }
        });
        let facts = DocFacts {
            name: info.name,
            id: info.id,
            version,
            committed_ms,
            refs: info.refs.into_iter().filter(|r| r.version <= version).collect(),
            python_env,
            numbers: self.prefs.numbers.clone(),
        };
        let fonts = crate::figures::report_fonts();
        let figure_svg = |mime: &str, spec: &str| self.figures.get(&crate::figures::static_key(mime, spec, &fonts));
        // Image blocks' print renditions: from the rendition cache, else made from the asset.
        let doc = self.doc()?.id.clone();
        let renditions = self.renditions.clone();
        // Made four at a time first, so the build below finds them cached (ADR-0031 item 9:
        // one at a time, 100 images not yet cached took 17 s; a failure shows up there).
        let wanted = report::print_renditions(&cells, &self.prefs.report_style);
        std::thread::scope(|s| {
            for chunk in wanted.chunks(wanted.len().div_ceil(4).max(1)) {
                let (renditions, doc) = (&renditions, &doc);
                s.spawn(move || {
                    for (asset, view) in chunk {
                        if let Some(file) = renditions.asset_file(doc, asset) {
                            let _ = renditions.get(asset, &file, view);
                        }
                    }
                });
            }
        });
        let image = |asset: &str, view: &crate::images::View| {
            let file = renditions.asset_file(&doc, asset).ok_or("the image file isn't in this document")?;
            renditions.get(asset, &file, view)
        };
        Ok(report::build(&cells, &results, &facts, &self.prefs.report_style, &figure_svg, &image))
    }

    pub fn prefs(&self) -> &Prefs {
        &self.prefs
    }

    pub fn set_prefs(&mut self, mut prefs: Prefs) -> Result<()> {
        // Only styles and codes the engine knows (ADR-0034).
        let n = &mut prefs.numbers;
        if !crate::engine::SEPARATORS.contains(&n.separators.as_str()) {
            n.separators = crate::engine::NumberFormat::default().separators;
        }
        if !crate::engine::valid_format(&n.format) {
            n.format = crate::engine::NumberFormat::default().format;
        }
        if let Some(path) = &self.prefs_path {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let tmp = path.with_extension("json.tmp");
            let bytes = serde_json::to_vec_pretty(&prefs).map_err(|e| e.to_string())?;
            fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
            fs::rename(&tmp, path).map_err(|e| e.to_string())?;
        }
        if prefs.run_code_runs_new_code != self.prefs.run_code_runs_new_code {
            crate::applog::info("settings", format!("run_code_runs_new_code = {}", prefs.run_code_runs_new_code));
        }
        self.renditions.set_max_mb(prefs.images.cache_mb);
        // Open documents show numbers the new way at their next evaluation (ADR-0034).
        for d in &self.docs {
            d.engine.lock().unwrap().numbers = prefs.numbers.clone();
        }
        self.prefs = prefs;
        Ok(())
    }

    /// Set the document's own policy, or `None` to use the app default.
    pub async fn set_document_retention(&mut self, policy: Option<Retention>) -> Result<DocInfo> {
        self.doc_mut()?.store.set_retention(policy).map_err(err)?;
        self.info().await
    }

    /// What pruning the open document under `policy` (default: its effective policy) would do.
    pub async fn retention_preview(&self, policy: Option<Retention>) -> Result<PreviewView> {
        let s = &self.doc()?.store;
        let policy = policy.unwrap_or_else(|| self.effective_retention(s));
        Ok(s.retention_preview(&policy).await.map_err(err)?.into())
    }

    /// What archiving every version before `cutoff` (a snapshot's version) would do.
    pub async fn archive_preview(&self, cutoff: u64) -> Result<ArchivePreviewView> {
        Ok(self.doc()?.store.archive_preview(cutoff).await.map_err(err)?.into())
    }

    /// Archive the oldest snapshot groups, up to the one starting at `cutoff` (ADR-0023; the
    /// user confirmed the preview). Stored results are trimmed as after any prune.
    pub async fn archive(&mut self, cutoff: u64) -> Result<DocInfo> {
        let doc = self.doc_mut()?;
        doc.store.archive_before(cutoff, &local_actor()).await.map_err(err)?;
        doc.pruned = true;
        crate::stored::retain_after_prune(&mut doc.store, &doc.engine, "system")
            .await
            .map_err(err)?;
        self.info().await
    }

    /// The save log: every removed save, oldest first; with `cell`, only those that wrote it.
    pub async fn archived(&self, cell: Option<&str>) -> Result<Vec<ArchivedSaveView>> {
        Ok(self.doc()?.store.archived(cell).await.map_err(err)?.into_iter().map(Into::into).collect())
    }

    /// Apply the open document's effective policy now (the user confirmed the preview).
    pub async fn prune_now(&mut self) -> Result<Option<PruneView>> {
        let _op = crate::applog::Op::new("store", "trim history now");
        let policy = self.effective_retention(&self.doc()?.store);
        let doc = self.doc_mut()?;
        let r = doc.store.prune(&policy, "system").await.map_err(err)?;
        if r.is_some() {
            doc.pruned = true;
            crate::stored::retain_after_prune(&mut doc.store, &doc.engine, "system")
                .await
                .map_err(err)?;
        }
        Ok(r.map(Into::into))
    }
}

fn prose(order: &str, text: &str) -> Cell {
    let doc = serde_json::json!({
        "type": "paragraph",
        "content": [{ "type": "text", "text": text }],
    });
    Cell::new(CellKind::Prose, order, doc.to_string())
}

fn heading(order: &str, level: u8, text: &str) -> Cell {
    let doc = serde_json::json!({
        "type": "heading",
        "attrs": { "level": level },
        "content": [{ "type": "text", "text": text }],
    });
    Cell::new(CellKind::Prose, order, doc.to_string())
}

fn calc(id: &str, order: &str, src: &str, defines: &[&str], reads: &[&str]) -> Cell {
    let mut c = Cell::new(CellKind::Calc, order, src);
    c.id = id.into();
    c.defines = defines.iter().map(|s| s.to_string()).collect();
    c.reads = reads.iter().map(|s| s.to_string()).collect();
    c.attrs = serde_json::json!({ "display": "?" });
    c
}

/// The sample's Python cell: the moment along the span, plotted.
const SAMPLE_PYTHON: &str = "import numpy as np
import matplotlib.pyplot as plt

x = np.linspace(0, L, 51)
moment = (w * x * (L - x) / 2).to(\"kip*ft\")
M_max = moment.max()

plt.figure(figsize=(6, 2.4))
plt.plot(x.magnitude, moment.magnitude)
plt.xlabel(\"x (ft)\")
plt.ylabel(\"M (kip·ft)\")
plt.grid(alpha=0.3)";

/// `c` with a description (shown beside the calc and in the variable browser).
fn described(mut c: Cell, description: &str) -> Cell {
    c.attrs["description"] = description.into();
    c
}

/// A simply supported beam check with a few revisions and a tag.
pub async fn sample_document(path: &Path) -> std::result::Result<Store, Error> {
    let me = "user:sample";
    let mut s = Store::create(path, me).await?;
    let w = |v: &str| {
        let c = calc("W", "b1", &format!("w = {v} kip/ft"), &["w"], &[]);
        described(c, "Uniform load, dead + live")
    };
    let l = |v: &str| described(calc("L", "b2", &format!("L = {v} ft"), &["L"], &[]), "Span");
    let m = described(
        calc("M", "b3", "M = w × L^2 / 8 = ?? kip·ft", &["M"], &["w", "L"]),
        "Maximum bending moment, at midspan",
    );
    s.commit(
        &[
            Change::Upsert(heading("a0", 1, "Beam check")),
            Change::Upsert(prose(
                "a1",
                "Simply supported beam under a uniform load: maximum bending moment.",
            )),
            Change::Upsert(heading("a2", 2, "Loads and span")),
            Change::Upsert(w("1.2")),
            Change::Upsert(l("24")),
            Change::Upsert(heading("b25", 2, "Bending moment")),
            Change::Upsert(m),
        ],
        me,
        "start beam check",
    )
    .await?;
    s.commit(&[Change::Upsert(w("1.5"))], me, "update dead load")
        .await?;
    let mut py = Cell::new(CellKind::Python, "c0", SAMPLE_PYTHON);
    py.id = "PY".into();
    py.reads = vec!["L".into(), "w".into()];
    py.defines = vec!["x".into(), "moment".into(), "M_max".into()];
    s.commit(
        &[
            Change::Upsert(prose("b9", "Moment diagram along the span:")),
            Change::Upsert(py),
        ],
        me,
        "add moment diagram",
    )
    .await?;
    s.tag("Rev A", "issued for review", me).await?;
    s.commit(&[Change::Upsert(l("26"))], me, "span revised to 26 ft")
        .await?;
    s.commit(
        &[
            Change::Upsert(heading("c5", 2, "Check")),
            Change::Upsert(described(
                calc("MA", "c7", "M_allow = 150 kip·ft", &["M_allow"], &[]),
                "Allowable moment",
            )),
            Change::Upsert(calc(
                "CHK",
                "d0",
                "@test M < M_allow",
                &[],
                &["M", "M_allow"],
            )),
            Change::Upsert(prose(
                "d1",
                "The largest moment along the plotted span, against the formula:",
            )),
            Change::Upsert(described(
                calc(
                    "RATIO",
                    "d2",
                    "ratio = M_max / M = ?",
                    &["ratio"],
                    &["M_max", "M"],
                ),
                "Plotted maximum over w L²/8",
            )),
        ],
        me,
        "add allowable-moment check",
    )
    .await?;
    Ok(s)
}

/// Tests: Cruncha's Rust toolchain for cells, `CRUNCHA_TEST_RUST_BASE` (CI's Windows job sets
/// it) or the app's own, unless `CRUNCHA_TEST_NO_RUST` is set. `None`: the test says so and
/// passes.
#[cfg(test)]
pub(crate) fn test_rust_base() -> Option<PathBuf> {
    if std::env::var_os("CRUNCHA_TEST_NO_RUST").is_some() {
        return None;
    }
    std::env::var_os("CRUNCHA_TEST_RUST_BASE")
        .map(PathBuf::from)
        .or_else(cruncha_kernel_rs::Toolchain::default_base)
        .filter(|b| cruncha_kernel_rs::env::ready(b).is_some())
}

/// Tests on Windows: the launcher a Rust cell's build starts through (ADR-0037). The app is its
/// own launcher (`cruncha-app --build-sandbox`); the test harness isn't, so the tests use
/// `cruncha-kernel-rs`'s `cruncha-build-sandbox`: `CRUNCHA_TEST_BUILD_LAUNCHER`, or the one
/// cargo built beside this test binary (`target/<profile>/`). Missing, the test fails saying
/// how to build it, never with a build error from inside the cell. `None` elsewhere.
#[cfg(test)]
pub(crate) fn test_build_launcher() -> Option<cruncha_kernel_py::sandbox::Launcher> {
    if !cfg!(windows) {
        return None;
    }
    let name = "cruncha-build-sandbox.exe";
    let found = std::env::var_os("CRUNCHA_TEST_BUILD_LAUNCHER").map(PathBuf::from).or_else(|| {
        let exe = std::env::current_exe().ok()?;
        // The test binary is somewhere under target/<profile>/ (`deps/`, or `build/<crate>/<hash>/out/`
        // with a separate build directory); cargo puts the launcher in target/<profile>/.
        exe.ancestors().skip(1).take(6).map(|d| d.join(name)).find(|p| p.is_file())
    });
    match found {
        Some(program) if program.is_file() => Some(cruncha_kernel_py::sandbox::Launcher { program, args: vec![] }),
        _ => panic!(
            "Rust cells on Windows build through the build sandbox's launcher, and {name} wasn't found beside the test binary: \
             build it first (`cargo build -p cruncha-kernel-rs --bin cruncha-build-sandbox`) or set CRUNCHA_TEST_BUILD_LAUNCHER"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sample_document_opens_with_history_and_a_tag() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None);
        let info = session.create_sample(&path).await.unwrap();
        assert_eq!(info.version, 5);
        assert_eq!(info.refs.len(), 1);
        assert_eq!(info.refs[0].name, "Rev A");
        assert!(info.retention.is_none());
        assert!(info.effective_retention.is_keep_everything());

        let latest = session.cells(None).await.unwrap();
        assert_eq!(latest.len(), 14);
        // The sample evaluates: M = 1.5 kip/ft × (26 ft)² / 8, and its check passes.
        let r = session.results(&At::default()).await.unwrap();
        assert!(r["M"].text.ends_with("126.75 kip·ft"), "{:?}", r["M"]);
        assert_eq!(r["CHK"].error, None, "{:?}", r["CHK"]);
        let at_v1 = At {
            version: Some(1),
            ref_name: None,
        };
        assert!(
            session.results(&at_v1).await.unwrap()["M"]
                .text
                .ends_with("86.4 kip·ft")
        );
        let rev_a = session.cells_at_ref("Rev A").await.unwrap();
        assert!(rev_a.iter().any(|c| c.source == "L = 24 ft"));
        let v1 = session.cells(Some(1)).await.unwrap();
        assert!(v1.iter().any(|c| c.source == "w = 1.2 kip/ft"));
        let h = session.history().await.unwrap();
        assert_eq!(h.len(), 6);
        assert_eq!(h[0].message, "add allowable-moment check");

        // Keep everything: closing doesn't prune; reopening works (the lock was released).
        assert!(session.close().await.is_none());
        let info = session.open(&path).await.unwrap();
        assert_eq!(info.version, 5);
        let m = latest.iter().find(|c| c.id == "M").unwrap();
        assert_eq!(m.attrs["description"], "Maximum bending moment, at midspan");
    }

    /// "Make multiplication and function calls explicit" (ADR-0035 §8, ADR-0042 §1): a document
    /// written for Hurmet's implied multiplication and calls without parentheses is rewritten as
    /// one commit, every value kept; `2h` is left with its error.
    #[tokio::test]
    async fn make_products_explicit_rewrites_a_document_in_one_commit() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None);
        session.create(&dir.path().join("old.cruncha")).await.unwrap();
        let cells = [
            calc("W", "a1", "w = 1.5 kip/ft", &[], &[]),
            calc("L", "a2", "L = 26 ft", &[], &[]),
            calc("M", "a3", "M = w L^2 / 8 = ?? kip·ft", &[], &[]),
            calc("R", "a4", "r = M / L 2 = ?? kip", &[], &[]),
            calc("H", "a5", "h = 2h = ?", &[], &[]),
            calc("T", "a6", "t = 0.5", &[], &[]),
            calc("S", "a7", "s = sin t 2 = ?", &[], &[]),
        ];
        let changes = cells.iter().map(|c| ChangeView::Upsert { cell: c.clone() }).collect();
        session.commit(changes, "Hurmet's spelling").await.unwrap();
        let before = session.info().await.unwrap().version;
        let r = session.results(&At::default()).await.unwrap();
        assert!(r["M"].error.as_deref().unwrap_or("").contains("no implied multiplication"), "{:?}", r["M"]);

        assert!(r["S"].error.as_deref().unwrap_or("").contains("A function call needs parentheses: write sin(t)"), "{:?}", r["S"]);

        let v = session.make_products_explicit().await.unwrap();
        assert_eq!(v.changed, 3);
        assert_eq!(v.left.len(), 1);
        assert_eq!(v.left[0].id, "H");
        let info = session.info().await.unwrap();
        assert_eq!(info.version, before + 1, "one commit");
        let h = session.history().await.unwrap();
        assert_eq!(h[0].message, "Make multiplication and function calls explicit (ADR-0035, ADR-0042): 3 calcs");
        let src = |id: &str, cells: &[Cell]| cells.iter().find(|c| c.id == id).unwrap().source.clone();
        let latest = session.cells(None).await.unwrap();
        assert_eq!(src("M", &latest), "M = w × L^2 / 8 = ?? kip·ft");
        // Hurmet's left-to-right reading kept: (M / L)·2.
        assert_eq!(src("R", &latest), "r = M / L × 2 = ?? kip");
        assert_eq!(src("H", &latest), "h = 2h = ?");
        // Hurmet's sin t 2 was sin(t)·2.
        assert_eq!(src("S", &latest), "s = sin(t) × 2 = ?");
        // M = 1.5 × 26² / 8 = 126.75 kip·ft; r = 126.75 / 26 × 2 = 9.75 kip.
        let r = session.results(&At::default()).await.unwrap();
        assert!(r["M"].text.ends_with("126.75 kip·ft"), "{:?}", r["M"]);
        assert!(r["R"].text.ends_with("9.75 kip"), "{:?}", r["R"]);
        // 2 × sin 0.5 = 2 × 0.479425538604203 = 0.958851077208406.
        assert!(r["S"].text.ends_with("0.958851077208406"), "{:?}", r["S"]);
        // Again: nothing left to rewrite, no commit.
        let v = session.make_products_explicit().await.unwrap();
        assert_eq!(v.changed, 0);
        assert!(v.commit.is_none());
        assert_eq!(session.info().await.unwrap().version, before + 1);
    }

    /// The real worker, when the Python environment is set up on this machine.
    fn python_base() -> Option<PathBuf> {
        let base = cruncha_kernel_py::env::test_base()?;
        cruncha_kernel_py::env::ready(&base, crate::python::LOCK).map(|_| base)
    }

    async fn wait_for(
        rx: &std::sync::mpsc::Receiver<ResultsEvent>,
        done: impl Fn(&ResultsEvent) -> bool,
    ) -> ResultsEvent {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        loop {
            while let Ok(ev) = rx.try_recv() {
                if done(&ev) {
                    return ev;
                }
            }
            assert!(std::time::Instant::now() < deadline, "no results in time");
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn rust_cells_read_calcs_and_calcs_read_them() {
        let Some(base) = test_rust_base() else {
            cruncha_kernel_py::env::test_skip("no Rust toolchain");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None).with_test_rust(base).await;
        let (tx, rx) = std::sync::mpsc::channel();
        session.on_results(move |ev| {
            let _ = tx.send(ev);
        });
        session.create(&dir.path().join("rust.cruncha")).await.unwrap();
        let mut r = Cell::new(CellKind::Rust, "a2", "let M = (w * L * L / 8.0).to(\"kip*ft\");\nprintln!(\"M = {M}\");");
        r.id = "R".into();
        session
            .commit(
                vec![
                    ChangeView::Upsert { cell: calc("L", "a0", "L = 24 ft", &[], &[]) },
                    ChangeView::Upsert { cell: calc("W", "a1", "w = 1.5 kip/ft", &[], &[]) },
                    ChangeView::Upsert { cell: r },
                    ChangeView::Upsert { cell: calc("C", "a3", "ratio = M / 100 'kip·ft' = ?", &[], &[]) },
                ],
                "rust",
            )
            .await
            .unwrap();
        let cells = session.cells(None).await.unwrap();
        let rc = cells.iter().find(|c| c.id == "R").unwrap();
        assert_eq!((rc.defines.clone(), rc.reads.clone()), (vec!["M".to_string()], vec!["L".to_string(), "w".to_string()]), "names from the scan");
        session.run_python(Some(vec!["R".into()])).await.unwrap();
        let ev = wait_for(&rx, |ev| {
            ev.results.get("R").and_then(|r| r.python.as_ref()).is_some_and(|p| matches!(p.state, crate::engine::PyState::Done | crate::engine::PyState::Error))
        })
        .await;
        let py = ev.results["R"].python.as_ref().unwrap();
        assert_eq!(py.state, crate::engine::PyState::Done, "{:?}", py.error);
        assert_eq!(py.stdout.trim(), "M = 108 kip·ft");
        assert!(ev.results["C"].text.contains("1.08"), "{:?}", ev.results["C"]);
        // Kept with the document like a Python run (ADR-0018).
        assert_eq!(session.flush_results().await.unwrap(), 1);
    }

    #[tokio::test]
    async fn plotly_figures_print_once_the_app_has_drawn_them() {
        use cruncha_report::{Block, Output};
        let Some(base) = python_base() else {
            cruncha_kernel_py::env::test_skip("no Python environment");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let worker = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../python"));
        let mut session = Session::new(None)
            .with_python(base, worker)
            .with_figure_cache(dir.path().join("figures"));
        let (tx, rx) = std::sync::mpsc::channel();
        session.on_results(move |ev| {
            let _ = tx.send(ev);
        });
        session.create(&dir.path().join("fig.cruncha")).await.unwrap();
        let mut c = Cell::new(CellKind::Python, "a0", "import plotly.graph_objects as go\ngo.Figure(go.Bar(x=[1, 2], y=[3, 4], name='load'))");
        c.id = "FIG".into();
        session.commit(vec![ChangeView::Upsert { cell: c }], "a figure").await.unwrap();
        session.run_python(Some(vec!["FIG".into()])).await.unwrap();
        let ev = wait_for(&rx, |ev| {
            ev.results.get("FIG").and_then(|r| r.python.as_ref()).is_some_and(|p| p.state == crate::engine::PyState::Done)
        })
        .await;
        let py = ev.results["FIG"].python.as_ref().unwrap();
        assert!(matches!(&py.outputs[0], crate::engine::OutputView::Figure { summary, .. } if summary.contains("load (bar, 2 points)")));

        let figure_of = |r: &cruncha_report::Report| {
            r.blocks.iter().find_map(|b| match b {
                Block::Code { outputs, .. } => outputs.iter().find_map(|o| match o {
                    Output::Figure { path, reason, .. } => Some((path.clone(), reason.clone())),
                    _ => None,
                }),
                _ => None,
            })
        };
        // Not drawn yet: the report says so rather than leaving it out.
        let (report, _) = session.report_at(&At::default()).await.unwrap();
        let (path, reason) = figure_of(&report).expect("a figure block");
        assert!(path.is_none() && reason.is_some());
        let jobs = session.figures_to_render(&At::default()).await.unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].mime, "application/vnd.plotly.v1+json");
        assert!(session.put_figure(&jobs[0].key, "<html/>").is_err());
        session.put_figure(&jobs[0].key, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"/>").unwrap();
        assert!(session.figures_to_render(&At::default()).await.unwrap().is_empty(), "drawn once");
        let (report, files) = session.report_at(&At::default()).await.unwrap();
        let (path, _) = figure_of(&report).unwrap();
        let path = path.expect("the drawn SVG");
        assert!(path.ends_with(".svg") && files.iter().any(|(p, _)| *p == path));
        cruncha_report::render(&report, files).expect("typesets");
        // The agent's view: the summary in the mirror, the ranges in explain.
        let r = crate::agents::result_view_for_tests(&ev.results["FIG"]);
        assert!(r.outputs[0].starts_with("figure (plotly): Figure; 1 trace: load (bar, 2 points)"), "{:?}", r.outputs);
        assert_eq!(r.figure_data, vec!["load (bar, 2 points): x 1 … 2; y 3 … 4".to_string()]);
    }

    #[tokio::test]
    async fn idle_background_workers_stop_and_results_come_back_from_the_store() {
        let Some(base) = python_base() else {
            cruncha_kernel_py::env::test_skip("no Python environment");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let worker = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../python"));
        let mut session = Session::new(None).with_python(base, worker);
        let (tx, rx) = std::sync::mpsc::channel();
        session.on_results(move |ev| {
            let _ = tx.send(ev);
        });
        let a = session.create_sample(&dir.path().join("a.cruncha")).await.unwrap().id;
        session.results(&At::default()).await.unwrap();
        let state = |r: &HashMap<String, CellResult>| r["PY"].python.as_ref().map(|p| p.state);
        wait_for(&rx, |ev| ev.doc_id == a && state(&ev.results) == Some(crate::engine::PyState::Done)).await;
        session.flush_results().await.unwrap();
        let python_of = |s: &Session, id: &str| s.docs.iter().find(|d| d.id == id).unwrap().python.clone();
        assert!(python_of(&session, &a).has_workers());

        // B opens and is active; A is in the background. Not idle long enough: nothing stops.
        let b = session.create(&dir.path().join("b.cruncha")).await.unwrap().id;
        assert!(session.sleep_idle_workers(std::time::Duration::from_secs(600)).await.is_empty());
        // Idle (a zero limit here): A's workers stop; the active tab is never touched.
        assert_eq!(session.sleep_idle_workers(std::time::Duration::ZERO).await, std::slice::from_ref(&a));
        assert!(!python_of(&session, &a).has_workers());
        session.activate(&b).await.unwrap();

        // Back on A: its Python results come from the stored results, nothing reruns.
        session.activate(&a).await.unwrap();
        let r = session.results(&At::default()).await.unwrap();
        let py = r["PY"].python.as_ref().unwrap();
        assert_eq!(py.state, crate::engine::PyState::Done, "{py:?}");
        assert!(py.stored.is_some(), "shown from the store: {py:?}");
        assert!(r["RATIO"].error.is_none(), "calcs still read the values: {:?}", r["RATIO"]);
        assert!(!python_of(&session, &a).has_workers(), "nothing had to run");
        session.close_all().await;
    }

    #[tokio::test]
    async fn stored_python_results_survive_reopening_and_show_in_history() {
        use cruncha_report::{Block, Status};
        let Some(base) = python_base() else {
            cruncha_kernel_py::env::test_skip("no Python environment");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let worker = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../python"));
        let mut session = Session::new(None).with_python(base.clone(), worker.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        session.on_results(move |ev| {
            let _ = tx.send(ev);
        });
        let info = session.create_sample(&path).await.unwrap();
        session.results(&At::default()).await.unwrap();
        let state = |r: &HashMap<String, CellResult>| r["PY"].python.as_ref().map(|p| p.state);
        let ev = wait_for(&rx, |ev| state(&ev.results) == Some(crate::engine::PyState::Done)).await;
        assert!(ev.results["PY"].python.as_ref().unwrap().stored.is_none(), "ran here");
        assert_eq!(session.flush_results().await.unwrap(), 1);
        assert!(session.info().await.unwrap().results_bytes > 0);
        let version = info.version;
        session.close().await;

        // Reopened: the cell's inputs are unchanged, so its stored run is used, nothing queued.
        let mut session = Session::new(None).with_python(base, worker);
        session.open(&path).await.unwrap();
        let r = session.results(&At::default()).await.unwrap();
        let py = r["PY"].python.as_ref().unwrap();
        assert_eq!(py.state, crate::engine::PyState::Done, "{py:?}");
        let from = py.stored.as_ref().expect("from stored results");
        assert!(!from.elsewhere);
        assert!(matches!(py.outputs.first(), Some(crate::engine::OutputView::Image { .. })));
        assert!(r["RATIO"].error.is_none(), "calcs read the stored values: {:?}", r["RATIO"]);
        // Once it's a past version, it shows them too, without running anything.
        session
            .commit(vec![ChangeView::Upsert { cell: prose("zz", "a note") }], "note")
            .await
            .unwrap();
        let past = session.results(&At { version: Some(version), ref_name: None }).await.unwrap();
        assert_eq!(past["PY"].python.as_ref().unwrap().state, crate::engine::PyState::Done);
        // …and its report prints them, from the store, with nothing run.
        let (report, files) = session.report_at(&At { version: Some(version), ref_name: None }).await.unwrap();
        assert_eq!(report.provenance.version, version);
        let code = report.blocks.iter().find_map(|b| match b {
            Block::Code { status, outputs, provenance, .. } => Some((status, outputs, provenance)),
            _ => None,
        });
        let (status, outputs, provenance) = code.expect("the Python cell is printed");
        assert_eq!(*status, Status::Ok);
        assert!(!outputs.is_empty() && !files.is_empty(), "its figure is printed");
        assert!(provenance.is_none(), "computed on this computer");

        // Cleared: the past version has nothing to show.
        let before = session.info().await.unwrap().results_bytes;
        let info = session.clear_results().await.unwrap();
        assert!(info.results_bytes < before / 2, "{} of {before} left", info.results_bytes);
        let past = session.results(&At { version: Some(version), ref_name: None }).await.unwrap();
        assert_eq!(past["PY"].python.as_ref().unwrap().state, crate::engine::PyState::Past);
        session.close().await;
    }

    #[tokio::test]
    async fn python_cells_run_in_the_background_and_feed_calcs() {
        let Some(base) = python_base() else {
            cruncha_kernel_py::env::test_skip("no Python environment");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let worker = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../python"));
        let mut session = Session::new(None).with_python(base, worker);
        let (tx, rx) = std::sync::mpsc::channel();
        session.on_results(move |ev| {
            let _ = tx.send(ev);
        });
        session
            .create_sample(&dir.path().join("beam.cruncha"))
            .await
            .unwrap();
        assert!(session.python_status_full().await.unwrap().has_python);

        // At first the Python cell is queued and the ratio waits for it.
        let r = session.results(&At::default()).await.unwrap();
        assert!(
            r["RATIO"].pending || r["RATIO"].error.is_none(),
            "{:?}",
            r["RATIO"]
        );
        let state = |ev: &ResultsEvent| ev.results["PY"].python.as_ref().map(|p| p.state);
        let ev = wait_for(&rx, |ev| {
            matches!(
                state(ev),
                Some(crate::engine::PyState::Done | crate::engine::PyState::Error)
            )
        })
        .await;
        let py = ev.results["PY"].python.as_ref().unwrap();
        assert_eq!(py.state, crate::engine::PyState::Done, "{py:?}");
        assert!(
            matches!(py.outputs.first(), Some(crate::engine::OutputView::Image { src, .. }) if src.starts_with("data:image/png;base64,"))
        );
        assert_eq!(ev.results["PY"].defines, ["x", "moment", "M_max"]);
        assert!(
            ev.results["RATIO"].text.ends_with("ratio = 1")
                || ev.results["RATIO"].text.ends_with(" 1"),
            "{:?}",
            ev.results["RATIO"]
        );
        let m_max = ev.results["PY"]
            .values
            .iter()
            .find(|v| v.name == "M_max")
            .unwrap();
        assert!(m_max.tex.contains("126.75"), "{m_max:?}");

        // Editing the span re-runs the (approved) Python cell on its own.
        let mut l = session
            .cells(None)
            .await
            .unwrap()
            .into_iter()
            .find(|c| c.id == "L")
            .unwrap();
        l.source = "L = 20 ft".into();
        session
            .commit(vec![ChangeView::Upsert { cell: l }], "span")
            .await
            .unwrap();
        let ev = wait_for(&rx, |ev| {
            ev.results["PY"]
                .values
                .iter()
                .any(|v| v.name == "M_max" && v.tex.contains("75") && !v.tex.contains("126.75"))
        })
        .await;
        assert!(
            ev.results["RATIO"].text.ends_with("1"),
            "{:?}",
            ev.results["RATIO"]
        );

        // An edited Python cell waits for Run; a syntax error is reported without running.
        let mut py = session
            .cells(None)
            .await
            .unwrap()
            .into_iter()
            .find(|c| c.id == "PY")
            .unwrap();
        py.source = "x = (".into();
        let out = session
            .commit(vec![ChangeView::Upsert { cell: py.clone() }], "oops")
            .await
            .unwrap();
        assert!(
            out.results["PY"]
                .error
                .as_deref()
                .unwrap()
                .contains("SyntaxError"),
            "{:?}",
            out.results["PY"]
        );
        py.source = "import time\ntime.sleep(30)\nx = 1".into();
        let out = session
            .commit(vec![ChangeView::Upsert { cell: py }], "slow")
            .await
            .unwrap();
        assert_eq!(
            out.results["PY"].python.as_ref().unwrap().state,
            crate::engine::PyState::Edited
        );
        // Run, then Stop.
        session.run_python(Some(vec!["PY".into()])).await.unwrap();
        wait_for(&rx, |ev| state(ev) == Some(crate::engine::PyState::Running)).await;
        session.stop_python().unwrap();
        wait_for(&rx, |ev| {
            state(ev) == Some(crate::engine::PyState::Interrupted)
        })
        .await;
        session.close().await;
    }

    #[tokio::test]
    async fn an_agent_proposes_a_template_bound_and_renamed() {
        use cruncha_mcp::Edit;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None);
        session.create_sample(&path).await.unwrap();
        let setup = vec![
            Edit::Insert { after: None, kind: "calc".into(), source: "ϕ = 0.9".into(), description: None },
            Edit::Insert { after: None, kind: "calc".into(), source: "V = 6 kips".into(), description: None },
        ];
        let p = session.propose("ai:claude", None, "setup", setup).await.unwrap();
        session.accept_proposal(&p.id, false).await.unwrap();
        let bolts = "structural.bolts.shearTension";
        let none = BTreeMap::new();

        let e = session.template_edits(bolts, &none, &none, None, None, None, None).await.unwrap_err();
        assert!(e.contains("already defines ϕ") && e.contains("\"ϕ\": \"ϕ2\""), "{e}");
        let bad: BTreeMap<String, String> = [("A_b".to_owned(), "V".to_owned())].into();
        assert!(session.template_edits(bolts, &bad, &none, None, None, None, None).await.unwrap_err().contains("isn't an input"));
        let bad: BTreeMap<String, String> = [("V_u".to_owned(), "nope".to_owned())].into();
        assert!(session.template_edits(bolts, &bad, &none, None, None, None, None).await.unwrap_err().contains("doesn't define nope"));

        let bind: BTreeMap<String, String> = [("V_u".to_owned(), "V".to_owned())].into();
        let rename: BTreeMap<String, String> = [("ϕ".to_owned(), "ϕ2".to_owned())].into();
        let (t, edits) = session.template_edits(bolts, &bind, &rename, None, None, None, None).await.unwrap();
        let sources: Vec<&str> = edits
            .iter()
            .rev()
            .map(|e| match e {
                Edit::Insert { source, .. } => source.as_str(),
                _ => unreachable!(),
            })
            .collect();
        assert!(!sources.iter().any(|s| s.starts_with("V_u =")), "V_u's definition is left out");
        assert!(sources.iter().any(|s| s.contains("f_rv = V / (A_b × n_s)")), "{sources:?}");
        assert!(sources.contains(&"ϕ2 = 0.75"), "{sources:?}");
        // The figure first, its V_u relabelled V as bound; then the prose, as Markdown, in order.
        assert!(sources[0].starts_with("![Bolt shear and tension") && sources[0].contains("alt=\"Figure: d\\_b, T\\_u, V\""), "{sources:?}");
        assert!(sources[1].starts_with("## "), "prose as Markdown, in order: {sources:?}");

        let msg = format!("Insert template {} {}: bolt check", t.summary.title, t.summary.version);
        let figures: Vec<String> = t.figure.iter().map(|f| f.asset.clone()).collect();
        let p = session.propose_with("ai:claude", None, &msg, edits, &figures).await.unwrap();
        session.accept_proposal(&p.id, false).await.unwrap();
        let cells = session.cells(None).await.unwrap();
        let r = session.results(&At::default()).await.unwrap();
        let f_rv = cells.iter().find(|c| c.defines.contains(&"f_rv".to_string())).unwrap();
        assert!(r[&f_rv.id].error.is_none(), "{:?}", r[&f_rv.id]);
        assert!(f_rv.reads.contains(&"V".to_string()));
        assert!(session.history().await.unwrap()[0].message.contains("Insert template Bolt shear and tension"));
    }

    #[tokio::test]
    async fn a_templates_figure_inserts_first_once_per_table_and_not_when_left_out() {
        use cruncha_mcp::Edit;
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("library");
        std::fs::create_dir_all(&user).unwrap();
        let nuts = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../templates/mechanical/tables/nuts/mechanical.tables.iso.hexNut.cruncha.md")).unwrap();
        // The table's own figure (last in its front matter) is replaced by the test's.
        let nuts = match nuts.find("\n# Drawn by") {
            Some(i) => format!("{}\n+++\n", &nuts[..i]),
            None => nuts,
        };
        let drawn = nuts
            .replace("cruncha-template = 1", "cruncha-template = 2")
            .replace("id = \"mechanical.tables.iso.hexNut\"", "id = \"user.nut\"")
            .replace(
                "[table]",
                "[figure]\nshapes = [\n  { poly = [[30, 20], [70, 20], [80, 50], [70, 80], [30, 80], [20, 50]] },\n  \
                 { dimension = [[20, 90], [80, 90]], label = \"s\" },\n]\n\n[table]",
            );
        std::fs::write(user.join("nut.cruncha.md"), drawn).unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None).with_library(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../templates")), user);
        session.create_sample(&path).await.unwrap();
        let none = BTreeMap::new();
        let insert = |edits: &[Edit]| -> Vec<String> {
            edits
                .iter()
                .rev()
                .map(|e| match e {
                    Edit::Insert { source, .. } => source.clone(),
                    _ => unreachable!(),
                })
                .collect()
        };
        let cols = ["s_max".to_owned()];
        let (t, edits) = session.template_edits("user.nut", &none, &none, None, Some("M8"), Some(&cols), None).await.unwrap();
        let fig = t.figure.clone().expect("the table's figure");
        assert_eq!(fig.labels, ["s"]);
        let sources = insert(&edits);
        assert_eq!(sources.len(), 3, "the figure, the line, the value: {sources:?}");
        assert!(sources[0].starts_with(&format!("![Hex nuts, style 1, ISO 4032 (DIN 934)](cruncha-asset:{})", fig.asset)), "{sources:?}");
        assert!(sources[0].contains("mime=image/svg+xml") && sources[0].contains("width=60%"), "{sources:?}");
        // Only the template's own figure: any other image is still refused.
        assert!(session.propose("ai:claude", None, "M8 nut", edits.clone()).await.unwrap_err().contains("can't add or replace images"));
        let p = session.propose_with("ai:claude", None, "M8 nut", edits, std::slice::from_ref(&fig.asset)).await.unwrap();
        session.accept_proposal(&p.id, false).await.unwrap();
        let cells = session.cells(None).await.unwrap();
        let image = cells.iter().find(|c| c.assets.contains(&fig.asset)).expect("the figure is in the document");
        assert!(image.source.contains("\"alt\":\"Figure: s\""), "{}", image.source);
        assert!(session.shows_asset(&fig.asset).await.unwrap());
        // The stored SVG is the print figure, byte for byte: the document keeps it as drawn.
        let svg = session.doc().unwrap().store.read_asset(&fig.asset).await.unwrap();
        assert!(svg.starts_with(b"<svg ") && String::from_utf8_lossy(&svg).contains("#ffffff"));

        // A second row of the same table: its figure is in the document already.
        let cols = ["m_max".to_owned()];
        let (_, edits) = session.template_edits("user.nut", &none, &none, None, Some("M10"), Some(&cols), Some("b")).await.unwrap();
        assert!(!insert(&edits)[0].starts_with("!["), "{:?}", insert(&edits));

        // "Insert the figure" unticked: none, even in a new document.
        let mut prefs = session.prefs().clone();
        prefs.leave_out_template_figures = true;
        session.set_prefs(prefs).unwrap();
        session.create_sample(&dir.path().join("other.cruncha")).await.unwrap();
        let (_, edits) = session.template_edits("user.nut", &none, &none, None, Some("M8"), Some(&cols), None).await.unwrap();
        assert!(insert(&edits).iter().all(|s| !s.starts_with("![")), "{:?}", insert(&edits));

        // The Templates tab's insert stores the figure with the template's own images.
        let mut prefs = session.prefs().clone();
        prefs.leave_out_template_figures = false;
        session.set_prefs(prefs).unwrap();
        assert_eq!(session.store_template_assets("user:nut.cruncha.md").await.unwrap(), 1);
        assert!(session.doc().unwrap().store.read_asset(&fig.asset).await.is_ok());

        // Inserted with a suffix or a clash's rename, the figure names what the document defines.
        let renames: BTreeMap<String, String> = [("s".to_owned(), "s_nut".to_owned())].into();
        let renamed = session.template_figure_cell("user:nut.cruncha.md", &renames).await.unwrap();
        assert_ne!(renamed.asset, fig.asset);
        assert!(renamed.cell.source.contains("\"alt\":\"Figure: s_nut\""), "{}", renamed.cell.source);
        let svg = String::from_utf8(session.doc().unwrap().store.read_asset(&renamed.asset).await.unwrap()).unwrap();
        assert!(svg.contains(">s</tspan><tspan") && svg.contains(">nut</tspan>"), "drawn as s with the subscript nut: {svg}");
    }

    #[tokio::test]
    async fn an_agent_inserts_a_row_of_a_table_template() {
        use cruncha_mcp::Edit;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None);
        session.create_sample(&path).await.unwrap();
        let nuts = "mechanical.tables.iso.hexNut";
        let none = BTreeMap::new();
        let e = session.template_edits(nuts, &none, &none, None, None, None, None).await.unwrap_err();
        assert!(e.contains("is a table: give the row") && e.contains("M1.6"), "{e}");
        let bolts = "structural.bolts.shearTension";
        assert!(session.template_edits(bolts, &none, &none, None, Some("M8"), None, None).await.unwrap_err().contains("takes no row"));
        assert!(session.template_edits(nuts, &none, &none, None, Some("M7"), None, None).await.unwrap_err().contains("has no size \"M7\""));

        let cols = ["s_max".to_owned(), "m_max".to_owned()];
        let (t, edits) = session.template_edits(nuts, &none, &none, None, Some("M8"), Some(&cols), None).await.unwrap();
        assert_eq!(t.row.as_deref(), Some("M8"));
        let sources: Vec<String> = edits
            .iter()
            .rev()
            .map(|e| match e {
                Edit::Insert { source, .. } => source.clone(),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(sources.len(), 4, "the table's figure, its line, two values: {sources:?}");
        assert!(sources[0].starts_with("![Hex nuts, style 1"), "{sources:?}");
        assert!(sources[1].starts_with("Hex nut, style 1 M8 · "), "{sources:?}");
        assert_eq!(sources[2..], ["s_max = 13 mm", "m_max = 6.8 mm"]);
        let figures: Vec<String> = t.figure.iter().map(|f| f.asset.clone()).collect();
        let p = session.propose_with("ai:claude", None, "M8 nut", edits, &figures).await.unwrap();
        session.accept_proposal(&p.id, false).await.unwrap();
        let cells = session.cells(None).await.unwrap();
        let r = session.results(&At::default()).await.unwrap();
        let s = cells.iter().find(|c| c.defines.contains(&"s_max".to_string())).unwrap();
        assert!(r[&s.id].error.is_none() && r[&s.id].text.contains("13"), "{:?}", r[&s.id]);
    }

    /// ADR-0043: a constant is inserted as a calc (never a built-in name), through the
    /// template path, so a name the document already has is refused until it is renamed.
    #[tokio::test]
    async fn an_agent_inserts_constants_as_calcs() {
        use cruncha_mcp::Edit;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None);
        session.create_sample(&path).await.unwrap();
        let set = "constants.codata2022";
        let none = BTreeMap::new();
        let listed = session.templates().into_iter().find(|t| t.id == set).expect("the built-in set");
        assert!(listed.is_constants && !listed.is_table);
        let e = session.template_edits(set, &none, &none, None, None, None, None).await.unwrap_err();
        assert!(e.contains("is a set of constants: give the constants") && e.contains("Boltzmann constant"), "{e}");
        let bolts = "structural.bolts.shearTension";
        let names = ["standard acceleration of gravity".to_owned(), "k_B".to_owned()];
        assert!(
            session.template_edits_with(bolts, &none, &none, None, None, None, None, Some(&names), None).await.unwrap_err().contains("takes no constants")
        );
        let e = session.template_edits_with(set, &none, &none, None, Some("M8"), None, None, Some(&names), None).await.unwrap_err();
        assert!(e.contains("takes no row"), "{e}");
        let e = session.template_edits_with(set, &none, &none, None, None, None, None, Some(&["phlogiston".to_owned()]), None).await.unwrap_err();
        assert!(e.contains("has no constant \"phlogiston\""), "{e}");

        let (t, edits) = session.template_edits_with(set, &none, &none, None, None, None, None, Some(&names), None).await.unwrap();
        assert_eq!(t.row.as_deref(), Some("standard acceleration of gravity; Boltzmann constant"));
        let inserted: Vec<(String, Option<String>)> = edits
            .iter()
            .rev()
            .map(|e| match e {
                Edit::Insert { source, description, .. } => (source.clone(), description.clone()),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(inserted.len(), 2, "{inserted:?}");
        assert_eq!(inserted[0].0, "g_n = 9.80665 m/s²");
        assert_eq!(inserted[0].1.as_deref(), Some("Standard acceleration of gravity · CODATA 2022 · exact"));
        assert_eq!(inserted[1].0, "k_B = 1.380649e-23 J/K");
        let p = session.propose("ai:claude", None, "g and k", edits).await.unwrap();
        session.accept_proposal(&p.id, false).await.unwrap();
        let cells = session.cells(None).await.unwrap();
        let r = session.results(&At::default()).await.unwrap();
        let g = cells.iter().find(|c| c.defines.contains(&"g_n".to_string())).unwrap();
        assert!(r[&g.id].error.is_none() && r[&g.id].text.contains("9.80665"), "{:?}", r[&g.id]);

        // A second insert of the same constant clashes with the first until it is renamed.
        let again = ["g_n".to_owned()];
        let e = session.template_edits_with(set, &none, &none, None, None, None, None, Some(&again), None).await.unwrap_err();
        assert!(e.contains("g_n"), "{e}");
        let rename: BTreeMap<String, String> = [("g_n".to_owned(), "g_std".to_owned())].into();
        let (_, edits) = session.template_edits_with(set, &none, &rename, None, None, None, None, Some(&again), None).await.unwrap();
        assert!(matches!(&edits[0], Edit::Insert { source, .. } if source == "g_std = 9.80665 m/s²"), "{edits:?}");
    }

    #[tokio::test]
    async fn one_suffix_renames_every_name_of_a_second_insert() {
        use cruncha_mcp::Edit;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None);
        session.create_sample(&path).await.unwrap();
        let springs = "mechanical.tables.en16983.seriesA";
        let row = session.template_by_id(springs).unwrap().table.unwrap().rows[0][0].clone();
        let none = BTreeMap::new();
        let insert = |edits: &Vec<Edit>| edits.clone();
        let figure = |t: &crate::library::TemplateDetail| -> Vec<String> { t.figure.iter().map(|f| f.asset.clone()).collect() };
        let (t, first) = session.template_edits(springs, &none, &none, None, Some(&row), None, None).await.unwrap();
        let p = session.propose_with("ai:claude", None, "first", insert(&first), &figure(&t)).await.unwrap();
        session.accept_proposal(&p.id, false).await.unwrap();
        // The same row again clashes on every name (h_0, K_1, t′…): one suffix renames them all.
        assert!(session.template_edits(springs, &none, &none, None, Some(&row), None, None).await.unwrap_err().contains("already defines"));
        let t = session.template_row(&session.template_by_id(springs).unwrap().summary.key, &row, None).unwrap();
        let views: Vec<SourceView> = t.cells.iter().filter(|c| c.kind == "calc").map(|c| SourceView { kind: c.kind.clone(), source: c.source.clone() }).collect();
        let names = session.suffix_names(&views, "b2").await.unwrap();
        assert_eq!(names["h₀"], "h_(0,b2)");
        assert_eq!(names["D_e"], "D_(e,b2)");
        assert_eq!(names["σ_(II,III)"], "σ_(II,III,b2)");
        let (t, second) = session.template_edits(springs, &none, &names, None, Some(&row), None, None).await.unwrap();
        let p = session.propose_with("ai:claude", None, "second", second, &figure(&t)).await.unwrap();
        session.accept_proposal(&p.id, false).await.unwrap();
        let cells = session.cells(None).await.unwrap();
        let r = session.results(&At::default()).await.unwrap();
        for name in ["h₀", "h_(0,b2)", "K_(1,b2)", "ratio_(Dt,b2)"] {
            let c = cells.iter().find(|c| c.defines.contains(&name.to_string())).unwrap_or_else(|| panic!("{name} not defined"));
            assert!(r[&c.id].error.is_none(), "{name}: {:?}", r[&c.id]);
        }
        assert!(session.suffix_names(&views, "a b").await.unwrap_err().contains("letters and digits"));
        // An agent gives the suffix to propose_template directly.
        let (t, third) = session.template_edits(springs, &none, &none, None, Some(&row), None, Some("b3")).await.unwrap();
        let p = session.propose_with("ai:claude", None, "third", third, &figure(&t)).await.unwrap();
        session.accept_proposal(&p.id, false).await.unwrap();
        assert!(session.cells(None).await.unwrap().iter().any(|c| c.defines.contains(&"h_(0,b3)".to_string())));
    }

    #[tokio::test]
    async fn every_built_in_template_inserts_into_a_new_document_and_evaluates() {
        // The owner's report (2026-11-26): the app froze after inserting the bolt template
        // into a new document. Each built-in template, inserted alone into a new document,
        // must commit and evaluate promptly.
        use std::time::{Duration, Instant};
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None);
        let none = BTreeMap::new();
        let ids: Vec<String> = session.templates().into_iter().filter(|t| !t.is_table && !t.is_constants && t.error.is_none()).map(|t| t.id).collect();
        for (k, id) in ids.iter().enumerate() {
            if !(id.starts_with("structural.") || id == "mechanical.columns.eulerJohnson") {
                continue;
            }
            session.create(&dir.path().join(format!("t{k}.cruncha"))).await.unwrap();
            let start = Instant::now();
            let (t, edits) = tokio::time::timeout(Duration::from_secs(20), session.template_edits(id, &none, &none, None, None, None, None))
                .await
                .unwrap_or_else(|_| panic!("{id}: template_edits hung"))
                .unwrap();
            // Its figure goes in first, as the agents' propose_template sends it (ADR-0049 §4).
            let figures: Vec<String> = t.figure.iter().map(|f| f.asset.clone()).collect();
            let p = session.propose_with("ai:claude", None, id, edits, &figures).await.unwrap();
            tokio::time::timeout(Duration::from_secs(20), session.accept_proposal(&p.id, false))
                .await
                .unwrap_or_else(|_| panic!("{id}: accept hung"))
                .unwrap();
            tokio::time::timeout(Duration::from_secs(20), session.results(&At::default()))
                .await
                .unwrap_or_else(|_| panic!("{id}: evaluation hung"))
                .unwrap();
            let took = start.elapsed();
            eprintln!("{id}: {took:?}");
            assert!(took < Duration::from_secs(10), "{id} took {took:?}");
        }
    }

    #[tokio::test]
    async fn agent_proposals_preview_accept_reject_and_go_stale() {
        use cruncha_mcp::Edit;
        use cruncha_store::{ProposalStatus, Provenance};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None);
        session.create_sample(&path).await.unwrap();
        let v0 = session.info().await.unwrap().version;
        let m_before = session.results(&At::default()).await.unwrap()["M"].text.clone();

        // A proposal changes nothing, but shows what would change.
        let p = session
            .propose(
                "ai:claude",
                Some(v0),
                "Use a 20 ft span",
                vec![
                    Edit::Modify { id: "L".into(), source: Some("L = 20 ft".into()), description: None },
                    Edit::Insert {
                        after: Some("M".into()),
                        kind: "calc".into(),
                        source: "M_half = M / 2 = ?? kip·ft".into(),
                        description: Some("Half the moment".into()),
                    },
                ],
            )
            .await
            .unwrap();
        assert_eq!(session.info().await.unwrap().version, v0, "proposing commits nothing");
        assert_eq!(p.status, ProposalStatus::Open);
        assert!(!p.stale);
        let m = p.effects.iter().find(|e| e.id == "M").expect("M changes");
        assert_eq!(m.before.as_ref().unwrap().text, m_before);
        assert_ne!(m.after.as_ref().unwrap().text, m_before);
        let new_id = p.changes[1].id.clone();
        let half = p.effects.iter().find(|e| e.id == new_id).expect("the new cell's result");
        assert!(half.before.is_none());
        assert!(half.after.as_ref().unwrap().error.is_none(), "{:?}", half.after);
        // The document's own results are untouched by the preview.
        assert_eq!(session.results(&At::default()).await.unwrap()["M"].text, m_before);

        // Accepting is one commit by the user, carrying the agent as provenance.
        let view = session.accept_proposal(&p.id, false).await.unwrap();
        assert_eq!(view.info.version, v0 + 1);
        assert_ne!(view.results["M"].text, m_before);
        let cells = session.cells(None).await.unwrap();
        let l = cells.iter().find(|c| c.id == "L").unwrap();
        assert_eq!(l.source, "L = 20 ft");
        assert!(matches!(&l.provenance, Provenance::AiAccepted { session, .. } if session == "claude"));
        let new = cells.iter().find(|c| c.id == new_id).unwrap();
        assert_eq!(new.defines, vec!["M_half".to_string()], "names computed on accept");
        assert_eq!(new.attrs["description"], "Half the moment");
        let m_pos = cells.iter().position(|c| c.id == "M").unwrap();
        assert_eq!(cells[m_pos + 1].id, new_id, "inserted right after M");
        let h = session.history().await.unwrap();
        assert!(h[0].message.starts_with("accept proposal: Use a 20 ft span"), "{:?}", h[0]);

        // Duplicate names are refused at propose time.
        let dup = session
            .propose("ai:claude", None, "dup", vec![Edit::Insert {
                after: None,
                kind: "calc".into(),
                source: "L = 30 ft".into(),
                description: None,
            }])
            .await
            .unwrap_err();
        assert!(dup.contains("would break"), "{dup}");
        // A cell changed after the version the agent read is refused.
        let old = session
            .propose("ai:claude", Some(v0), "old", vec![Edit::Delete { id: "L".into() }])
            .await
            .unwrap_err();
        assert!(old.contains("call read_doc again"), "{old}");

        // A proposal goes stale when its cell is edited, and needs force.
        let v1 = session.info().await.unwrap().version;
        let p2 = session
            .propose("ai:claude", Some(v1), "span 22", vec![Edit::Modify {
                id: "L".into(),
                source: Some("L = 22 ft".into()),
                description: None,
            }])
            .await
            .unwrap();
        let mut l = session.cells(None).await.unwrap().into_iter().find(|c| c.id == "L").unwrap();
        l.source = "L = 21 ft".into();
        session.commit(vec![ChangeView::Upsert { cell: l }], "edit").await.unwrap();
        let list = session.proposals().await.unwrap();
        assert!(list.iter().find(|x| x.id == p2.id).unwrap().stale);
        assert!(session.accept_proposal(&p2.id, false).await.unwrap_err().contains("changed since"));
        // Rejecting records the note; withdrawing someone else's is refused.
        assert!(session.withdraw_proposal("ai:other", &p2.id).await.is_err());
        let r = session.reject_proposal(&p2.id, "keep 21 ft").await.unwrap();
        assert_eq!(r.status, ProposalStatus::Rejected);
        assert_eq!(r.decision_note.as_deref(), Some("keep 21 ft"));
        assert!(r.effects.is_empty());
    }

    #[tokio::test]
    async fn numbers_show_as_the_document_says_else_as_the_app_says() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None);
        session.create(&dir.path().join("n.cruncha")).await.unwrap();
        let mut c = Cell::new(CellKind::Calc, "a0", "A = 1234.5678 * 2 = ??");
        c.id = "A".into();
        let v1 = session.commit(vec![ChangeView::Upsert { cell: c }], "a").await.unwrap().info.version;
        let text = |r: &HashMap<String, CellResult>| r["A"].text.clone();
        assert!(text(&session.results(&At::default()).await.unwrap()).contains("2,469.1356"), "{}", text(&session.results(&At::default()).await.unwrap()));

        // The app's setting: two places, European separators.
        let mut prefs = session.prefs().clone();
        prefs.numbers = crate::engine::NumberFormat { separators: "1.000.000,".into(), format: "f2".into() };
        session.set_prefs(prefs).unwrap();
        let r = session.results(&At::default()).await.unwrap();
        assert!(text(&r).contains("2.469,14"), "{}", text(&r));
        assert!(r["A"].tex.contains("1{.}234{,}5678") || r["A"].tex.contains("1.234,5678") || r["A"].tex.contains("234{,}5678"), "inputs echo the separators too: {}", r["A"].tex);

        // The document's own setting wins: four places, its separators kept from the app.
        let mut d = session.document_settings().await.unwrap();
        d.numbers.format = Some("f4".into());
        session.set_document_settings(d.clone()).await.unwrap();
        assert!(text(&session.results(&At::default()).await.unwrap()).contains("2.469,1356"), "{}", text(&session.results(&At::default()).await.unwrap()));
        assert_eq!(session.document_settings().await.unwrap().numbers, d.numbers);
        // A version from before it shows the app's setting; nonsense is refused.
        let past = session.results(&At { version: Some(v1), ref_name: None }).await.unwrap();
        assert!(text(&past).contains("2.469,14"), "{}", text(&past));
        d.numbers.separators = Some("1;000;000:".into());
        assert!(session.set_document_settings(d).await.unwrap_err().contains("separator"));
        // Back to the app's: no `numbers` left in the meta cell.
        let mut d = session.document_settings().await.unwrap();
        d.numbers = DocumentNumbers::default();
        session.set_document_settings(d).await.unwrap();
        let meta = session.cells(None).await.unwrap().into_iter().find(|c| c.kind == CellKind::Meta).unwrap();
        assert!(meta.attrs.get("numbers").is_none());
        assert!(text(&session.results(&At::default()).await.unwrap()).contains("2.469,14"));
    }

    #[tokio::test]
    async fn document_settings_live_in_the_meta_cell() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None);
        session.create_sample(&dir.path().join("d.cruncha")).await.unwrap();
        let mut d = session.document_settings().await.unwrap();
        assert_eq!(d.text_sizes, None);
        let v0 = session.info().await.unwrap().version;
        // Unchanged settings commit nothing.
        session.set_document_settings(d.clone()).await.unwrap();
        assert_eq!(session.info().await.unwrap().version, v0);
        d.text_sizes = Some(TextSizes { text: 17.0, calc: 16.0, code: 12.0 });
        d.report.title.project = "Bridge".into();
        session.set_document_settings(d.clone()).await.unwrap();
        assert_eq!(session.info().await.unwrap().version, v0 + 1, "one commit for both");
        assert_eq!(session.document_settings().await.unwrap(), d);
        d.text_sizes = None;
        session.set_document_settings(d.clone()).await.unwrap();
        assert_eq!(session.document_settings().await.unwrap().text_sizes, None);
        assert_eq!(session.report_settings().await.unwrap().title.project, "Bridge");
    }

    #[tokio::test]
    async fn the_sample_document_as_a_report() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None);
        session.create_sample(&path).await.unwrap();
        let mut settings = session.report_settings().await.unwrap();
        assert_eq!(settings, ReportSettings::default());
        settings.title.project = "Riverside".into();
        settings.title.checked_by = "C. Checker".into();
        let before = session.info().await.unwrap().version;
        session.set_report_settings(settings.clone()).await.unwrap();
        assert_eq!(session.info().await.unwrap().version, before + 1);
        assert_eq!(session.report_settings().await.unwrap(), settings);

        let (report, files) = session.report_at(&At::default()).await.unwrap();
        assert_eq!(report.title.project, "Riverside");
        assert!(!report.revisions.is_empty(), "the sample's snapshots are revisions");
        use cruncha_report::{Block, Status};
        let calcs: Vec<_> = report
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Calc { math, status, check, .. } => Some((math, status, check)),
                _ => None,
            })
            .collect();
        for b in &report.blocks {
            if let Block::Calc { id, math, text, status, .. } = b {
                assert!(!math.is_empty(), "calc {id} has no Typst math: {text} ({status:?})");
            }
        }
        assert!(calcs.iter().any(|(_, s, c)| **c && **s == Status::Pass), "the check passes");
        // Without Python set up, the Python cell (and the calc that reads it) aren't calculated.
        assert!(report.blocks.iter().any(|b| matches!(b,
            Block::Code { status: Status::NotCalculated { .. }, .. })));
        assert!(!report.blocks.iter().any(|b| matches!(b, Block::Other { .. })), "the meta cell isn't printed");
        assert_eq!(report.provenance.content_hash.len(), 64);

        let pdf = cruncha_report::render(&report, files).unwrap();
        assert!(pdf.pages >= 2);
        assert!(pdf.pdf.starts_with(b"%PDF"));
        // A stored result from another computer prints with where it came from.
        let mut stored = report.clone();
        for b in &mut stored.blocks {
            if let Block::Code { provenance, .. } = b {
                *provenance = Some("Computed on office-mac, 2026-11-01; not run on this computer (stored result)".into());
            }
        }
        let a = cruncha_report::render(&stored, Vec::new()).unwrap();
        assert!(a.pdf.len() > pdf.pdf.len() / 2);

        // A past version prints its own title block, and only the snapshots up to it.
        session.snapshot("Rev Q", "").await.unwrap();
        let (old, _) = session.report_at(&At { version: Some(before), ref_name: None }).await.unwrap();
        assert_eq!(old.provenance.version, before);
        assert_eq!(old.title.project, "", "the title block as it was");
        assert!(!old.revisions.iter().any(|r| r.label == "Rev Q"), "Rev Q came later");
        let (rev, _) = session.report_at(&At { version: None, ref_name: Some("Rev Q".into()) }).await.unwrap();
        assert_eq!(rev.title.project, "Riverside");
        assert_eq!(rev.provenance.snapshot.as_deref(), Some("Rev Q"));
        let again = cruncha_report::render(&old, Vec::new()).unwrap();
        assert_eq!(again.pdf, cruncha_report::render(&old, Vec::new()).unwrap().pdf, "same version, same PDF");
    }

    #[tokio::test]
    async fn snapshots_and_restoring_them() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None);
        session.create_sample(&path).await.unwrap();
        let info = session
            .snapshot("  Checked  ", "hand check agrees")
            .await
            .unwrap();
        let r = info.refs.iter().find(|r| r.name == "Checked").unwrap();
        assert_eq!(r.version, 5);
        assert_eq!(r.message, "hand check agrees");
        let dup = session.snapshot("Checked", "").await.unwrap_err();
        assert!(dup.contains("already a snapshot"), "{dup}");
        assert!(session.snapshot(" ", "").await.is_err());

        // Back to Rev A (span 24 ft): a new version, evaluated, and M is as it was then.
        let out = session
            .restore(&At {
                version: None,
                ref_name: Some("Rev A".into()),
            })
            .await
            .unwrap();
        assert_eq!(out.info.version, 6);
        assert!(
            out.results["M"].text.ends_with("108 kip·ft"),
            "{:?}",
            out.results["M"]
        );
        assert!(
            !out.results.contains_key("CHK"),
            "the check came after Rev A"
        );
        let h = session.history().await.unwrap();
        assert_eq!(h[0].message, "restore to “Rev A”");
        // And forward again to the snapshot.
        let out = session
            .restore(&At {
                version: None,
                ref_name: Some("Checked".into()),
            })
            .await
            .unwrap();
        assert!(out.results["M"].text.ends_with("126.75 kip·ft"));
        assert_eq!(out.results["M"].values[0].name, "M");
    }

    #[tokio::test]
    async fn editor_changes_commit_as_one_version_each() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new.cruncha");
        let mut session = Session::new(None);
        let info = session.create(&path).await.unwrap();
        assert_eq!(info.version, 0);
        assert!(session.cells(None).await.unwrap().is_empty());

        let mut c = calc("C1", "a1", "x = 2 m", &[], &[]);
        let p = prose("a0", "Intro");
        let out = session
            .commit(
                vec![
                    ChangeView::Upsert { cell: p.clone() },
                    ChangeView::Upsert { cell: c.clone() },
                ],
                "add intro and x",
            )
            .await
            .unwrap();
        assert_eq!(out.info.version, 1);
        assert_eq!(out.results["C1"].error, None);
        assert!(out.results["C1"].text.contains("2"), "{:?}", out.results);
        // The stored names come from the evaluator, not from the editor.
        let stored = session.cells(None).await.unwrap();
        let c1 = stored.iter().find(|c| c.id == "C1").unwrap();
        assert_eq!(c1.defines, ["x"]);

        c.source = "x = 3 m".into();
        let out = session
            .commit(vec![ChangeView::Upsert { cell: c }], "")
            .await
            .unwrap();
        assert_eq!(out.info.version, 2);
        assert!(out.results["C1"].text.contains("3"), "{:?}", out.results);
        let h = session.history().await.unwrap();
        assert_eq!(h[0].message, "edit");
        assert!(h[0].actor.starts_with("user:"));

        let out = session
            .commit(vec![ChangeView::Delete { id: p.id }], "delete intro")
            .await
            .unwrap();
        assert_eq!(out.info.version, 3);
        assert_eq!(session.cells(None).await.unwrap().len(), 1);
        // An empty change set commits nothing.
        assert_eq!(
            session.commit(vec![], "noop").await.unwrap().info.version,
            3
        );
        // Results of an earlier version.
        let at = At {
            version: Some(1),
            ref_name: None,
        };
        assert_eq!(session.results(&at).await.unwrap()["C1"].error, None);

        // The edited session prunes on close only if a policy says so: keep everything here.
        assert!(session.close().await.is_none());
    }

    #[tokio::test]
    async fn an_image_cell_lists_the_assets_its_content_uses() {
        // ADR-0031: the stored `assets` come from the block, never from the editor.
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None);
        session.create(&dir.path().join("img.cruncha")).await.unwrap();
        let h = session.doc().unwrap().store.put_asset(b"\x89PNG stand-in").await.unwrap();
        let elsewhere = cruncha_store::asset_hash(b"in another document");
        let image = |id: &str, key: &str, asset: &str| {
            let mut c = prose(key, "");
            c.id = id.into();
            c.source = cruncha_prose::to_json(&cruncha_prose::Block::Image(Box::new(cruncha_prose::Image {
                asset: asset.into(),
                caption: "Von Mises stress".into(),
                ..Default::default()
            })));
            c.assets = vec!["what the editor sent".into()];
            c
        };
        let mut text = prose("a2", "no images here");
        text.assets = vec![h.clone()];
        session
            .commit(
                vec![
                    ChangeView::Upsert { cell: image("I", "a0", &h) },
                    // Pasted from another document: its asset isn't here, so it isn't listed.
                    ChangeView::Upsert { cell: image("J", "a1", &elsewhere) },
                    ChangeView::Upsert { cell: text },
                ],
                "images",
            )
            .await
            .unwrap();
        let stored = session.cells(None).await.unwrap();
        let assets = |id: &str| stored.iter().find(|c| c.id == id).unwrap().assets.clone();
        assert_eq!(assets("I"), [h]);
        assert!(assets("J").is_empty());
        assert!(stored.iter().find(|c| c.order_key == "a2").unwrap().assets.is_empty());
    }

    #[tokio::test]
    async fn a_pasted_image_whose_file_no_open_document_has_says_so() {
        // ADR-0032 UI-11: the block shows a missing image; the save tells the user why.
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None);
        session.create(&dir.path().join("img.cruncha")).await.unwrap();
        let here = session.doc().unwrap().store.put_asset(b"\x89PNG here").await.unwrap();
        let image = |key: &str, asset: &str| {
            let mut c = prose(key, "");
            c.source = cruncha_prose::to_json(&cruncha_prose::Block::Image(Box::new(cruncha_prose::Image { asset: asset.into(), ..Default::default() })));
            c
        };
        let ok = session.commit(vec![ChangeView::Upsert { cell: image("a0", &here) }, ChangeView::Upsert { cell: prose("a1", "text") }], "fine").await.unwrap();
        assert!(ok.notes.is_empty(), "{:?}", ok.notes);
        let gone = cruncha_store::asset_hash(b"in a document closed since the copy");
        let v = session.commit(vec![ChangeView::Upsert { cell: image("a2", &gone) }], "paste").await.unwrap();
        assert_eq!(v.notes.len(), 1, "{:?}", v.notes);
        assert!(v.notes[0].contains("Open the document it came from"), "{}", v.notes[0]);
        session.close_all().await;
    }

    #[tokio::test]
    async fn a_template_or_accepted_cell_changed_by_hand_is_the_users() {
        // ADR-0032 UI-10: provenance is who produced or last approved the content.
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None);
        session.create(&dir.path().join("prov.cruncha")).await.unwrap();
        let mut t = calc("T", "a0", "d = 20 mm", &[], &[]);
        t.provenance = Provenance::Imported { source: "template:structural.bolts@1.2".into() };
        let mut a = calc("A", "a1", "n = 4", &[], &[]);
        a.provenance = Provenance::AiAccepted { session: "claude".into(), by: "user:x".into() };
        let mut m = calc("M", "a2", "k = 1", &[], &[]);
        m.provenance = Provenance::Imported { source: "document:X@v3".into() };
        session
            .commit(vec![ChangeView::Upsert { cell: t.clone() }, ChangeView::Upsert { cell: a.clone() }, ChangeView::Upsert { cell: m.clone() }], "insert")
            .await
            .unwrap();
        let stored = session.cells(None).await.unwrap();
        let prov = |cells: &[Cell], id: &str| cells.iter().find(|c| c.id == id).unwrap().provenance.clone();
        assert_eq!(prov(&stored, "T"), t.provenance, "a new cell keeps where it came from");
        // The editor sends the cells back with the provenance they had: T and A with new
        // sources, M only moved and described.
        t.source = "d = 24 mm".into();
        a.source = "n = 6".into();
        m.order_key = "a05".into();
        m.attrs = serde_json::json!({ "description": "the factor" });
        session
            .commit(vec![ChangeView::Upsert { cell: t.clone() }, ChangeView::Upsert { cell: a.clone() }, ChangeView::Upsert { cell: m.clone() }], "edit 3 cells")
            .await
            .unwrap();
        let stored = session.cells(None).await.unwrap();
        assert_eq!(prov(&stored, "T"), Provenance::Human);
        assert_eq!(prov(&stored, "A"), Provenance::Human);
        assert_eq!(prov(&stored, "M"), m.provenance, "a move or a description isn't new content");
        session.close_all().await;
    }

    #[tokio::test]
    async fn a_closed_documents_scratch_folder_is_removed() {
        // ADR-0032 PLAT-5: one folder per document, gone when it closes.
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None);
        session.create(&dir.path().join("a.cruncha")).await.unwrap();
        let scratch = session.doc().unwrap().python.scratch_dir();
        std::fs::create_dir_all(scratch.join("matplotlib")).unwrap(); // what the worker's start does
        session.create(&dir.path().join("b.cruncha")).await.unwrap();
        let other = session.doc().unwrap().python.scratch_dir();
        assert_ne!(scratch, other, "two documents share a scratch folder");
        session.close_all().await;
        assert!(!scratch.exists(), "{} is still there", scratch.display());
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    fn stored(o: &ImportOutcome) -> &ImageView {
        match o {
            ImportOutcome::Stored { image } => image,
            other => panic!("not stored: {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_snippet_carries_its_images_into_another_document() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None)
            .with_image_cache(dir.path().join("cache"))
            .with_library(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../templates")), dir.path().join("library"));
        session.create(&dir.path().join("a.cruncha")).await.unwrap();
        let out = session.import_images(vec![("fbd.png".into(), png(64, 32))], None).await.unwrap();
        let img = stored(&out[0]).clone();
        let source = cruncha_prose::to_json(&cruncha_prose::Block::Image(Box::new(cruncha_prose::Image {
            asset: img.asset.clone(),
            mime: img.mime.clone(),
            px: img.px,
            caption: "Free body".into(),
            ..Default::default()
        })));
        let cells = vec![crate::library::CellView { kind: "prose".into(), source: source.clone(), attrs: serde_json::json!({}) }];
        // Saved as a snippet: the image goes in the file.
        let assets = session.snippet_assets(&cells).await.unwrap();
        assert_eq!(assets.len(), 1);
        let details = crate::library::Details { title: "Free body".into(), summary: None, category: vec![], tags: vec![] };
        let key = session.library().save_snippet(&details, &cells, assets).unwrap();
        let text = session.library().text(&key).unwrap();
        assert!(text.contains("[[asset]]") && text.contains(&img.asset));
        assert!(cruncha_templates::validate(&cruncha_templates::parse(&text).unwrap()).is_empty());

        // Inserted into another document (A closed, so nothing can come from it): its images
        // are stored first, so the cell lists them.
        session.close().await;
        session.create(&dir.path().join("b.cruncha")).await.unwrap();
        let mut cell = Cell::new(CellKind::Prose, "a0", source);
        cell.id = "FBD".into();
        session.commit(vec![ChangeView::Upsert { cell: cell.clone() }], "insert").await.unwrap();
        assert!(session.cells(None).await.unwrap()[0].assets.is_empty(), "no image here yet: nothing to list");
        assert_eq!(session.store_template_assets(&key).await.unwrap(), 1);
        cell.source = cell.source.replace("Free body", "Free body diagram");
        session.commit(vec![ChangeView::Upsert { cell }], "insert").await.unwrap();
        assert_eq!(session.cells(None).await.unwrap()[0].assets, vec![img.asset.clone()]);
        assert_eq!(session.doc().unwrap().store.read_asset(&img.asset).await.unwrap(), png(64, 32));
    }

    #[tokio::test]
    async fn images_reload_from_their_file_kept_on_this_computer_only() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(Some(dir.path().join("config/preferences.json"))).with_image_cache(dir.path().join("cache"));
        session.create(&dir.path().join("a.cruncha")).await.unwrap();
        let file = dir.path().join("FEA/stress.png");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, png(320, 200)).unwrap();
        let path = file.to_string_lossy().into_owned();
        let prefs = session.image_prefs();

        // Imported from a file: the block gets its name, this computer keeps the path.
        let out = session.store_planned(read_image_files(vec![path.clone()], &prefs, None)).await.unwrap();
        let first = stored(&out[0]).clone();
        assert_eq!(first.origin, "stress.png");
        let source = session.image_source(&first.asset).expect("the path is kept");
        assert_eq!((source.path.as_str(), source.reduced), (path.as_str(), false));
        let kept = std::fs::read_to_string(dir.path().join("config/image-sources.json")).unwrap();
        assert!(kept.contains(&first.asset) && kept.contains("stress.png"));
        let doc_files: Vec<_> = walk(&dir.path().join("a.cruncha"));
        // (Not the `.lock` file: the open document holds it, and Windows refuses to read it.)
        let readable = doc_files.iter().filter(|f| f.file_name().is_none_or(|n| n != ".lock"));
        assert!(readable.clone().count() > 0);
        assert!(readable.clone().all(|f| !std::fs::read(f).unwrap().windows(4).any(|w| w == b"FEA/")), "no path in the document");

        // An unchanged file is a no-op.
        assert!(read_reload(&source, &prefs).unwrap().is_none());
        // A new run: a new image, and the path follows it.
        std::fs::write(&file, png(320, 201)).unwrap();
        let f = read_reload(&source, &prefs).unwrap().expect("changed");
        let ReloadOutcome::Reloaded { image } = session.store_reload(&first.asset, f).await.unwrap() else { panic!() };
        assert_ne!(image.asset, first.asset);
        assert_eq!(image.px, [320, 201]);
        assert_eq!(session.image_source(&image.asset).unwrap().path, path);
        // A changed file whose image is the one stored (here: the same pixels again) is unchanged.
        let again = session.image_source(&image.asset).unwrap();
        std::fs::write(&file, png(320, 201)).unwrap();
        let f = read_reload(&crate::image_sources::Source { file_hash: "0".into(), ..again.clone() }, &prefs).unwrap().unwrap();
        assert_eq!(session.store_reload(&image.asset, f).await.unwrap(), ReloadOutcome::Unchanged);
        // A moved file says where it was looked for; a pasted image has no file.
        std::fs::remove_file(&file).unwrap();
        let Err(e) = read_reload(&again, &prefs) else { panic!("read a deleted file") };
        assert!(e.contains("isn't there any more"), "{e}");
        let pasted = session.import_images(vec![("shot.png".into(), png(10, 10))], None).await.unwrap();
        assert!(session.image_source(&stored(&pasted[0]).asset).is_none());
        // The kept paths outlive the session.
        let later = Session::new(Some(dir.path().join("config/preferences.json")));
        assert_eq!(later.image_source(&image.asset).unwrap().path, path);
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { out.extend(walk(&p)) } else { out.push(p) }
        }
        out
    }

    #[tokio::test]
    async fn images_import_once_ask_when_large_and_follow_a_paste_into_another_document() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None).with_image_cache(dir.path().join("cache"));
        let a = session.create(&dir.path().join("a.cruncha")).await.unwrap().id;

        // Stored as it arrived, once; a folder never reaches the block.
        let small = png(320, 200);
        let out = session.import_images(vec![("/Users/me/FEA/run 3/stress.png".into(), small.clone())], None).await.unwrap();
        let img = stored(&out[0]).clone();
        assert_eq!((img.mime.as_str(), img.px, img.origin.as_str(), img.bytes), ("image/png", [320, 200], "stress.png", small.len() as u64));
        let again = session.import_images(vec![("copy.png".into(), small.clone())], None).await.unwrap();
        assert_eq!(stored(&again[0]).asset, img.asset);
        assert_eq!(session.doc().unwrap().store.assets_size_bytes().unwrap(), small.len() as u64);

        // A BMP becomes PNG; a text file is refused with its reason.
        let mut bmp = Vec::new();
        image::load_from_memory(&small).unwrap().write_to(&mut std::io::Cursor::new(&mut bmp), image::ImageFormat::Bmp).unwrap();
        let out = session.import_images(vec![("scan.bmp".into(), bmp), ("notes.txt".into(), b"hello".to_vec())], None).await.unwrap();
        assert_eq!(stored(&out[0]).mime, "image/png");
        assert!(matches!(&out[1], ImportOutcome::Failed { name, .. } if name == "notes.txt"), "{:?}", out[1]);

        // Large, with "Ask": nothing is stored until the answer.
        let mut prefs = session.prefs.clone();
        prefs.images.on_large = crate::images::OnLarge::Ask;
        session.set_prefs(prefs).unwrap();
        let before = session.doc().unwrap().store.assets_size_bytes().unwrap();
        let out = session.import_images(vec![("mesh.png".into(), png(4500, 300))], None).await.unwrap();
        let ImportOutcome::Ask { token, reduced_px, .. } = &out[0] else { panic!("{:?}", out[0]) };
        assert_eq!(*reduced_px, [2400, 160]);
        assert_eq!(session.doc().unwrap().store.assets_size_bytes().unwrap(), before);
        let done = session.decide_images(vec![token.clone(), token.clone()], true).await.unwrap();
        assert_eq!(done.len(), 1, "answered once");
        assert_eq!((stored(&done[0]).px, stored(&done[0]).reduced), ([2400, 160], Some([4500, 300])));

        // The image cell pasted into a second open document takes its asset along.
        let mut cell = prose("a0", "");
        cell.source = cruncha_prose::to_json(&cruncha_prose::Block::Image(Box::new(cruncha_prose::Image {
            asset: img.asset.clone(),
            mime: img.mime.clone(),
            px: img.px,
            ..Default::default()
        })));
        let b = session.create(&dir.path().join("b.cruncha")).await.unwrap().id;
        session.commit(vec![ChangeView::Upsert { cell }], "paste").await.unwrap();
        assert_eq!(session.cells(None).await.unwrap()[0].assets, std::slice::from_ref(&img.asset));
        assert_eq!(session.doc().unwrap().store.read_asset(&img.asset).await.unwrap(), small);

        // Renditions are served by document and asset, off the session.
        let r = session.renditions();
        let file = r.asset_file(&b, &img.asset).expect("b has it now");
        let (shown, mime) = r.get(&img.asset, &file, &crate::images::View { width: 128, ..Default::default() }).unwrap();
        assert_eq!(mime, "image/png");
        assert_eq!(image::load_from_memory(&shown).unwrap().width(), 128);
        assert!(r.asset_file(&a, &img.asset).is_some());
        session.select(Some(&a)).unwrap();
        session.close().await;
        assert!(r.asset_file(&a, &img.asset).is_none(), "closed documents serve nothing");
        assert!(session.image_cache_bytes() > 0);
        assert!(session.clear_image_cache() > 0);

        // Reduce stored size…: a new asset (the image as shown, smaller) that a commit can list,
        // while the old one stays for the versions that use it.
        let src = session.doc().unwrap().store.read_asset(&img.asset).await.unwrap();
        let view = crate::images::View { orient: 1, flip: false, crop: Some([0, 0, 200, 100]), width: 0, ..Default::default() };
        let p = crate::images::reduce(&src, &view, 50, crate::images::ReduceFormat::Jpeg, 80).unwrap();
        let small = session.store_reduced(p, &img.asset).await.unwrap();
        assert_eq!((small.mime.as_str(), small.px, small.orient, small.reduced), ("image/jpeg", [50, 25], 0, Some([200, 100])));
        let mut cell = session.cells(None).await.unwrap()[0].clone();
        cell.source = cruncha_prose::to_json(&cruncha_prose::Block::Image(Box::new(cruncha_prose::Image {
            asset: small.asset.clone(),
            mime: small.mime.clone(),
            px: small.px,
            ..Default::default()
        })));
        session.commit(vec![ChangeView::Upsert { cell }], "reduce").await.unwrap();
        assert_eq!(session.cells(None).await.unwrap()[0].assets, std::slice::from_ref(&small.asset));
        assert!(session.doc().unwrap().store.read_asset(&img.asset).await.is_ok(), "the old file stays");
    }

    #[test]
    fn change_json_from_the_front_end_parses() {
        let json = serde_json::json!([
            { "op": "delete", "id": "A" },
            { "op": "upsert", "cell": {
                "id": "B", "kind": "calc", "order_key": "a0", "parent_id": null,
                "source": "x = 1", "attrs": {}, "defines": [], "reads": [],
                "provenance": { "state": "human" }, "modified_by": "", "modified_at_us": 0
            }}
        ]);
        let v: Vec<ChangeView> = serde_json::from_value(json).unwrap();
        assert!(matches!(&v[0], ChangeView::Delete { id } if id == "A"));
        assert!(matches!(&v[1], ChangeView::Upsert { cell } if cell.kind == CellKind::Calc));
    }

    #[tokio::test]
    async fn pasted_cells_clash_and_rename_safely() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None);
        session.create_sample(&dir.path().join("a.cruncha")).await.unwrap();
        // The sample defines L, w and M; pasted cells defining M and L clash, x doesn't.
        let src = |kind: &str, source: &str| SourceView { kind: kind.into(), source: source.into() };
        let pasted = vec![
            src("calc", "M = w × L^2 / 8 = ?? kip·ft"),
            src("calc", "L = 30 ft"),
            src("rust", "let twice = M * 2.0;\nlet L2 = L;"),
        ];
        let clashes = session.paste_clashes(pasted.clone()).await.unwrap();
        let names: Vec<(&str, &str)> = clashes.iter().map(|c| (c.name.as_str(), c.suggestion.as_str())).collect();
        assert_eq!(names, [("M", "M2"), ("L", "L3")], "L2 is taken by the pasted Rust cell");
        assert_eq!(clashes[0].cells, [0]);
        assert!(clashes.iter().all(|c| c.others.is_empty()));

        // Renamed consistently across the pasted cells, uses included; units stay units.
        let map = BTreeMap::from([("M".to_string(), "M2".to_string()), ("L".to_string(), "L3".to_string())]);
        let out = session.rename_cells(pasted, map.clone()).await.unwrap();
        assert_eq!(out, ["M2 = w × L3^2 / 8 = ?? kip·ft", "L3 = 30 ft", "let twice = M2 * 2.0;\nlet L2 = L3;"]);

        // A rename the check can't confirm is refused, not applied.
        let bad = session
            .rename_cells(vec![src("calc", "y = M × M = ?")], BTreeMap::from([("M".to_string(), "y".to_string())]))
            .await;
        assert!(bad.unwrap_err().contains("already uses y"));
        session.close_all().await;
    }

    /// ADR-0045 §3: a variable's rename changes every definition and use or nothing, with the
    /// insert's checks: a name in use is refused with a free one, a name a calc can't define
    /// or code can't spell is refused with the reason, a shadowed built-in is warned about.
    #[tokio::test]
    async fn a_variable_is_renamed_everywhere_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(None);
        session.create_sample(&dir.path().join("a.cruncha")).await.unwrap();
        let src = |kind: &str, source: &str| SourceView { kind: kind.into(), source: source.into() };
        let calcs = vec![
            src("calc", "g_n = 9.80665 m/s²"),
            src("calc", "m = 2 kg"),
            src("calc", "W = m × g_n = ?? N"),
            src("calc", "L = 5 m"),
        ];
        // To a name with a numeric subscript (item 4: the check used to refuse it).
        let plan = session.rename_variable(calcs.clone(), "g_n", "g_0").await.unwrap();
        assert_eq!(plan.sources, ["g_0 = 9.80665 m/s²", "m = 2 kg", "W = m × g_0 = ?? N", "L = 5 m"]);
        assert_eq!((plan.changed.clone(), plan.definitions, plan.uses, plan.code_cells), (vec![0, 2], 1, 1, 0));
        assert!(plan.warnings.is_empty());
        // The variable m, not the unit m after a number.
        let plan = session.rename_variable(calcs.clone(), "m", "mass").await.unwrap();
        assert_eq!(plan.sources, ["g_n = 9.80665 m/s²", "mass = 2 kg", "W = mass × g_n = ?? N", "L = 5 m"]);
        // As the engine names it (g₀) or as typed (g_0): the same variable.
        let zero = vec![src("calc", "g_0 = 9.80665 m/s²"), src("calc", "W = 2 'kg' × g_0 = ?? N")];
        let plan = session.rename_variable(zero.clone(), "g₀", "g_n").await.unwrap();
        assert_eq!(plan.sources, ["g_n = 9.80665 m/s²", "W = 2 'kg' × g_n = ?? N"]);
        // A calc with an error can't be scanned: if it mentions the name, nothing is renamed.
        let mut broken = zero;
        broken.push(src("calc", "F = 2 kg × g_0 = ?? N"));
        let e = session.rename_variable(broken, "g₀", "g_n").await.unwrap_err();
        assert!(e.contains("has an error") && e.contains("F = 2 kg"), "{e}");

        // The checks.
        let no = |r: Result<RenamePlan>| r.unwrap_err();
        let e = no(session.rename_variable(calcs.clone(), "m", "W").await);
        assert!(e.contains("already uses W") && e.contains("W2"), "{e}");
        assert!(no(session.rename_variable(calcs.clone(), "m", "L").await).contains("already uses L"));
        assert!(no(session.rename_variable(calcs.clone(), "m", "2x").await).contains("isn't a name a calc can define"));
        assert!(no(session.rename_variable(calcs.clone(), "m", "a b").await).contains("isn't a name a calc can define"));
        assert!(no(session.rename_variable(calcs.clone(), "m", "sin").await).contains("built-in function"));
        assert!(no(session.rename_variable(calcs.clone(), "m", " ").await).contains("give the new name"));
        assert!(no(session.rename_variable(calcs.clone(), "m", "m").await).contains("its name already"));
        assert!(no(session.rename_variable(calcs.clone(), "zz", "q").await).contains("doesn't define zz"));
        let plan = session.rename_variable(calcs.clone(), "m", "e").await.unwrap();
        assert!(plan.warnings[0].contains("Euler's number"), "{:?}", plan.warnings);

        // Code cells that use the name are renamed with it, and limit what it can be called.
        let mut with_code = calcs.clone();
        with_code.push(src("rust", "let twice = m * 2.0;"));
        let plan = session.rename_variable(with_code.clone(), "m", "mass").await.unwrap();
        assert_eq!(plan.sources[4], "let twice = mass * 2.0;");
        assert_eq!((plan.changed.clone(), plan.definitions, plan.uses, plan.code_cells), (vec![1, 2, 4], 1, 2, 1));
        for unspellable in ["m_2", "m_(a,b)", "m′"] {
            let e = no(session.rename_variable(with_code.clone(), "m", unspellable).await);
            assert!(e.contains("can't spell"), "{unspellable}: {e}");
        }
        // A name only calcs use isn't limited by code elsewhere in the document.
        assert!(session.rename_variable(with_code.clone(), "g_n", "g_(n,std)").await.is_ok());
        // A new name the code already has is a clash like any other.
        with_code.push(src("rust", "let mass = 1.0;"));
        assert!(no(session.rename_variable(with_code, "m", "mass").await).contains("already uses mass"));
        session.close_all().await;
    }

    #[tokio::test]
    async fn several_documents_stay_separate() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(Some(dir.path().join("prefs.json")));
        let a = dir.path().join("a.cruncha");
        let b = dir.path().join("b.cruncha");
        let ia = session.create_sample(&a).await.unwrap().id;
        let ib = session.create(&b).await.unwrap().id;
        // The newest is active; both are open, in tab order.
        let docs = session.documents();
        assert_eq!(docs.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), [ia.as_str(), ib.as_str()]);
        assert!(docs[1].active && !docs[0].active);

        // A commit to B (selected by id) leaves A alone, and each has its own results.
        let va = session.on(Some(&ia)).unwrap().info().await.unwrap().version;
        let c = calc("X", "a0", "x = 2 m", &["x"], &[]);
        session.on(Some(&ib)).unwrap().commit(vec![ChangeView::Upsert { cell: c }], "x").await.unwrap();
        assert_eq!(session.on(Some(&ia)).unwrap().info().await.unwrap().version, va);
        let rb = session.on(Some(&ib)).unwrap().results(&At::default()).await.unwrap();
        assert!(rb["X"].text.contains("2 m"), "{:?}", rb["X"]);
        let ra = session.on(Some(&ia)).unwrap().results(&At::default()).await.unwrap();
        assert!(!ra.contains_key("X"));

        // No document named: the active tab.
        session.select(None).unwrap();
        assert_eq!(session.info().await.unwrap().id, ib);
        session.activate(&ia).await.unwrap();
        session.select(None).unwrap();
        assert_eq!(session.info().await.unwrap().id, ia);

        // Opening an open document switches to its tab; a copy of one (same identity) is refused.
        session.activate(&ib).await.unwrap();
        assert_eq!(session.open(&a).await.unwrap().id, ia);
        assert_eq!(session.documents().len(), 2);
        let copy = dir.path().join("copy.cruncha");
        copy_dir(&a, &copy);
        let _ = std::fs::remove_file(copy.join(".lock"));
        assert!(session.open(&copy).await.unwrap_err().contains("same identity"));

        // Closing the active tab activates its neighbour; an unknown id is an error.
        session.select(Some(&ia)).unwrap();
        session.close().await;
        assert_eq!(session.documents().iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), [ib.as_str()]);
        session.select(None).unwrap();
        assert_eq!(session.info().await.unwrap().id, ib);
        assert!(session.select(Some(&ia)).is_err());
        session.close_all().await;
        assert!(session.documents().is_empty() && !session.is_open());
    }

    fn copy_dir(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            let target = to.join(e.file_name());
            if e.file_type().unwrap().is_dir() {
                copy_dir(&e.path(), &target);
            } else {
                std::fs::copy(e.path(), target).unwrap();
            }
        }
    }

    #[tokio::test]
    async fn opened_documents_are_remembered_most_recent_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(Some(dir.path().join("prefs.json")));
        let a = dir.path().join("a.cruncha");
        let b = dir.path().join("b.cruncha");
        session.create(&a).await.unwrap();
        session.create(&b).await.unwrap();
        session.open(&a).await.unwrap();
        let recent = &session.prefs().recent;
        assert_eq!(recent.len(), 2);
        assert!(recent[0].ends_with("a.cruncha") && recent[1].ends_with("b.cruncha"));
        let b_path = recent[1].clone();
        session.forget_recent(&b_path).unwrap();
        let session = Session::new(Some(dir.path().join("prefs.json")));
        assert_eq!(session.prefs().recent.len(), 1);
    }

    #[tokio::test]
    async fn prefs_persist_and_apply_as_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let prefs_path = dir.path().join("config/preferences.json");
        let mut session = Session::new(Some(prefs_path.clone()));
        assert_eq!(session.prefs(), &Prefs::default());
        let policy = Retention {
            saves: Some(500),
            ..Retention::keep_everything()
        };
        session
            .set_prefs(Prefs {
                default_retention: policy.clone(),
                ..Prefs::default()
            })
            .unwrap();
        let session = Session::new(Some(prefs_path));
        assert_eq!(session.prefs().default_retention, policy);
    }

    #[tokio::test]
    async fn document_policy_overrides_default_and_close_prunes_edited_docs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None);
        session.create_sample(&path).await.unwrap();
        let tight = Retention {
            saves: Some(1),
            floor: 3, // clamped to the minimum floor of 10
            ..Retention::keep_everything()
        };
        let info = session
            .set_document_retention(Some(tight.clone()))
            .await
            .unwrap();
        assert_eq!(info.effective_retention, tight);
        // Only six versions: the floor of ten keeps them all.
        let p = session.retention_preview(None).await.unwrap();
        assert_eq!(p.cutoff, None);
        assert!(session.close().await.is_none());

        // Grow the history, then closing an edited session applies the policy.
        let mut store = Store::open(&path).await.unwrap();
        for i in 0..20 {
            let c = calc("L", "b2", &format!("L = {} ft", 26 + i), &["L"], &[]);
            store
                .commit(&[Change::Upsert(c)], "user:t", "edit")
                .await
                .unwrap();
        }
        drop(store);
        session.open(&path).await.unwrap();
        let p = session.retention_preview(None).await.unwrap();
        assert!(p.cutoff.is_some());
        assert_eq!(p.refs_to_pin, ["Rev A"]);
        let r = session.prune_now().await.unwrap().unwrap();
        assert_eq!(r.pinned, ["Rev A"]);
        let info = session.info().await.unwrap();
        assert!(info.refs[0].pinned);
        assert!(session.cells_at_ref("Rev A").await.is_ok());
    }

    #[tokio::test]
    async fn archive_the_oldest_groups_from_history() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beam.cruncha");
        let mut session = Session::new(None);
        session.create_sample(&path).await.unwrap();
        session.close().await;
        let mut store = Store::open(&path).await.unwrap();
        for i in 0..6 {
            let c = calc("L", "b2", &format!("L = {} ft", 26 + i), &["L"], &[]);
            store.commit(&[Change::Upsert(c)], "user:t", "edit").await.unwrap();
        }
        let rev_b = store.tag("Rev B", "issued", "user:t").await.unwrap().doc_version;
        let c = calc("L", "b2", "L = 40 ft", &["L"], &[]);
        store.commit(&[Change::Upsert(c)], "user:t", "edit").await.unwrap();
        drop(store);
        session.open(&path).await.unwrap();

        // The newest group (Rev B on) can't go; everything before it can.
        let p = session.archive_preview(rev_b).await.unwrap();
        assert_eq!(p.snapshots, ["Rev A"]);
        assert!(p.saves >= 6 && p.bytes_freed > 0);
        assert!(session.archive_preview(rev_b + 1).await.is_err());
        let info = session.archive(rev_b).await.unwrap();
        assert_eq!(info.earliest_version, rev_b);
        assert!(info.refs.iter().any(|r| r.name == "Rev A" && r.pinned));
        assert!(session.cells_at_ref("Rev A").await.is_ok());
        let log = session.archived(None).await.unwrap();
        assert_eq!(log.len(), p.saves);
        assert!(log.iter().any(|s| s.actor == "user:t" && s.cells == ["L"]));
        assert!(!session.archived(Some("L")).await.unwrap().is_empty());
    }

    /// ADR-0032 UI-1 (the backend half): a save names the version it was made in, and a
    /// document refuses one whose version it didn't have, or whose cells changed after it.
    #[tokio::test]
    async fn a_save_from_another_document_or_an_unseen_version_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Session::new(Some(dir.path().join("prefs.json")));
        let ia = s.create_sample(&dir.path().join("a.cruncha")).await.unwrap().id;
        let va = s.on(Some(&ia)).unwrap().info().await.unwrap().version;
        let a_cell = s.cells(None).await.unwrap().into_iter().find(|c| c.kind == CellKind::Calc).unwrap();
        let ib = s.create(&dir.path().join("b.cruncha")).await.unwrap().id;
        let vb = s.on(Some(&ib)).unwrap().info().await.unwrap().version;
        assert!(va > vb, "the sample has more versions than a new document");

        // A's cell, saved by a page that showed A at `va`, sent to B: refused, B untouched.
        let before: Vec<String> = s.cells(None).await.unwrap().into_iter().map(|c| c.id).collect();
        let out = s.commit_seen(vec![ChangeView::Upsert { cell: a_cell.clone() }], "edit calc", va).await;
        assert!(out.unwrap_err().contains("another document"));
        let after: Vec<String> = s.cells(None).await.unwrap().into_iter().map(|c| c.id).collect();
        assert_eq!(after, before);
        assert_eq!(s.info().await.unwrap().version, vb, "nothing was written");

        // B's own save, based on what B showed, goes in; the next is based on its result.
        let v1 = s
            .commit_seen(vec![ChangeView::Upsert { cell: prose("a0", "B's note") }], "add text", vb)
            .await
            .unwrap()
            .info
            .version;
        assert!(v1 > vb);
        // A version before the last change to B's cells is one the page didn't see.
        assert!(s.commit_seen(vec![ChangeView::Upsert { cell: prose("a1", "late") }], "add text", vb).await.is_err());
        // A settings-only commit (the meta cell, which the editor doesn't show) doesn't make
        // the page's version stale; a snapshot doesn't either.
        let mut settings = s.document_settings().await.unwrap();
        settings.text_sizes = Some(TextSizes { text: 18.0, ..TextSizes::default() });
        let v2 = s.set_document_settings(settings).await.unwrap().info.version;
        assert!(v2 > v1);
        s.snapshot("Rev A", "").await.unwrap();
        let v3 = s
            .commit_seen(vec![ChangeView::Upsert { cell: prose("a1", "after settings") }], "add text", v1)
            .await
            .unwrap()
            .info
            .version;
        // A restore changes the cells: a save based on the version before it is refused.
        let r = s.restore(&At { ref_name: None, version: Some(v1) }).await.unwrap().info.version;
        assert!(s.commit_seen(vec![ChangeView::Upsert { cell: prose("a2", "x") }], "add text", v3).await.is_err());
        s.commit_seen(vec![ChangeView::Upsert { cell: prose("a2", "x") }], "add text", r).await.unwrap();
        // A has its own versions: one it never had is refused there too.
        s.select(Some(&ia)).unwrap();
        assert!(s.commit_seen(vec![ChangeView::Delete { id: a_cell.id.clone() }], "delete calc", va + 1).await.is_err());
        s.commit_seen(vec![ChangeView::Delete { id: a_cell.id.clone() }], "delete calc", va).await.unwrap();
        s.close_all().await;
    }
}

