// SPDX-License-Identifier: GPL-3.0-or-later
//! Evaluating a document: calc, Python and Rust cells run in dependency order (`cruncha-graph`),
//! and results are memoized by their source and input values (design 02 §3.1, rule 6), so
//! an edit re-runs only what it affects.
//!
//! Calcs run here, synchronously, with `cruncha-eval`; they are always unit-aware (ADR-0007).
//! Code cells run in the document's Python worker (ADR-0005) or in wasmtime (Rust, ADR-0006),
//! which is slow and asynchronous, so [`Engine::run`] never runs them: it returns the code cells
//! that are due as [`PyJob`]s (of either kind), the caller (`python.rs`) runs them one at a time
//! and [`Engine::record`]s each outcome, then calls `run` again: calcs downstream pick up the new
//! values, and the next job is due.
//!
//! A code cell runs on its own only when the document is trusted and the cell's source has
//! been approved ([`Engine::approve`]): its code's hash is one this computer approved for the
//! document (ADR-0038: trusting it, Run, creating it here; `trusted_code.rs`), or the user ran
//! it in this session. Approval is of the code, not the cell: a stored result, a cell id or a
//! document id never stands for it. An edited cell waits for Run, so half-typed code never
//! runs; a cell whose code this computer hasn't approved (a changed copy, an accepted
//! proposal, a restore) waits for Run too, and is marked [`Engine::mark_unvetted`].

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use base64::Engine as _;
use cruncha_eval::{Options, Outcome, Plain, Statement, UnitAware, Value, Vars};
use cruncha_graph::{Graph, Issue, Node};
use cruncha_kernel_py::{Output, PyError, RunRequest, RunResult, Status};
use cruncha_kernel_py::Defined;
use cruncha_store::{Cell, CellKind, RunRecord, RunStatus};
use serde::{Deserialize, Serialize};

/// Built-in calc names that a document can define (and so replace): name, what it was.
const SHADOWED: [(&str, &str); 2] = [("e", "Euler's number"), ("j", "the imaginary unit")];

/// How many result placeholders (`= ?`, `= ??`, `= !`, `= @`, `= %` and their doubles) a calc's
/// source has, outside quoted strings and units.
fn result_placeholders(source: &str) -> usize {
    let chars: Vec<char> = source.chars().collect();
    let (mut n, mut quote) = (0, None::<char>);
    for (i, &c) in chars.iter().enumerate() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' || c == '`' => quote = Some(c),
            None if c == '=' => {
                let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
                if next.is_some_and(|c| matches!(c, '?' | '!' | '@' | '%')) {
                    n += 1;
                }
            }
            None => {}
        }
    }
    n
}

/// The warning for a calc with more than one result placeholder: it holds one statement, so
/// Hurmet's rules show it as plain math and calculate nothing.
fn several_statements(source: &str) -> Option<String> {
    let n = result_placeholders(source);
    (n > 1).then(|| {
        format!("This calc asks for {n} results, but a calc holds one statement, so nothing was calculated. Put each in its own calc.")
    })
}

/// A chart read at one x (ADR-0050 §4), in its display units.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeView {
    pub x: f64,
    pub series: Vec<ProbePointView>,
    pub slope_unit: String,
    pub var_unit: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProbePointView {
    pub y: Option<f64>,
    pub slope: Option<f64>,
    pub secant: Option<f64>,
    pub t: Option<f64>,
}

/// What a cell shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellResult {
    /// The display line as TeX for Temml (with the echo and result), or empty when there is
    /// nothing to typeset (the statement could not be prepared or was blocked by the graph).
    pub tex: String,
    /// Why the cell has no (correct) result.
    pub error: Option<String>,
    /// Plain-text result line (for tooltips, the outline, agents).
    pub text: String,
    /// Names the cell defines.
    pub defines: Vec<String>,
    /// Names the cell reads (for the variable browser's "used by").
    pub reads: Vec<String>,
    /// The value of each name the cell defined, as evaluated (empty if it didn't run).
    pub values: Vec<ValueView>,
    /// Lints: shown, but the cell still runs (e.g. a name used above its definition).
    pub warnings: Vec<String>,
    /// Waiting for a Python cell upstream to finish.
    pub pending: bool,
    /// For Python cells: run state and output.
    pub python: Option<PyView>,
    /// For `@test` calcs that evaluated: whether the check holds.
    pub check: Option<bool>,
    /// Why a calc computed nothing although nothing in it is wrong: an input from a code
    /// cell that hasn't run here, a calc that asks for several results, or an assignment
    /// with no result selector. Reports print it as NOT CALCULATED with this reason (REP-1,
    /// REP-2), never as an ordinary calc; the editor shows the same text as its error or warning.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_calculated: Option<String>,
    /// For a calc with an implied product (ADR-0035): the calc written out with its operators,
    /// keeping the value it had, shown under the error (and printed by the report).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub written_out: Option<String>,
    /// A `plot` calc's chart in its display units (ADR-0050), drawn below the calc.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chart: Option<cruncha_chart::Chart>,
}

/// A prepare error as the cell's error and, for an implied product, its written-out form.
fn prepare_error(e: &str) -> (Option<String>, Option<String>) {
    let (m, w) = cruncha_eval::split_written_out(e);
    (Some(m.to_owned()), w.map(str::to_owned))
}

/// A `@test` (or `@@test`) calc: its result is a check.
pub fn is_test(source: &str) -> bool {
    let s = source.trim_start();
    s.starts_with("@test") || s.starts_with("@@test")
}

/// The error for a `@test` whose expression isn't a comparison (REP-7): it evaluated, but there
/// is nothing to pass or fail.
pub const TEST_NEEDS_COMPARISON: &str =
    "a test needs a comparison that is true or false, e.g. @test M_u ≤ φ × M_n";

/// One variable's value, for the variable browser.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ValueView {
    pub name: String,
    /// The value as TeX, the same form a later statement's echo shows (e.g. `24\,\text{ft}`).
    /// Empty for a Python value calcs can't use (then `summary` says what it is).
    pub tex: String,
    /// `number`, `matrix`, `dataframe`, … (see [`cruncha_eval::Kind`]), or `python`.
    pub kind: String,
    /// For values from Python: what the object is (`ndarray float64 (50,)`, `12.5 kip`).
    pub summary: Option<String>,
    /// For vectors, matrices and data frames: their size, e.g. `3 × 4 matrix`, so the browser
    /// can show a one-line label while the value is collapsed.
    pub shape: Option<String>,
    /// For the same: columns, their units and the first and last rows, for the variable
    /// inspector (a large frame is never sent whole).
    pub preview: Option<Preview>,
}

/// The start and end of a vector, matrix or data frame, as text (the variable inspector).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub rows: usize,
    /// All columns, even those not in `head`/`tail` (see `shown_columns`).
    pub columns: Vec<PreviewColumn>,
    /// How many of `columns` the rows show (the first ones).
    pub shown_columns: usize,
    /// The first rows (all of them when there are few).
    pub head: Vec<Vec<String>>,
    /// The last rows, when `head` doesn't reach them.
    pub tail: Vec<Vec<String>>,
    /// The first column names the rows.
    pub row_names: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PreviewColumn {
    pub name: String,
    pub unit: Option<String>,
    /// `number` or `text`.
    pub dtype: &'static str,
    /// Empty cells (frames only).
    pub missing: usize,
}

const PREVIEW_ROWS: usize = 5;
const PREVIEW_COLUMNS: usize = 40;

fn num_text(x: f64) -> String {
    if x != 0.0 && (x.abs() >= 1e15 || x.abs() < 1e-6) {
        format!("{x:e}")
    } else {
        format!("{x}")
    }
}

/// Rows `head` and `tail` of a table with `rows` rows, `cell(r, c)` for the first `cols` columns.
fn ends(rows: usize, cols: usize, cell: impl Fn(usize, usize) -> String) -> (Vec<Vec<String>>, Vec<Vec<String>>) {
    let row = |r: usize| (0..cols).map(|c| cell(r, c)).collect::<Vec<_>>();
    if rows <= 2 * PREVIEW_ROWS {
        ((0..rows).map(row).collect(), Vec::new())
    } else {
        ((0..PREVIEW_ROWS).map(row).collect(), (rows - PREVIEW_ROWS..rows).map(row).collect())
    }
}

fn preview_of(plain: &cruncha_eval::Plain) -> Option<Preview> {
    use cruncha_eval::{ColumnData, Plain};
    let unit = |u: &Option<cruncha_eval::UnitView>| u.as_ref().and_then(|u| u.name.clone());
    match plain {
        Plain::Array { shape, values, unit: u, .. } => {
            let (rows, cols) = match shape.as_slice() {
                [n] => (*n, 1),
                [r, c] => (*r, *c),
                _ => return None,
            };
            let shown = cols.min(PREVIEW_COLUMNS);
            let columns = (0..cols)
                .map(|c| PreviewColumn {
                    name: if cols == 1 { "value".into() } else { (c + 1).to_string() },
                    unit: unit(u),
                    dtype: "number",
                    missing: 0,
                })
                .collect();
            let (head, tail) = ends(rows, shown, |r, c| values.get(r * cols + c).map_or_else(String::new, |x| num_text(*x)));
            Some(Preview { rows, columns, shown_columns: shown, head, tail, row_names: false })
        }
        Plain::Frame { columns: cs, row_names } => {
            let len = |d: &ColumnData| match d {
                ColumnData::Number { values } => values.len(),
                ColumnData::Text { values } => values.len(),
            };
            let rows = cs.first().map_or(0, |c| len(&c.data));
            let columns = cs
                .iter()
                .map(|c| PreviewColumn {
                    name: c.name.clone(),
                    unit: unit(&c.unit),
                    dtype: match c.data {
                        ColumnData::Number { .. } => "number",
                        ColumnData::Text { .. } => "text",
                    },
                    missing: match &c.data {
                        ColumnData::Number { values } => values.iter().filter(|v| v.is_none()).count(),
                        ColumnData::Text { values } => values.iter().filter(|v| v.is_none()).count(),
                    },
                })
                .collect();
            let shown = cs.len().min(PREVIEW_COLUMNS);
            let (head, tail) = ends(rows, shown, |r, c| match &cs[c].data {
                ColumnData::Number { values } => values.get(r).copied().flatten().map_or_else(String::new, num_text),
                ColumnData::Text { values } => values.get(r).cloned().flatten().unwrap_or_default(),
            });
            Some(Preview { rows, columns, shown_columns: shown, head, tail, row_names: *row_names })
        }
        _ => None,
    }
}

/// `vector of 51`, `3 × 4 matrix`, `12 rows × 3 columns`: the size of a multi-line value.
fn shape_of(v: &Value) -> (Option<String>, Option<Preview>) {
    use cruncha_eval::Kind;
    if !matches!(v.kind(), Kind::Vector | Kind::Matrix | Kind::DataFrame) {
        return (None, None);
    }
    let plain = v.to_plain();
    (shape_text(&plain), preview_of(&plain))
}

fn shape_text(plain: &cruncha_eval::Plain) -> Option<String> {
    use cruncha_eval::Plain;
    let plural = |n: usize, one: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {one}s")
        }
    };
    match plain {
        Plain::Array {
            shape, orientation, ..
        } => match shape.as_slice() {
            [n] => Some(format!("{orientation} vector of {n}")),
            [r, c] => Some(format!("{r} × {c} matrix")),
            _ => None,
        },
        Plain::Frame { columns, row_names } => {
            let rows = columns.first().map_or(0, |c| match &c.data {
                cruncha_eval::ColumnData::Number { values } => values.len(),
                cruncha_eval::ColumnData::Text { values } => values.len(),
            });
            let cols = columns.len() - usize::from(*row_names && !columns.is_empty());
            Some(format!(
                "{} × {}",
                plural(rows, "row"),
                plural(cols, "column")
            ))
        }
        _ => None,
    }
}

fn value_views(values: &[(String, Value)]) -> Vec<ValueView> {
    values
        .iter()
        .map(|(name, v)| {
            let (shape, preview) = shape_of(v);
            ValueView {
                name: name.clone(),
                tex: v.tex().to_owned(),
                kind: format!("{:?}", v.kind()).to_lowercase(),
                summary: None,
                shape,
                preview,
            }
        })
        .collect()
}

/// The note on a code cell whose code this computer hasn't approved for the document.
pub const UNVETTED_NOTE: &str = "new or changed since this document last ran on this computer: read it, then Run to approve it";

/// What a Rust cell shows while the prelude is built before it (ADR-0037).
pub const PREPARING_RUST: &str = "Preparing Rust cells (after an update, this takes a minute or two)…";

/// Where a Python cell is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PyState {
    /// There's no Python environment yet.
    NoPython,
    /// Rust isn't set up yet (a Rust cell).
    NoRust,
    /// A past version with no stored result for this cell (nothing runs for history).
    Past,
    /// The document isn't trusted to run code.
    Untrusted,
    /// Edited since it last ran: press Run.
    Edited,
    /// An input isn't available (its cell failed or hasn't run).
    Blocked,
    Queued,
    /// Its worker is starting (Python's first run in this document, or after a restart):
    /// shown as such, not as the cell running.
    Starting,
    Running,
    Done,
    Error,
    Interrupted,
}

/// A Python cell's state and what it showed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PyView {
    pub state: PyState,
    /// Why it's blocked, or a worker failure.
    pub note: Option<String>,
    pub ms: Option<f64>,
    pub stdout: String,
    pub stderr: String,
    pub outputs: Vec<OutputView>,
    pub error: Option<PyError>,
    /// Set when the outcome was read from the document's stored results (ADR-0018) rather
    /// than run in this session.
    pub stored: Option<StoredFrom>,
}

/// Where a stored result came from.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredFrom {
    /// `user:<name>@<host>`.
    pub by: String,
    /// Cruncha's clock, µs.
    pub at_us: i64,
    pub env: String,
    /// Not run on this computer: this installation didn't store this row (`ran_here`;
    /// AGENT-3), whatever its `by` says. Its numbers weren't reproduced here.
    pub elsewhere: bool,
    /// Computed with another Python environment (ADR-0019): shown only because the cell
    /// can't run here; it would run again otherwise.
    pub other_env: bool,
}

impl PyView {
    fn state(state: PyState, note: Option<String>) -> PyView {
        PyView {
            state,
            note,
            ms: None,
            stdout: String::new(),
            stderr: String::new(),
            outputs: Vec::new(),
            error: None,
            stored: None,
        }
    }
}

/// Rich output, ready for the web view (images as data URLs). Also how outputs are stored
/// (ADR-0018), so a change here needs a new [`RESULT_FORMAT`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OutputView {
    Image {
        src: String,
        width: u32,
        height: u32,
    },
    #[serde(rename_all = "camelCase")]
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<Option<String>>>,
        total_rows: u64,
    },
    Text {
        text: String,
    },
    /// An interactive figure (ADR-0017): the spec (JSON text) of an allowlisted MIME type,
    /// drawn in a sandboxed frame; `staticSrc` is a PNG or SVG the cell supplied (data URL).
    #[serde(rename_all = "camelCase")]
    Figure {
        mime: String,
        spec: String,
        summary: String,
        #[serde(default)]
        ranges: serde_json::Value,
        #[serde(default)]
        static_src: Option<String>,
    },
}

/// `data:<mime>;base64,…`
fn data_url(mime: &str, data: &[u8]) -> String {
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(data))
}

impl From<&Output> for OutputView {
    fn from(o: &Output) -> OutputView {
        match o {
            Output::Image {
                mime,
                data,
                width,
                height,
            } => OutputView::Image {
                src: data_url(mime, data),
                width: *width,
                height: *height,
            },
            Output::Table {
                columns,
                rows,
                total_rows,
            } => OutputView::Table {
                columns: columns
                    .iter()
                    .map(|c| {
                        c.get("name")
                            .and_then(|n| n.as_str())
                            .unwrap_or("")
                            .to_owned()
                    })
                    .collect(),
                rows: rows.clone(),
                total_rows: *total_rows,
            },
            Output::Text { text } => OutputView::Text { text: text.clone() },
            Output::Figure { mime, spec, summary, ranges, static_image } => OutputView::Figure {
                mime: mime.clone(),
                spec: spec.clone(),
                summary: summary.clone(),
                ranges: ranges.clone(),
                static_src: static_image.as_ref().map(|(m, d)| data_url(m, d)),
            },
        }
    }
}

/// `(mime, bytes)` of a `data:<mime>;base64,…` URL.
fn from_data_url(src: &str) -> Option<(String, Vec<u8>)> {
    let (mime, b64) = src.strip_prefix("data:")?.split_once(";base64,")?;
    Some((mime.to_owned(), base64::engine::general_purpose::STANDARD.decode(b64).ok()?))
}

/// A stored run's outputs held to the same rules as a fresh run's (ADR-0032 SBX-6,
/// ADR-0017-1): `cruncha_kernel_py::limits::check_outputs` over what the row holds, so a
/// figure of a type that isn't allowlisted, a spec over 8 MB, an image that isn't an embedded
/// PNG or any number of outputs from an untrusted document's `results/` never reach the page.
pub fn checked_views(views: Vec<OutputView>) -> Vec<OutputView> {
    let outputs: Vec<Output> = views
        .into_iter()
        .map(|v| match v {
            OutputView::Image { src, width, height } => match from_data_url(&src) {
                Some((mime, data)) => Output::Image { mime, data, width, height },
                None => Output::Text { text: "(image not shown: only embedded PNG images are shown)".into() },
            },
            OutputView::Table { columns, rows, total_rows } => {
                Output::Table { columns: columns.into_iter().map(|n| serde_json::json!({ "name": n })).collect(), rows, total_rows }
            }
            OutputView::Text { text } => Output::Text { text },
            OutputView::Figure { mime, spec, summary, ranges, static_src } => {
                let static_image = static_src.as_deref().and_then(from_data_url);
                Output::Figure { mime, spec, summary, ranges, static_image }
            }
        })
        .collect();
    cruncha_kernel_py::limits::check_outputs(outputs).iter().map(OutputView::from).collect()
}

/// A Python cell that is due to run.
#[derive(Debug, Clone)]
pub struct PyJob {
    pub id: String,
    /// [`py_input_hash`]: what the run's result depends on.
    pub key: String,
    /// [`py_base_hash`]: the same without the environment (ADR-0019).
    pub base: String,
    /// `Python` or `Rust`: which runner takes it.
    pub kind: CellKind,
    pub request: RunRequest,
}

/// What a run defined: the plain forms of the values calcs can use, and every name with its
/// summary.
type RunValues = (Vec<(String, Plain)>, Vec<(String, String)>);

/// The outcome of a Python cell's last run.
#[derive(Clone)]
struct PyOutcome {
    key: String,
    /// Values calcs can use, shown in `shown`'s separators and precision code.
    values: Vec<(String, Value)>,
    /// What `values` are built from: they are rebuilt, never re-formatted from text, when the
    /// number display where the cell stands changes (ADR-0034, ADR-0032 ENG-5).
    plains: Vec<(String, Plain)>,
    /// The separator style and precision code `values` are shown in (`None`: not built yet).
    shown: Option<(String, String)>,
    /// Everything it defined, with a summary (including values calcs can't use).
    defined: Vec<(String, String)>,
    view: PyView,
}

impl PyOutcome {
    fn new(key: String, (plains, defined): RunValues, view: PyView) -> PyOutcome {
        PyOutcome { key, values: Vec::new(), plains, shown: None, defined, view }
    }

    /// Build `values` in `opts`' separators and the precision code `spec`, unless they are.
    fn show_in(&mut self, opts: &Options, spec: &str) {
        let want = (opts.formats.decimal_format.clone(), spec.to_owned());
        if self.shown.as_ref() == Some(&want) {
            return;
        }
        self.values = self
            .plains
            .iter()
            .filter_map(|(n, p)| Value::from_plain_shown(p, opts, spec).ok().map(|v| (n.clone(), v)))
            .collect();
        self.shown = Some(want);
    }
}

/// What the worker's dependency scan said about a Python source.
#[derive(Debug, Clone, Default)]
pub struct PyNames {
    pub defines: Vec<String>,
    pub reads: Vec<String>,
    pub warnings: Vec<String>,
    pub syntax_error: Option<PyError>,
}

/// The name Hurmet's `format = "…"` statement assigns. It isn't a graph name: the one in
/// force where a cell stands applies to it (ADR-0036).
const FORMAT_VAR: &str = "format";

/// Where each `format = "…"` calc applies ([`Engine::formats_in_force`]).
struct Formats {
    /// The precision code in force at each cell, by id.
    at: HashMap<String, String>,
    /// The code in force after the last cell (live previews use it).
    end: String,
    /// The calcs that assign `format`.
    cells: HashSet<String>,
}

/// The separator styles results can use (ADR-0034), as Hurmet names them.
pub const SEPARATORS: [&str; 6] = ["1,000,000.", "1.000.000,", "1 000 000,", "1 000 000.", "1’000’000.", "1,00,000."];

/// How results show numbers (ADR-0034): Hurmet's separator style and precision code
/// (`h15`: up to 15 significant digits; `f2`: exactly two decimal places).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NumberFormat {
    pub separators: String,
    pub format: String,
}

impl Default for NumberFormat {
    fn default() -> Self {
        NumberFormat { separators: SEPARATORS[0].into(), format: "h15".into() }
    }
}

/// A precision code the settings may set: `h1`–`h15`, `f0`–`f15`, `r1`–`r15`, `e0`–`e15`.
pub fn valid_format(spec: &str) -> bool {
    let mut c = spec.chars();
    matches!(c.next(), Some('h' | 'f' | 'r' | 'e')) && c.as_str().parse::<u8>().is_ok_and(|n| n <= 15) && c.as_str().len() <= 2
}

impl NumberFormat {
    /// `self` with a document's own setting (`attrs.numbers` of its meta cell) over it; values
    /// the engine doesn't know are ignored.
    pub fn with_document(&self, numbers: Option<&serde_json::Value>) -> NumberFormat {
        let mut out = self.clone();
        let Some(n) = numbers else { return out };
        if let Some(s) = n["separators"].as_str().filter(|s| SEPARATORS.contains(s)) {
            out.separators = s.to_owned();
        }
        if let Some(f) = n["format"].as_str().filter(|f| valid_format(f)) {
            out.format = f.to_owned();
        }
        out
    }
}

fn options() -> Options {
    Options {
        unit_aware: UnitAware::Always,
        ..Options::default()
    }
}

/// A prepared calc: its statement, or why it couldn't be prepared.
type Prepared = Result<Statement, String>;

/// Per-document evaluation state: prepared statements and memoized outcomes.
pub struct Engine {
    opts: Options,
    /// Prepared statements by source (sources are cheap to key; most cells don't change).
    prepared: HashMap<String, Prepared>,
    /// Last outcome per calc cell, with the hash of what produced it.
    memo: HashMap<String, (u64, Outcome)>,
    /// The variables after the last run (for live previews).
    vars: Vars,
    /// Statements evaluated by the last [`Engine::run`] (the rest came from the memo).
    pub evaluated: usize,
    /// Python: the worker's scan of each source, last outcome per cell, approved code
    /// ([`crate::trusted_code::code_hash`]s, ADR-0038).
    py_names: HashMap<String, PyNames>,
    py_memo: HashMap<String, PyOutcome>,
    approved: HashSet<String>,
    /// Code cells (by id) whose code this computer hadn't approved when the document was
    /// opened, restored or took a proposal: listed by the page until they're approved.
    unvetted: HashSet<String>,
    /// The job running now: cell id and key (a stale job of an edited cell isn't "running").
    running: Option<(String, String)>,
    /// The running Rust job is waiting on the prelude's build (ADR-0037: setup, not the
    /// cell's run); shown as a note on the running cell.
    preparing: bool,
    /// The running Python job is waiting for its worker to start: the cell shows
    /// [`PyState::Starting`].
    starting: bool,
    /// Is there a Python environment? Is the document trusted to run code?
    pub python_available: bool,
    pub trusted: bool,
    /// The Python environment's label (`env-…`); part of every Python cell's input hash.
    pub env: String,
    /// Is Rust set up (ADR-0006)? Its toolchain and cell format label, for Rust input hashes.
    pub rust_available: bool,
    pub rust_env: String,
    /// The `syn` scan of each Rust source.
    rust_names: HashMap<String, PyNames>,
    /// Evaluating a past version: Python cells don't run.
    pub past: bool,
    /// The app's number display (ADR-0034); a document's meta cell can set its own over it.
    pub numbers: NumberFormat,
    /// `user:<name>@<host>`: who this computer's runs are recorded as.
    pub computed_by: String,
    /// The latest document version (recorded with each run).
    pub doc_version: u64,
    /// Finished runs not yet written to the document's `results/`.
    unstored: Vec<RunRecord>,
    /// Memo misses of the current evaluation.
    missed: Vec<PyKey>,
    /// Stored runs from another Python environment, by cell, keyed by their base hash: shown
    /// when the cell can't run here (ADR-0019).
    foreign: HashMap<String, PyOutcome>,
    /// The runs whose values the Python worker holds now, by cell id: the key of the last
    /// run of that cell in this worker that finished (ADR-0032, ENG-1). A cell reading
    /// another Python cell runs only when the worker holds the run the document shows for it.
    held: HashMap<String, String>,
    /// Cells that must run before a stored or memoized outcome is shown again: Run was
    /// pressed on them (ENG-3), or a cell below needs their values in the worker (ENG-2).
    must_run: HashSet<String>,
    /// Which stored results this installation computed (AGENT-3); everything else is "not
    /// run on this computer".
    pub here: crate::ran_here::Shared,
    /// The document's id, for [`Engine::here`].
    pub doc_id: String,
    /// Symbolic answers by key, and from another environment by base key (ADR-0046 §3).
    sym_answers: HashMap<String, SymAnswer>,
    sym_foreign: HashMap<String, SymAnswer>,
}

/// A Python cell's hashes in one evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PyKey {
    pub id: String,
    /// [`py_input_hash`].
    pub key: String,
    /// [`py_base_hash`].
    pub base: String,
}

impl Default for Engine {
    fn default() -> Self {
        Engine::new()
    }
}

/// One evaluation of the document: what every cell shows, and the Python cells due to run.
pub struct Run {
    pub results: HashMap<String, CellResult>,
    pub jobs: Vec<PyJob>,
    /// Python cells with no outcome for their current inputs, `(cell id, input hash)`: what
    /// to look up in the stored results before anything runs.
    pub missing: Vec<PyKey>,
    /// Every Python cell's input hash, by cell id (whether it had an outcome or not).
    pub keys: HashMap<String, PyKey>,
    /// Python cells whose values a cell due to run needs in the worker, and the worker
    /// doesn't hold from the run the document shows: they must run again first
    /// ([`Engine::evaluate_refilling`]).
    pub refill: Vec<String>,
    /// `symbolic(…)` calcs whose answer isn't known: for the worker (ADR-0046 §3).
    pub sym_jobs: Vec<SymJob>,
}

/// What changes a symbolic answer's key: bump it when the request's tree or the answer's
/// form changes (ADR-0046 §3; as `RESULT_FORMAT` for code cells).
pub const SYMBOLIC_FORMAT: &str = "symbolic-1";

/// A `symbolic(…)` request for the worker (ADR-0046 §3).
#[derive(Debug, Clone)]
pub struct SymJob {
    pub id: String,
    /// [`sym_hashes`]: the request and the Python environment; without it.
    pub key: String,
    pub base: String,
    pub request: cruncha_eval::symbolic::Request,
}

/// A symbolic answer: the calc expression, or why there is none; and its numeric check,
/// once made where the calc stands.
#[derive(Debug, Clone)]
struct SymAnswer {
    answer: Result<String, String>,
    check: Option<Option<String>>,
    /// Worked out with another Python environment (another SymPy).
    other_env: bool,
}

/// What `symbolic(…)` gives a calc in one evaluation.
enum SymStep {
    /// The calc with the answer in the call's place, the call shown as mathematics, and a
    /// warning (the numeric check, another environment).
    /// `literal`: the answer has no names (`[-2; 2]`), so its echo would only repeat it.
    Ready { source: String, op_tex: Option<String>, warnings: Vec<String>, literal: bool },
    Pending,
    Failed(String),
}

/// "Error. the answer has erf" as "Error. The answer has erf": SymPy's side words a reason
/// as a clause. Applied when shown, so a stored answer reads the same.
fn sentence(e: &str) -> String {
    match e.strip_prefix("Error. ") {
        Some(rest) => {
            let mut c = rest.chars();
            match c.next() {
                Some(f) => format!("Error. {}{}", f.to_uppercase(), c.as_str()),
                None => e.to_owned(),
            }
        }
        None => e.to_owned(),
    }
}

/// A symbolic request's key and its key without the environment (ADR-0019's split).
pub fn sym_hashes(req: &cruncha_eval::symbolic::Request, env: &str) -> (String, String) {
    use sha2::{Digest, Sha256};
    let body = format!(
        "{SYMBOLIC_FORMAT}\n{}\n{}",
        canonical_json(&req.tree),
        canonical_json(&serde_json::to_value(&req.quantities).unwrap_or_default())
    );
    let hex = |s: &str| Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>();
    (hex(&format!("{body}\n{env}")), hex(&body))
}

impl Engine {
    pub fn new() -> Engine {
        Engine {
            opts: options(),
            prepared: HashMap::new(),
            memo: HashMap::new(),
            vars: Vars::new(),
            evaluated: 0,
            py_names: HashMap::new(),
            py_memo: HashMap::new(),
            approved: HashSet::new(),
            unvetted: HashSet::new(),
            running: None,
            preparing: false,
            starting: false,
            python_available: false,
            trusted: false,
            env: String::new(),
            rust_available: false,
            rust_env: String::new(),
            rust_names: HashMap::new(),
            past: false,
            numbers: NumberFormat::default(),
            computed_by: String::new(),
            doc_version: 0,
            unstored: Vec::new(),
            missed: Vec::new(),
            foreign: HashMap::new(),
            held: HashMap::new(),
            must_run: HashSet::new(),
            here: Default::default(),
            doc_id: String::new(),
            sym_answers: HashMap::new(),
            sym_foreign: HashMap::new(),
        }
    }

    fn prepare(&mut self, source: &str) -> &Prepared {
        if self.prepared.len() > 20_000 {
            self.prepared.clear();
        }
        let opts = &self.opts;
        self.prepared
            .entry(source.to_owned())
            .or_insert_with(|| cruncha_eval::prepare(source, opts).map_err(|e| e.to_string()))
    }

    /// The names a calc source defines and reads (empty if it doesn't prepare).
    pub fn names(&mut self, source: &str) -> (Vec<String>, Vec<String>) {
        match self.prepare(source.trim()) {
            Ok(s) => (s.defines.clone(), s.reads.clone()),
            Err(_) => (Vec::new(), Vec::new()),
        }
    }

    /// Record the worker's scan of a Python source.
    pub fn set_py_names(&mut self, source: &str, names: PyNames) {
        if self.py_names.len() > 5_000 {
            self.py_names.clear();
        }
        self.py_names.insert(source.to_owned(), names);
    }

    /// The worker's scan of a Python source, if it has one.
    /// A Rust source's names (scanned here, with `syn`; cached by source).
    pub fn rust_names(&mut self, source: &str) -> &PyNames {
        if !self.rust_names.contains_key(source) {
            let n = cruncha_kernel_rs::scan::scan(source);
            let names = PyNames {
                defines: n.defines,
                reads: n.reads,
                syntax_error: n.syntax_error.map(|(message, line)| cruncha_kernel_py::PyError {
                    kind: "SyntaxError".into(),
                    message,
                    line,
                    traceback: String::new(),
                }),
                ..Default::default()
            };
            self.rust_names.insert(source.to_owned(), names);
        }
        &self.rust_names[source]
    }

    pub fn py_names(&self, source: &str) -> Option<&PyNames> {
        self.py_names.get(source)
    }

    /// Python sources that haven't been scanned yet.
    pub fn unscanned<'a>(&self, cells: &'a [Cell]) -> Vec<&'a str> {
        let mut v: Vec<&str> = cells
            .iter()
            .filter(|c| c.kind == CellKind::Python && !self.py_names.contains_key(&c.source))
            .map(|c| c.source.as_str())
            .collect();
        v.dedup();
        v
    }

    /// Allow these cells' current code to run (Run, creating or trusting the document).
    /// Returns the code hashes approved, for this computer's list (ADR-0038).
    pub fn approve<'a>(&mut self, cells: impl IntoIterator<Item = &'a Cell>) -> Vec<String> {
        let mut out = Vec::new();
        for c in cells {
            if matches!(c.kind, CellKind::Python | CellKind::Rust) {
                let h = crate::trusted_code::code_hash(c.kind, &c.source);
                self.approved.insert(h.clone());
                self.unvetted.remove(&c.id);
                out.push(h);
            }
        }
        out
    }

    /// Allow code this computer approved before (its hashes, from `trusted_code.rs`).
    pub fn approve_codes(&mut self, hashes: impl IntoIterator<Item = String>) {
        self.approved.extend(hashes);
    }

    /// Is this code cell's current code approved?
    pub fn is_approved(&self, c: &Cell) -> bool {
        self.approved.contains(&crate::trusted_code::code_hash(c.kind, &c.source))
    }

    /// Mark the code cells among `cells` whose code isn't approved as new or changed since
    /// this computer last ran the document (they wait for Run, and the page lists them).
    pub fn mark_unvetted<'a>(&mut self, cells: impl IntoIterator<Item = &'a Cell>) {
        for c in cells {
            if matches!(c.kind, CellKind::Python | CellKind::Rust) && !self.is_approved(c) {
                self.unvetted.insert(c.id.clone());
            }
        }
    }

    /// The cells of `cells` still marked by [`Engine::mark_unvetted`] (not approved since).
    pub fn unvetted(&self, cells: &[Cell]) -> Vec<String> {
        cells
            .iter()
            .filter(|c| self.unvetted.contains(&c.id) && !self.is_approved(c))
            .map(|c| c.id.clone())
            .collect()
    }

    /// Run these cells again even if nothing changed (Run on a cell that already ran): until
    /// they have run, neither their memo nor a stored result stands for them (ENG-3).
    pub fn rerun(&mut self, ids: &[String]) {
        for id in ids {
            self.py_memo.remove(id);
            self.must_run.insert(id.clone());
        }
    }

    /// The worker restarted (↻ Restart): every Python value is recomputed. A cell the user
    /// stopped keeps its "stopped" outcome, so a cell that never ends doesn't start again by
    /// itself; it runs on Run (ADR-0038).
    pub fn python_restarted(&mut self) {
        self.py_memo.retain(|_, o| o.view.state == PyState::Interrupted);
        self.python_lost();
    }

    /// The worker is gone (killed, crashed): it holds no values, so a cell reading another
    /// Python cell's value makes that cell run again first ([`Engine::evaluate_refilling`],
    /// ADR-0032 ENG-2). What the document shows stays.
    pub fn python_lost(&mut self) {
        self.held.clear();
        self.running = None;
        self.starting = false;
    }

    /// [`Engine::evaluate`], then again while a cell due to run needs an upstream Python
    /// cell to run first in the worker ([`Run::refill`]): those are marked to run, and come
    /// back as jobs (ENG-2). The run loop and the last step of the stored-results lookup use
    /// this; the lookup's rounds use plain `evaluate`, so a downstream cell that is then
    /// found in the store doesn't make its upstream run.
    pub fn evaluate_refilling(&mut self, cells: &[Cell]) -> Run {
        let mut run = self.evaluate(cells);
        for _ in 0..cells.len() {
            let new: Vec<String> = run.refill.iter().filter(|id| !self.must_run.contains(*id)).cloned().collect();
            if new.is_empty() {
                break;
            }
            self.must_run.extend(new);
            run = self.evaluate(cells);
        }
        run
    }

    pub fn set_running(&mut self, job: Option<&PyJob>) {
        self.running = job.map(|j| (j.id.clone(), j.key.clone()));
        self.preparing = false;
        self.starting = false;
    }

    /// Whether a code cell is running now (its loop holds the worker).
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// The running Python job waits while its worker starts.
    pub fn set_starting(&mut self, starting: bool) {
        self.starting = starting;
    }

    /// The running Rust job waits while the prelude is built (ADR-0037).
    pub fn set_preparing(&mut self, preparing: bool) {
        self.preparing = preparing;
    }

    /// The plain values and summaries of what a run defined. The calc values are built from
    /// them where the cell stands ([`PyOutcome::show_in`]).
    fn values_of(defines: &[Defined]) -> RunValues {
        let mut plains = Vec::new();
        let mut defined = Vec::new();
        for d in defines {
            defined.push((d.name.clone(), d.summary.clone()));
            if let Ok(p) = serde_json::from_value::<Plain>(d.plain.clone()) {
                plains.push((d.name.clone(), p));
            }
        }
        (plains, defined)
    }

    /// Store the outcome of a job.
    pub fn record(&mut self, job: &PyJob, result: Result<RunResult, String>) {
        let mut values = (Vec::new(), Vec::new());
        let view = match result {
            Ok(r) => {
                values = Self::values_of(&r.defines);
                let view = PyView {
                    state: match r.status {
                        Status::Done => PyState::Done,
                        Status::Error => PyState::Error,
                        Status::Interrupted => PyState::Interrupted,
                    },
                    note: None,
                    ms: Some(r.ms),
                    stdout: r.stdout,
                    stderr: r.stderr,
                    outputs: r.outputs.iter().map(OutputView::from).collect(),
                    error: r.error,
                    stored: None,
                };
                // Kept for the document (ADR-0018). An interrupted run says nothing about
                // its inputs, and a past version never runs.
                if r.status != Status::Interrupted && !self.past {
                    self.unstored.push(RunRecord {
                        cell_id: job.id.clone(),
                        input_hash: job.key.clone(),
                        base_hash: Some(job.base.clone()),
                        status: if r.status == Status::Done { RunStatus::Done } else { RunStatus::Error },
                        values: serde_json::to_value(&r.defines).unwrap_or_default(),
                        outputs: serde_json::to_value(&view.outputs).unwrap_or_default(),
                        stdout: view.stdout.clone(),
                        stderr: view.stderr.clone(),
                        error: view.error.as_ref().and_then(|e| serde_json::to_string(e).ok()),
                        duration_ms: r.ms.max(0.0).round() as u64,
                        env: self.env.clone(),
                        computed_at_us: std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(0, |d| d.as_micros() as i64),
                        computed_by: self.computed_by.clone(),
                        doc_version: self.doc_version,
                    });
                }
                view
            }
            Err(e) => PyView::state(PyState::Error, Some(e)),
        };
        // The worker keeps what a finished Python run defined, with its key; a run that
        // didn't finish dropped the cell's old values (worker `run`), and a refused request
        // (an `Err`) leaves them unknown.
        if job.kind == CellKind::Python {
            if view.state == PyState::Done && view.note.is_none() {
                self.held.insert(job.id.clone(), job.key.clone());
            } else {
                self.held.remove(&job.id);
            }
        }
        self.must_run.remove(&job.id);
        // It ran, so its code is approved (it re-runs on its own when its inputs change,
        // also after a worker restart). Only approved code is ever a job.
        self.approved.insert(crate::trusted_code::code_hash(job.kind, &job.request.source));
        self.unvetted.remove(&job.id);
        self.py_memo.insert(
            job.id.clone(),
            PyOutcome::new(job.key.clone(), values, view),
        );
        if self.running.as_ref().is_some_and(|(id, _)| *id == job.id) {
            self.running = None;
        }
    }

    /// What `symbolic(…)` in `source` gives this evaluation (ADR-0046 §2, §3): the stored or
    /// remembered answer in the call's place, a job for the worker, or why there is none.
    fn symbolic_step(
        &mut self,
        id: &str,
        source: &str,
        call: std::ops::Range<usize>,
        inner: std::ops::Range<usize>,
        vars: &Vars,
        jobs: &mut Vec<SymJob>,
    ) -> SymStep {
        let inner_src = &source[inner];
        let req = match cruncha_eval::symbolic::request(inner_src, vars, &self.opts) {
            Ok(r) => r,
            Err(e) => return SymStep::Failed(format!("Error. {e}")),
        };
        let (key, base) = sym_hashes(&req, &self.env);
        let foreign = !self.sym_answers.contains_key(&key) && self.sym_foreign.contains_key(&base) && (self.past || !self.python_available);
        let slot = if foreign { self.sym_foreign.get_mut(&base) } else { self.sym_answers.get_mut(&key) };
        let Some(found) = slot else {
            self.missed.push(PyKey { id: id.to_owned(), key: key.clone(), base: base.clone() });
            if self.past || !self.python_available {
                return SymStep::Failed(
                    "Error. The symbolic result isn't available on this computer: it is worked out by SymPy, which needs Python set up.".into(),
                );
            }
            if !jobs.iter().any(|j| j.key == key) {
                jobs.push(SymJob { id: id.to_owned(), key, base, request: req });
            }
            return SymStep::Pending;
        };
        let expr = match &found.answer {
            Ok(e) => e.clone(),
            Err(e) => return SymStep::Failed(sentence(e)),
        };
        let check = match &found.check {
            Some(c) => c.clone(),
            None => {
                let c = cruncha_eval::symbolic::verify(&req, inner_src, &expr, vars);
                found.check = Some(c.clone());
                c
            }
        };
        let mut warnings: Vec<String> = check.into_iter().collect();
        if found.other_env || foreign {
            warnings.push("This symbolic result was worked out with another Python environment (another SymPy).".into());
        }
        let literal = cruncha_eval::prepare(&format!("literal = ({expr}) = ?"), &self.opts).is_ok_and(|s| s.reads.is_empty());
        // The whole right-hand side needs no parentheses: `V(x, w) = w × x`.
        let (before, after) = (source[..call.start].trim_end(), source[call.end..].trim_start());
        let whole = before.ends_with('=') && (after.is_empty() || after.starts_with('='));
        let piece = if whole { expr } else { format!("({expr})") };
        let rewritten = format!("{}{piece}{}", &source[..call.start], &source[call.end..]);
        let op_tex = cruncha_lang::parse_calc(&source[..call.end], &Default::default())
            .ok()
            .map(|c| c.tex.replace(['〖', '〗'], ""));
        SymStep::Ready { source: rewritten, op_tex, warnings, literal }
    }

    /// The worker's answer to a symbolic request (ADR-0046 §3): kept for this session, and,
    /// when it is SymPy's (an answer or its refusal, not a worker that failed), for the
    /// document's stored results.
    pub fn record_symbolic(&mut self, job: &SymJob, outcome: Result<serde_json::Value, String>, ms: u64) {
        let (answer, keep) = match outcome {
            Ok(h) => match h.get("error").and_then(serde_json::Value::as_str) {
                Some(e) => (Err(format!("Error. {e}")), true),
                None => match cruncha_eval::symbolic::source(&h["tree"], &job.request) {
                    Ok(s) => (Ok(s), true),
                    Err(e) => (Err(format!("Error. {e}")), true),
                },
            },
            Err(e) => (Err(format!("Error. The symbolic result couldn't be worked out: {e}")), false),
        };
        if keep && !self.past {
            self.unstored.push(RunRecord {
                cell_id: job.id.clone(),
                input_hash: job.key.clone(),
                base_hash: Some(job.base.clone()),
                status: if answer.is_ok() { RunStatus::Done } else { RunStatus::Error },
                values: serde_json::json!({ "symbolic": answer.as_ref().ok() }),
                outputs: serde_json::json!([]),
                stdout: String::new(),
                stderr: String::new(),
                error: answer.as_ref().err().cloned(),
                duration_ms: ms,
                env: self.env.clone(),
                computed_at_us: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_micros() as i64),
                computed_by: self.computed_by.clone(),
                doc_version: self.doc_version,
            });
        }
        self.sym_answers.insert(job.key.clone(), SymAnswer { answer, check: None, other_env: false });
    }

    /// A stored row that is a symbolic answer (its `values` an object with `symbolic`).
    fn sym_answer_of(&self, r: &RunRecord) -> Option<SymAnswer> {
        let v = r.values.as_object()?.get("symbolic")?;
        let answer = match v.as_str() {
            Some(s) => Ok(s.to_owned()),
            None => Err(r.error.clone().unwrap_or_else(|| "Error. The symbolic result couldn't be worked out.".into())),
        };
        Some(SymAnswer { answer, check: None, other_env: r.env != self.env })
    }

    /// Queue a run to be stored, as [`Engine::record`] does.
    #[cfg(test)]
    pub fn push_unstored_for_tests(&mut self, r: RunRecord) {
        self.unstored.push(r);
    }

    /// Finished runs to write to the document's stored results (and forget here).
    pub fn take_unstored(&mut self) -> Vec<RunRecord> {
        std::mem::take(&mut self.unstored)
    }

    /// A stored run as an outcome, keyed by `key`.
    fn outcome_of(&self, r: RunRecord, key: String) -> PyOutcome {
        // Run here only if this installation stored this very row (AGENT-3): the row's own
        // `computed_by` is whatever its writer put there.
        let elsewhere = !self.here.lock().unwrap().contains(&self.doc_id, &r);
        let defines: Vec<Defined> = serde_json::from_value(r.values).unwrap_or_default();
        // A stored row is data from wherever the document has been: checked as a fresh run's
        // answer is (ADR-0032 SBX-6, ADR-0017-1).
        let outputs = checked_views(serde_json::from_value(r.outputs).unwrap_or_default());
        let (mut stdout, mut stderr) = (r.stdout, r.stderr);
        cruncha_kernel_py::limits::cut(&mut stdout, cruncha_kernel_py::limits::MAX_STREAM, "stdout");
        cruncha_kernel_py::limits::cut(&mut stderr, cruncha_kernel_py::limits::MAX_STREAM, "stderr");
        let error = r.error.and_then(|e| serde_json::from_str::<PyError>(&e).ok()).map(|mut e| {
            cruncha_kernel_py::limits::cut(&mut e.message, cruncha_kernel_py::limits::MAX_ERROR, "message");
            cruncha_kernel_py::limits::cut(&mut e.traceback, cruncha_kernel_py::limits::MAX_ERROR, "traceback");
            e
        });
        let values = Self::values_of(&defines);
        let other_env = r.env != self.env;
        let view = PyView {
            state: match r.status {
                RunStatus::Done => PyState::Done,
                RunStatus::Error => PyState::Error,
                RunStatus::Interrupted => PyState::Interrupted,
            },
            note: None,
            ms: Some(r.duration_ms as f64),
            stdout,
            stderr,
            outputs,
            error,
            stored: Some(StoredFrom { by: r.computed_by, at_us: r.computed_at_us, env: r.env, elsewhere, other_env }),
        };
        PyOutcome::new(key, values, view)
    }

    /// Use stored runs (ADR-0018) as the outcomes of cells whose input hash they match, as if
    /// they had run. `cells` gives each cell's source. Returns how many were used. A stored
    /// run's values are data: nothing runs, and trust isn't needed to show them.
    pub fn use_stored(&mut self, cells: &[Cell], runs: Vec<RunRecord>) -> usize {
        let source: HashMap<&str, &str> = cells.iter().map(|c| (c.id.as_str(), c.source.as_str())).collect();
        let mut used = 0;
        for r in runs {
            if !source.contains_key(r.cell_id.as_str()) { continue }
            if let Some(a) = self.sym_answer_of(&r) {
                self.sym_answers.insert(r.input_hash.clone(), a);
                used += 1;
                continue;
            }
            let (id, key) = (r.cell_id.clone(), r.input_hash.clone());
            let o = self.outcome_of(r, key);
            self.py_memo.insert(id, o);
            used += 1;
        }
        used
    }

    /// Keep stored runs from another Python environment (found by their base hash,
    /// ADR-0019). They are shown only while their cell can't run here. Returns how many.
    pub fn use_foreign(&mut self, cells: &[Cell], runs: Vec<RunRecord>) -> usize {
        let source: HashMap<&str, &str> = cells.iter().map(|c| (c.id.as_str(), c.source.as_str())).collect();
        let mut used = 0;
        for r in runs {
            let (true, Some(base)) = (source.contains_key(r.cell_id.as_str()), r.base_hash.clone()) else { continue };
            if let Some(a) = self.sym_answer_of(&r) {
                self.sym_foreign.insert(base, a);
                used += 1;
                continue;
            }
            let id = r.cell_id.clone();
            let o = self.outcome_of(r, base);
            self.foreign.insert(id, o);
            used += 1;
        }
        used
    }

    /// A fresh engine for evaluating a past version: this one's Python scans, environment and
    /// identity, no memo, and nothing runs.
    pub fn for_past(&self) -> Engine {
        let mut e = Engine::new();
        e.py_names = self.py_names.clone();
        e.env = self.env.clone();
        e.computed_by = self.computed_by.clone();
        e.here = self.here.clone();
        e.doc_id = self.doc_id.clone();
        e.python_available = self.python_available;
        e.rust_available = self.rust_available;
        e.rust_env = self.rust_env.clone();
        e.trusted = self.trusted;
        e.numbers = self.numbers.clone();
        e.past = true;
        e
    }

    /// Is a code cell allowed to run on its own? Only approved code: a stored result for the
    /// source (which anyone who had the document could write) isn't an approval (ADR-0038).
    fn may_run(&self, c: &Cell) -> bool {
        self.is_approved(c)
    }

    /// Evaluate every calc cell of `cells` (document order) and return their results by id.
    pub fn run(&mut self, cells: &[Cell]) -> HashMap<String, CellResult> {
        self.evaluate(cells).results
    }

    /// Evaluate the document: calcs run, Python cells come from their last outcome, and the
    /// Python cells that are due are returned as jobs (in dependency order).
    /// The dependency graph of `cells`: calcs from their prepared statements, Python cells
    /// from the worker's scan, other cells from their stored names.
    pub fn graph(&mut self, cells: &[Cell]) -> Graph {
        // Graph nodes: calcs from their prepared statements, Python cells from the worker's
        // scan (when there is one), other cells from their stored names.
        let mut nodes = Vec::with_capacity(cells.len());
        for c in cells {
            let (defines, reads) = match c.kind {
                CellKind::Calc => self.names(&c.source),
                CellKind::Python => match self.py_names.get(&c.source) {
                    Some(n) => (n.defines.clone(), n.reads.clone()),
                    None => (c.defines.clone(), c.reads.clone()),
                },
                CellKind::Rust => {
                    let n = self.rust_names(&c.source);
                    (n.defines.clone(), n.reads.clone())
                }
                _ => (c.defines.clone(), c.reads.clone()),
            };
            nodes.push(Node {
                id: c.id.clone(),
                defines,
                reads,
            });
        }
        // A calc's `format = "…"` applies from where it stands to the next one (ADR-0036): it
        // isn't a name of the graph, so several are not duplicates, and the format in force
        // reaches each cell by position ([`Engine::formats_in_force`]), not by an edge.
        for (n, c) in nodes.iter_mut().zip(cells) {
            if c.kind == CellKind::Calc {
                n.defines.retain(|d| d != FORMAT_VAR);
            }
        }
        Graph::new(nodes)
    }

    /// The precision code in force at each cell of `cells` (document order), and at the end
    /// (ADR-0036): `start` (the document's setting, else the app's) until the first
    /// `format = "…"` calc, then each one's code until the next. A format calc itself is shown
    /// under the code before it. One whose code isn't valid shows its error and changes nothing.
    fn formats_in_force(&mut self, cells: &[Cell], start: &str) -> Formats {
        let mut at = HashMap::with_capacity(cells.len());
        let mut format_cells = HashSet::new();
        let mut now = start.to_owned();
        for c in cells {
            at.insert(c.id.clone(), now.clone());
            if c.kind != CellKind::Calc {
                continue;
            }
            let stmt = match self.prepare(c.source.trim()) {
                Ok(s) if s.defines.iter().any(|d| d == FORMAT_VAR) => s.clone(),
                _ => continue,
            };
            format_cells.insert(c.id.clone());
            if stmt.defines.len() != 1 {
                continue;
            }
            let o = cruncha_eval::evaluate(&stmt, &Vars::new(), &self.opts);
            if o.error.is_some() {
                continue;
            }
            if let Some(spec) = o.values.iter().find(|(n, _)| n == FORMAT_VAR).and_then(|(_, v)| v.as_str()) {
                now = spec.to_owned();
            }
        }
        Formats { at, end: now, cells: format_cells }
    }

    /// Evaluate `cells` as if they were the document (a proposal applied), without touching
    /// the memoized state the document's own results come from. Python cells aren't run:
    /// changed ones show as not calculated, unchanged ones keep their last outcome.
    pub fn what_if(&mut self, cells: &[Cell]) -> HashMap<String, CellResult> {
        let memo = std::mem::take(&mut self.memo);
        let vars = self.vars.clone();
        let py_memo = self.py_memo.clone();
        let evaluated = self.evaluated;
        let results = self.evaluate(cells).results;
        self.memo = memo;
        self.vars = vars;
        self.py_memo = py_memo;
        self.evaluated = evaluated;
        results
    }

    pub fn evaluate(&mut self, cells: &[Cell]) -> Run {
        self.evaluated = 0;
        self.missed.clear();
        let graph = self.graph(cells);
        let cell_of: HashMap<&str, &Cell> = cells.iter().map(|c| (c.id.as_str(), c)).collect();
        let kind_of: HashMap<&str, CellKind> = cells.iter().map(|c| (c.id.as_str(), c.kind)).collect();

        // How this version shows numbers: its own setting over the app's (ADR-0034). New
        // separators re-prepare every calc (their typeset lines echo numbers); the places are
        // the starting `format`, which every calc's memo key includes.
        let meta = cells.iter().find(|c| c.kind == CellKind::Meta).and_then(|c| c.attrs.get("numbers"));
        let numbers = self.numbers.with_document(meta);
        if self.opts.formats.decimal_format != numbers.separators {
            self.opts.formats.decimal_format = numbers.separators.clone();
            self.prepared.clear();
            self.memo.clear();
        }
        let Formats { at: format_at, end: format_at_end, cells: format_cells } =
            self.formats_in_force(cells, &numbers.format);
        let mut vars = Vars::new();
        let mut out = HashMap::new();
        let mut jobs = Vec::new();
        let mut sym_jobs: Vec<SymJob> = Vec::new();
        let mut live: HashSet<String> = HashSet::new();
        // Python cells that will produce values later (queued or running) / their keys.
        let mut py_pending: HashSet<String> = HashSet::new();
        let mut py_keys: HashMap<String, PyKey> = HashMap::new();
        // Names defined in Python whose values calcs can't use, with what they are.
        let mut opaque: HashMap<String, String> = HashMap::new();
        // Upstream Python cells the worker must run again first ([`Run::refill`]).
        let mut refill: Vec<String> = Vec::new();
        let order: Vec<String> = graph.order().map(str::to_owned).collect();
        for id in &order {
            let node = graph
                .nodes()
                .iter()
                .find(|n| &n.id == id)
                .expect("graph node for every cell");
            let cell = cell_of[id.as_str()];
            // The `format` in force where this cell stands (ADR-0036): its results, and the
            // values it defines, are shown in it; every calc's memo key includes it.
            vars.set_format(&format_at[id.as_str()]);
            let issues = graph.issues(id);
            let mut warnings: Vec<String> = issues
                .iter()
                .filter(|i| !i.is_error())
                .map(Issue::to_string)
                .collect();
            // Built-in names a definition replaces in every calc that reads it (ADR-0022).
            for (name, what) in SHADOWED {
                if node.defines.iter().any(|d| d == name) {
                    warnings.push(format!("{name} here is this document's value, not {what}"));
                }
            }
            let several = (cell.kind == CellKind::Calc).then(|| several_statements(&cell.source)).flatten();
            if let Some(w) = &several {
                warnings.push(w.clone());
            }
            let mut defines = node.defines.clone();
            if format_cells.contains(id) {
                defines.insert(0, FORMAT_VAR.to_string());
            }
            let mut result = CellResult {
                defines,
                reads: node
                    .reads
                    .iter()
                    .filter(|r| *r != FORMAT_VAR)
                    .cloned()
                    .collect(),
                ..CellResult::default()
            };
            match cell.kind {
                CellKind::Calc => {}
                CellKind::Python | CellKind::Rust => {
                    live.insert(id.clone());
                    if let Some(n) = self.py_names.get(&cell.source).filter(|_| cell.kind == CellKind::Python) {
                        warnings.extend(n.warnings.iter().cloned());
                    }
                    result.warnings = warnings;
                    self.python_cell(
                        cell,
                        &graph,
                        issues,
                        &cell_of,
                        &mut vars,
                        &mut result,
                        &mut jobs,
                        &mut py_pending,
                        &mut py_keys,
                        &mut opaque,
                        &mut refill,
                    );
                    out.insert(id.clone(), result);
                    continue;
                }
                _ => {
                    // Other cells take part in the graph but don't run yet.
                    if !node.defines.is_empty() {
                        result.error = Some("these cells can't run yet".to_string());
                        out.insert(id.clone(), result);
                    }
                    continue;
                }
            }
            live.insert(id.clone());
            result.warnings = warnings;
            let source = cell.source.trim();
            if source.is_empty() {
                out.insert(id.clone(), result);
                continue;
            }
            if let Some(e) = issues.iter().find(|i| i.is_error()) {
                result.error = Some(e.to_string());
                out.insert(id.clone(), result);
                continue;
            }
            // Inputs from cells that haven't produced a usable value.
            if let Some(blocked) =
                self.unavailable(node, &graph, &kind_of, &vars, &py_pending, &opaque, &out)
            {
                match blocked {
                    Blocked::Pending => result.pending = true,
                    Blocked::Because(e) => result.error = Some(e),
                    // Shown as the calc's error in the editor; the report says NOT CALCULATED.
                    Blocked::NotRun(e) => {
                        result.not_calculated = Some(e.clone());
                        result.error = Some(e);
                    }
                }
                out.insert(id.clone(), result);
                continue;
            }
            // `symbolic(…)` (ADR-0046 §2): the answer, worked out by the worker and kept with
            // the document, takes the call's place before the calc is evaluated.
            let mut sym_tex: Option<(String, bool)> = None;
            let rewritten = match cruncha_eval::symbolic::span(source) {
                None => None,
                Some((call, inner)) => match self.symbolic_step(id, source, call, inner, &vars, &mut sym_jobs) {
                    SymStep::Ready { source, op_tex, warnings, literal } => {
                        result.warnings.extend(warnings);
                        sym_tex = op_tex.map(|t| (t, literal));
                        Some(source)
                    }
                    SymStep::Pending => {
                        result.pending = true;
                        out.insert(id.clone(), result);
                        continue;
                    }
                    SymStep::Failed(e) => {
                        result.not_calculated = Some(e.clone());
                        result.error = Some(e);
                        out.insert(id.clone(), result);
                        continue;
                    }
                },
            };
            let source = rewritten.as_deref().unwrap_or(source);
            let stmt = match self.prepare(source) {
                Ok(s) => s.clone(),
                Err(e) => {
                    (result.error, result.written_out) = prepare_error(e);
                    out.insert(id.clone(), result);
                    continue;
                }
            };
            let lints = cruncha_eval::lints(source, &stmt);
            // With no names and no selector, the only lint is "x isn't calculated, so it's not
            // defined": the calc computed nothing (REP-1).
            let no_selector = (stmt.defines.is_empty() && stmt.display == cruncha_eval::Display::None)
                .then(|| lints.first().cloned())
                .flatten();
            result.warnings.extend(lints);
            result.not_calculated = several.or(no_selector);
            let key = input_hash(source, &stmt, &vars);
            let outcome = match self.memo.get(id) {
                Some((h, o)) if *h == key => o.clone(),
                _ => {
                    self.evaluated += 1;
                    let o = cruncha_eval::evaluate(&stmt, &vars, &self.opts);
                    self.memo.insert(id.clone(), (key, o.clone()));
                    o
                }
            };
            for (name, value) in &outcome.values {
                vars.insert(name.clone(), value.clone());
            }
            result.values = value_views(&outcome.values);
            result.tex = outcome.tex;
            if let Some((op, literal)) = sym_tex {
                result.tex = with_operation(&op, &result.tex, literal);
            }
            result.text = outcome.result;
            result.chart = outcome.chart;
            result.check = outcome.check;
            result.error = outcome.error.map(|e| clean_message(&e));
            // An integral or derivative short of its tolerance (ADR-0046 §1).
            result.warnings.extend(outcome.warnings);
            if is_test(source) && result.check.is_none() && result.error.is_none() {
                result.error = Some(TEST_NEEDS_COMPARISON.into());
            }
            out.insert(id.clone(), result);
        }
        self.memo.retain(|id, _| live.contains(id));
        self.py_memo.retain(|id, _| live.contains(id));
        // A preview doesn't know where its calc stands; it gets the format at the end.
        vars.set_format(&format_at_end);
        self.vars = vars;
        Run { results: out, jobs, missing: std::mem::take(&mut self.missed), keys: py_keys, refill, sym_jobs }
    }

    /// Why a cell can't use its inputs yet, if it can't. `done` holds the results of the cells
    /// above, so an input from a code cell that failed says so, for a past version as for the
    /// latest (REP-15).
    #[allow(clippy::too_many_arguments)]
    fn unavailable(
        &self,
        node: &Node,
        graph: &Graph,
        kind_of: &HashMap<&str, CellKind>,
        vars: &Vars,
        py_pending: &HashSet<String>,
        opaque: &HashMap<String, String>,
        done: &HashMap<String, CellResult>,
    ) -> Option<Blocked> {
        for name in &node.reads {
            let Some(definer) = graph.definer(name) else {
                continue;
            };
            match kind_of.get(definer) {
                Some(k @ (CellKind::Python | CellKind::Rust)) => {
                    if vars.contains(name) {
                        continue;
                    }
                    if py_pending.contains(definer) {
                        return Some(Blocked::Pending);
                    }
                    let lang = if *k == CellKind::Rust { "Rust" } else { "Python" };
                    if let Some(what) = opaque.get(name) {
                        return Some(Blocked::Because(format!(
                            "{name} is a {lang} {what}; calcs can use numbers, quantities, vectors, matrices and frames"
                        )));
                    }
                    let available = if *k == CellKind::Rust { self.rust_available } else { self.python_available };
                    let upstream = done.get(definer).and_then(|r| r.python.as_ref()).map(|p| p.state);
                    let why = if matches!(upstream, Some(PyState::Error | PyState::Blocked | PyState::Interrupted)) {
                        // Its cell ran (or was stopped) and has no value: the same words for
                        // a past version as for the latest.
                        "it hasn't run successfully"
                    } else if self.past {
                        "its cell has no stored result for this version"
                    } else if !available {
                        if *k == CellKind::Rust { "Rust isn't set up yet" } else { "Python isn't set up yet" }
                    } else if !self.trusted {
                        "this document isn't trusted to run code"
                    } else {
                        "it hasn't run successfully"
                    };
                    return Some(Blocked::NotRun(format!(
                        "{name} comes from a {lang} cell; {why}"
                    )));
                }
                Some(CellKind::Calc) | None => {}
                Some(_) => {
                    return Some(Blocked::NotRun(format!(
                        "{name} comes from a cell that can't run yet"
                    )));
                }
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn python_cell(
        &mut self,
        cell: &Cell,
        graph: &Graph,
        issues: &[Issue],
        cell_of: &HashMap<&str, &Cell>,
        vars: &mut Vars,
        result: &mut CellResult,
        jobs: &mut Vec<PyJob>,
        py_pending: &mut HashSet<String>,
        py_keys: &mut HashMap<String, PyKey>,
        opaque: &mut HashMap<String, String>,
        refill: &mut Vec<String>,
    ) {
        let id = cell.id.as_str();
        let set = |r: &mut CellResult, state, note: Option<String>| {
            r.python = Some(PyView::state(state, note))
        };
        if cell.source.trim().is_empty() {
            return;
        }
        // Its values are shown as a calc's would be here: the document's separators and the
        // `format` in force where the cell stands (ADR-0034, ADR-0036; ENG-5).
        let spec = vars.get(FORMAT_VAR).and_then(Value::as_str).unwrap_or("h15").to_owned();
        for o in [self.py_memo.get_mut(id), self.foreign.get_mut(id)].into_iter().flatten() {
            o.show_in(&self.opts, &spec);
        }
        let names = if cell.kind == CellKind::Rust { self.rust_names.get(&cell.source) } else { self.py_names.get(&cell.source) };
        if let Some(e) = names.and_then(|n| n.syntax_error.clone()) {
            result.error = Some(format!(
                "{}: {} (line {})",
                e.kind,
                e.message,
                e.line.unwrap_or(0)
            ));
            let mut v = PyView::state(PyState::Error, None);
            v.error = Some(e);
            result.python = Some(v);
            return;
        }
        if let Some(e) = issues.iter().find(|i| i.is_error()) {
            result.error = Some(e.to_string());
            return set(result, PyState::Blocked, Some(e.to_string()));
        }
        // Inputs: calc values (sent along) and Python values (already in the worker).
        let mut parts: Vec<(String, String)> = Vec::with_capacity(result.reads.len());
        // The same, with upstream Python cells' base hashes (ADR-0019).
        let mut base_parts: Vec<(String, String)> = Vec::with_capacity(result.reads.len());
        let mut request = RunRequest {
            cell: cell.id.clone(),
            source: cell.source.clone(),
            defines: result.defines.clone(),
            ..Default::default()
        };
        let mut waiting = false;
        let mut blocked: Option<String> = None;
        // Upstream Python cells whose shown run the worker doesn't hold (ENG-1, ENG-2).
        let mut not_held: Vec<(String, String)> = Vec::new();
        for name in &result.reads {
            let definer = graph.definer(name);
            let definer_kind = definer.and_then(|d| cell_of.get(d)).map(|c| c.kind);
            match definer_kind {
                // A Python cell reading another Python cell's value: it's in the worker, and
                // it must be the value of the run the document shows for that cell (its key).
                Some(CellKind::Python) if cell.kind == CellKind::Python => {
                    let d = definer.unwrap();
                    let (up, up_base) = py_keys.get(d).map_or(("?", "?"), |k| (k.key.as_str(), k.base.as_str()));
                    if py_pending.contains(d) {
                        waiting = true;
                    } else if self
                        .py_memo
                        .get(d)
                        .is_none_or(|o| o.view.state != PyState::Done)
                    {
                        blocked.get_or_insert(format!(
                            "{name} comes from a Python cell that hasn't run successfully"
                        ));
                    } else if self.held.get(d).map(String::as_str) != Some(up) {
                        not_held.push((name.clone(), d.to_owned()));
                    }
                    parts.push((name.clone(), format!("python:{up}")));
                    base_parts.push((name.clone(), format!("python:{up_base}")));
                    request.python_inputs.insert(name.clone(), up.to_owned());
                }
                // Values between languages (and from Rust) travel as Plain, like calc values.
                Some(k @ (CellKind::Python | CellKind::Rust)) => {
                    let d = definer.unwrap();
                    let lang = if k == CellKind::Rust { "rust" } else { "python" };
                    let (up, up_base) = py_keys.get(d).map_or(("?", "?"), |k| (k.key.as_str(), k.base.as_str()));
                    parts.push((name.clone(), format!("{lang}:{up}")));
                    base_parts.push((name.clone(), format!("{lang}:{up_base}")));
                    if py_pending.contains(d) {
                        waiting = true;
                    } else if let Some(what) = opaque.get(name) {
                        blocked.get_or_insert(format!("{name} is a {what}, which can't be passed between languages"));
                    } else if let Some(v) = vars.get(name) {
                        request.inputs.insert(name.clone(), serde_json::to_value(v.to_plain()).expect("plain serializes"));
                    } else {
                        blocked.get_or_insert(format!("{name} comes from a cell that hasn't run successfully"));
                    }
                }
                Some(CellKind::Calc) => match vars.get(name) {
                    Some(v) => {
                        let plain = v.to_plain();
                        let json = serde_json::to_value(&plain).expect("plain serializes");
                        parts.push((name.clone(), format!("calc:{}", canonical_json(&json))));
                        base_parts.push(parts.last().cloned().expect("just pushed"));
                        match plain {
                            Plain::Unsupported { kind, .. } => {
                                blocked.get_or_insert(format!(
                                    "{name} ({kind}) can't be passed to a code cell yet"
                                ));
                            }
                            p => {
                                request.inputs.insert(
                                    name.clone(),
                                    serde_json::to_value(&p).expect("plain serializes"),
                                );
                            }
                        }
                    }
                    None => {
                        parts.push((name.clone(), "missing".into()));
                        base_parts.push((name.clone(), "missing".into()));
                        blocked
                            .get_or_insert(format!("{name} has no value (its calc has an error)"));
                    }
                },
                Some(_) => {
                    parts.push((name.clone(), "other".into()));
                    base_parts.push((name.clone(), "other".into()));
                    blocked.get_or_insert(format!("{name} comes from a cell that can't run yet"));
                }
                // Not defined anywhere: Python raises NameError, which says it best.
                None => {
                    parts.push((name.clone(), "undefined".into()));
                    base_parts.push((name.clone(), "undefined".into()));
                }
            }
        }
        let env = if cell.kind == CellKind::Rust { &self.rust_env } else { &self.env };
        let key = py_input_hash(cell.kind, &cell.source, env, parts);
        let base = py_base_hash(cell.kind, &cell.source, base_parts);
        let k = PyKey { id: id.to_owned(), key: key.clone(), base: base.clone() };
        py_keys.insert(id.to_owned(), k.clone());

        let cannot = if self.past {
            Some(PyState::Past)
        } else if cell.kind == CellKind::Python && !self.python_available {
            Some(PyState::NoPython)
        } else if cell.kind == CellKind::Rust && !self.rust_available {
            Some(PyState::NoRust)
        } else if !self.trusted {
            Some(PyState::Untrusted)
        } else if blocked.is_none() && !self.may_run(cell) {
            Some(PyState::Edited)
        } else {
            None
        };
        // Its outcome for these inputs, unless it must run first (Run was pressed, or a cell
        // below needs its values in the worker) and can.
        let must = self.must_run.contains(id) && cannot.is_none();
        match self.py_memo.get(id).filter(|o| o.key == key) {
            Some(o) if !must => return apply_outcome(o, vars, opaque, result),
            Some(_) => {}
            None => self.missed.push(k),
        }
        if self.running.as_ref() == Some(&(id.to_owned(), key.clone())) {
            py_pending.insert(id.to_owned());
            let note = self.preparing.then(|| PREPARING_RUST.to_owned());
            return set(result, if self.starting { PyState::Starting } else { PyState::Running }, note);
        }
        // A cell that can't run here shows a run from another environment, if there is one
        // (ADR-0019); one that can run, runs.
        let foreign = self.foreign.get(id).filter(|o| o.key == base);
        if let Some(state) = cannot {
            // Code this computer hasn't approved for the document says so (ADR-0038).
            let note = (state == PyState::Edited && self.unvetted.contains(id))
                .then(|| UNVETTED_NOTE.to_owned());
            return match foreign {
                Some(o) => apply_outcome(o, vars, opaque, result),
                // A past version's cell whose input never had a value: why, as for the latest,
                // rather than "no stored result" (REP-15).
                None if state == PyState::Past && blocked.is_some() => set(result, PyState::Blocked, blocked),
                None => set(result, state, note),
            };
        }
        if let Some(why) = blocked {
            return set(result, PyState::Blocked, Some(why));
        }
        // Python inputs the worker holds from another run (or not at all): their cells run
        // again first, and this one waits for them.
        for (name, d) in not_held {
            if self.must_run.contains(&d) {
                // Marked to run, yet not queued: it can't run now.
                return set(
                    result,
                    PyState::Blocked,
                    Some(format!("{name} comes from a Python cell that has to run again first, and it can't run now")),
                );
            }
            if !refill.contains(&d) {
                refill.push(d);
            }
            waiting = true;
        }
        request.key = key.clone();
        py_pending.insert(id.to_owned());
        if !waiting {
            jobs.push(PyJob {
                id: id.to_owned(),
                key,
                base,
                kind: cell.kind,
                request,
            });
        }
        set(result, PyState::Queued, None)
    }

    /// Evaluate `source` against the document's current values, without storing anything:
    /// the live preview while a calc is being typed.
    /// A `plot` calc's chart read at `x` (ADR-0050 §4): its series evaluated there against the
    /// values of the last run, with slopes and secants, in the chart's units.
    pub fn chart_probe(&self, source: &str, x: f64) -> Result<ProbeView, String> {
        let stmt = cruncha_eval::prepare(source, &self.opts).map_err(|e| e.to_string())?;
        let p = cruncha_eval::chart_probe(&stmt, &self.vars, &self.opts, x).map_err(|e| clean_message(&e))?;
        Ok(ProbeView {
            x: p.x,
            series: p.series.into_iter().map(|s| ProbePointView { y: s.y, slope: s.slope, secant: s.secant, t: s.t }).collect(),
            slope_unit: p.slope_unit,
            var_unit: p.var_unit,
        })
    }

    pub fn preview(&mut self, source: &str) -> CellResult {
        let source = source.trim();
        if source.is_empty() {
            return CellResult::default();
        }
        // `symbolic(…)`: the answer if it is known; else it is worked out when the calc is
        // saved (a preview never starts the worker).
        let mut sym_tex: Option<(String, bool)> = None;
        let mut sym_warnings = Vec::new();
        let rewritten = match cruncha_eval::symbolic::span(source) {
            None => None,
            Some((call, inner)) => {
                let missed = self.missed.len();
                let vars = self.vars.clone();
                let step = self.symbolic_step("", source, call, inner, &vars, &mut Vec::new());
                self.missed.truncate(missed);
                match step {
                    SymStep::Ready { source, op_tex, warnings, literal } => {
                        sym_tex = op_tex.map(|t| (t, literal));
                        sym_warnings = warnings;
                        Some(source)
                    }
                    SymStep::Pending => {
                        return CellResult {
                            pending: true,
                            text: "SymPy works this out when the calc is saved.".into(),
                            ..CellResult::default()
                        };
                    }
                    SymStep::Failed(e) => return CellResult { error: Some(e), ..CellResult::default() },
                }
            }
        };
        let source = rewritten.as_deref().unwrap_or(source);
        let stmt = match self.prepare(source) {
            Ok(s) => s.clone(),
            Err(e) => {
                let (error, written_out) = prepare_error(e);
                return CellResult { error, written_out, ..CellResult::default() };
            }
        };
        let o = cruncha_eval::evaluate(&stmt, &self.vars, &self.opts);
        let error = o.error.map(|e| clean_message(&e)).or_else(|| {
            (is_test(source) && o.check.is_none()).then(|| TEST_NEEDS_COMPARISON.to_owned())
        });
        let tex = match sym_tex {
            Some((op, literal)) => with_operation(&op, &o.tex, literal),
            None => o.tex,
        };
        CellResult {
            tex,
            text: o.result,
            chart: o.chart,
            error,
            check: o.check,
            values: value_views(&o.values),
            defines: stmt.defines,
            reads: stmt.reads,
            warnings: several_statements(source).into_iter().chain(o.warnings).chain(sym_warnings).collect(),
            ..CellResult::default()
        }
    }
}

/// A symbolic answer's TeX shown after the operation it answers (ADR-0046 §2): `op` is the
/// calc up to its `symbolic(…)` (V(x) = d/dx(…)), `tex` the evaluated answer's (V(x) = w × x,
/// or A = b h²/2 = 2 × 3²/2 = 9 m³). A literal answer's echo would repeat it: only the result.
fn with_operation(op: &str, tex: &str, literal: bool) -> String {
    let at = if literal { tex.rfind('=') } else { tex.find('=') };
    match at {
        Some(eq) => format!("{op} {}", &tex[eq..]),
        None => tex.to_owned(),
    }
}

/// Show `o` as the cell's outcome: its values for calcs, its output for the window.
fn apply_outcome(o: &PyOutcome, vars: &mut Vars, opaque: &mut HashMap<String, String>, result: &mut CellResult) {
    for (name, value) in &o.values {
        vars.insert(name.clone(), value.clone());
    }
    for (name, summary) in &o.defined {
        if !o.values.iter().any(|(n, _)| n == name) {
            opaque.insert(name.clone(), summary.clone());
        }
    }
    result.values = py_value_views(o);
    if o.view.state == PyState::Error {
        result.error = Some(
            o.view
                .error
                .as_ref()
                .map(|e| format!("{}: {}", e.kind, e.message))
                .or(o.view.note.clone())
                .unwrap_or_else(|| "failed".into()),
        );
    }
    result.python = Some(o.view.clone());
}

enum Blocked {
    Pending,
    /// The input is there but calcs can't use it: an error.
    Because(String),
    /// The input's cell hasn't produced it here: not calculated, not wrong (REP-2).
    NotRun(String),
}

fn py_value_views(o: &PyOutcome) -> Vec<ValueView> {
    o.defined
        .iter()
        .map(
            |(name, summary)| match o.values.iter().find(|(n, _)| n == name) {
                Some((_, v)) => {
                    let (shape, preview) = shape_of(v);
                    ValueView {
                        name: name.clone(),
                        tex: v.tex().to_owned(),
                        kind: format!("{:?}", v.kind()).to_lowercase(),
                        summary: Some(summary.clone()),
                        shape,
                        preview,
                    }
                }
                None => ValueView {
                    name: name.clone(),
                    tex: String::new(),
                    kind: "python".into(),
                    summary: Some(summary.clone()),
                    shape: None,
                    preview: None,
                },
            },
        )
        .collect()
}

/// Hurmet marks names in messages with `$…$`; the UI shows plain text.
fn clean_message(m: &str) -> String {
    m.replace('$', "")
}

/// Bump when a change to the engine or the worker would make an old stored result wrong for
/// the same inputs (how values or outputs are encoded, how inputs are passed): every code
/// cell's input hash changes, so nothing stored earlier is reused (ADR-0018).
/// 2 (ADR-0032, ENG-1): Python inputs are checked against the run the document shows, so runs
/// stored under 1 may have been computed from another run's values.
pub const RESULT_FORMAT: u32 = 2;

/// What a code cell's run depends on, as hex SHA-256 (ADR-0018 §2): stable across Rust
/// versions, platforms and sessions, so it can key stored results. `inputs` are each name it
/// reads with what that name is (`calc:<canonical Plain JSON>`, `python:<upstream hash>`, …);
/// their order doesn't matter.
pub fn py_input_hash(kind: CellKind, source: &str, env: &str, inputs: Vec<(String, String)>) -> String {
    hash_inputs(&format!("cruncha-result/{RESULT_FORMAT}"), kind, source, Some(env), inputs)
}

/// [`py_input_hash`] without the environment (ADR-0019), under its own tag: finds a run with
/// the same inputs from any Python environment. Upstream Python inputs must be given by their
/// base hashes, so it is environment-free all the way up.
pub fn py_base_hash(kind: CellKind, source: &str, inputs: Vec<(String, String)>) -> String {
    hash_inputs(&format!("cruncha-result-base/{RESULT_FORMAT}"), kind, source, None, inputs)
}

fn hash_inputs(tag: &str, kind: CellKind, source: &str, env: Option<&str>, mut inputs: Vec<(String, String)>) -> String {
    use sha2::{Digest, Sha256};
    fn field(h: &mut Sha256, s: &str) {
        h.update((s.len() as u64).to_le_bytes());
        h.update(s.as_bytes());
    }
    inputs.sort();
    inputs.dedup();
    let mut h = Sha256::new();
    field(&mut h, tag);
    field(&mut h, kind.as_str());
    field(&mut h, source);
    if let Some(env) = env {
        field(&mut h, env);
    }
    h.update((inputs.len() as u64).to_le_bytes());
    for (name, what) in &inputs {
        field(&mut h, name);
        field(&mut h, what);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// JSON with object keys sorted and no whitespace, whatever map order serde_json uses.
pub fn canonical_json(v: &serde_json::Value) -> String {
    fn write(v: &serde_json::Value, out: &mut String) {
        match v {
            serde_json::Value::Object(o) => {
                let mut keys: Vec<&String> = o.keys().collect();
                keys.sort();
                out.push('{');
                for (i, k) in keys.into_iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(k).expect("string serializes"));
                    out.push(':');
                    write(&o[k], out);
                }
                out.push('}');
            }
            serde_json::Value::Array(a) => {
                out.push('[');
                for (i, x) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write(x, out);
                }
                out.push(']');
            }
            scalar => out.push_str(&scalar.to_string()),
        }
    }
    let mut out = String::new();
    write(v, &mut out);
    out
}

/// What determines a calc's outcome: its source and the values of what it reads.
fn input_hash(source: &str, stmt: &Statement, vars: &Vars) -> u64 {
    let mut h = DefaultHasher::new();
    source.hash(&mut h);
    // The names read, and the user functions those functions call, transitively (ADR-0025
    // row 7): `y = outer(3)` recomputes when `inner` changes.
    let mut names: Vec<String> = stmt.reads.iter().cloned().chain(std::iter::once(FORMAT_VAR.to_string())).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut i = 0;
    while i < names.len() {
        let name = names[i].clone();
        i += 1;
        if !seen.insert(name.clone()) {
            continue;
        }
        let value = vars.get(&name);
        if let Some(v) = value {
            names.extend(v.calls());
        }
        name.hash(&mut h);
        // `Value` has no Hash; its Debug form is complete and deterministic.
        format!("{value:?}").hash(&mut h);
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calc(id: &str, key: &str, src: &str) -> Cell {
        let mut c = Cell::new(CellKind::Calc, key, src);
        c.id = id.into();
        c
    }

    fn beam() -> Vec<Cell> {
        vec![
            calc("W", "a1", "w = 1.5 kip/ft"),
            calc("L", "a2", "L = 24 ft"),
            calc("M", "a3", "M = (w × L^2)/8 = ?? kip·ft"),
            calc("MA", "a4", "M_allow = 150 kip·ft"),
            calc("T", "a5", "@test M < M_allow"),
        ]
    }

    #[test]
    fn evaluates_in_dependency_order_with_units() {
        let mut e = Engine::new();
        let r = e.run(&beam());
        assert_eq!(r["M"].error, None, "{:?}", r["M"]);
        assert!(r["M"].text.ends_with("108 kip·ft"), "{}", r["M"].text);
        assert!(r["M"].tex.contains("108"), "{}", r["M"].tex);
        assert_eq!(r["M"].defines, ["M"]);
        assert_eq!(r["M"].reads, ["w", "L"]);
        assert_eq!(r["M"].values.len(), 1);
        assert_eq!(r["M"].values[0].name, "M");
        assert_eq!(r["M"].values[0].kind, "number");
        assert!(r["M"].values[0].tex.contains("108"), "{:?}", r["M"].values);
        assert_eq!(r["T"].error, None, "{:?}", r["T"]);
        // Order follows dependencies: move M above w and L and it still works, with a lint.
        let mut cells = beam();
        cells.swap(0, 2);
        let r = e.run(&cells);
        assert_eq!(r["M"].error, None);
        assert!(
            r["M"]
                .warnings
                .iter()
                .any(|w| w.contains("defined further down")),
            "{:?}",
            r["M"]
        );
    }

    #[test]
    fn several_statements_in_one_calc_say_so() {
        let mut e = Engine::new();
        let line = "sum([1, 2; 3, 4]) = ?, |[1, 2; 3, 4]| = ? and [20; 30] '°C' = ?? °F";
        let r = e.run(&[calc("A", "a", line), calc("B", "b", "t = [20; 30] '°C' = ?? °F"), calc("C", "c", "s = \"= ?\" = !")]);
        assert!(r["A"].warnings.iter().any(|w| w.contains("asks for 3 results")), "{:?}", r["A"]);
        assert!(r["B"].warnings.is_empty() && r["B"].text.contains("[68; 86]"), "{:?}", r["B"]);
        assert!(r["C"].warnings.is_empty(), "a placeholder inside a string doesn't count: {:?}", r["C"]);
        assert!(e.preview(line).warnings[0].contains("own calc"));
    }

    #[test]
        fn defining_e_replaces_eulers_number_with_a_warning() {
        let mut e = Engine::new();
        let r = e.run(&[calc("A", "a", "y = 2 × e = ?")]);
        assert!(r["A"].text.contains("5.43656"), "{:?}", r["A"]);
        let r = e.run(&[calc("E", "a", "e = 0.5"), calc("A", "b", "y = 2 × e = ?")]);
        assert!(r["E"].warnings.iter().any(|w| w.contains("Euler's number")), "{:?}", r["E"].warnings);
        assert!(r["A"].warnings.is_empty(), "{:?}", r["A"].warnings);
        assert!(r["A"].text.ends_with("= 1"), "{:?}", r["A"]);
    }

    #[test]
    fn a_function_calling_a_function_recomputes_and_recursion_is_a_cycle() {
        let mut e = Engine::new();
        let inner = |k: &str| calc("I", "a", &format!("function inner(x)\n    return {k} * x\nend"));
        let outer = calc("O", "b", "function outer(x)\n    return inner(x) + 1\nend");
        let y = calc("Y", "c", "y = outer(3) = ?");
        let r = e.run(&[inner("2"), outer.clone(), y.clone()]);
        assert!(r["Y"].text.ends_with("= 7"), "{:?}", r["Y"]);
        let r = e.run(&[inner("3"), outer, y]);
        assert!(r["Y"].text.ends_with("= 10"), "editing inner recomputes y: {:?}", r["Y"]);
        let r = e.run(&[calc("F", "a", "function f(x)\n    return f(x - 1)\nend"), calc("Z", "b", "z = f(3) = ?")]);
        assert!(r["F"].error.as_deref().is_some_and(|m| m.contains("itself")), "{:?}", r["F"]);
        let a = calc("A", "a", "function a(x)\n    return b(x)\nend");
        let b = calc("B", "b", "function b(x)\n    return a(x)\nend");
        let r = e.run(&[a, b, calc("Z", "c", "z = a(1) = ?")]);
        assert!(r["A"].error.as_deref().is_some_and(|m| m.contains("circular")), "mutual recursion is a cycle: {:?}", r["A"]);
    }

    #[test]
    fn a_calc_that_defines_nothing_says_why() {
        let mut e = Engine::new();
        let r = e.run(&[calc("T", "a", "t = 2 mm"), calc("X", "b", "x = t / 1 'mm'")]);
        assert!(r["X"].warnings.iter().any(|w| w.contains("isn't calculated")), "{:?}", r["X"]);
    }

    #[test]
    fn previews_show_the_ends_of_large_values() {
        use cruncha_eval::{ColumnData, Plain, PlainColumn};
        let mut e = Engine::new();
        let r = e.run(&[calc("X", "a", "x = [1; 2; 3; 4; 5; 6; 7; 8; 9; 10; 11; 12] 'm'"), calc("A", "b", "A = [1, 2; 3, 4]")]);
        assert_eq!((r["X"].error.as_deref(), r["A"].error.as_deref()), (None, None), "{:?}", r);
        let p = r["X"].values[0].preview.clone().expect("a vector has a preview");
        assert_eq!((p.rows, p.columns.len(), p.head.len(), p.tail.len()), (12, 1, 5, 5), "{p:?}");
        assert_eq!(p.columns[0].unit.as_deref(), Some("m"));
        assert_eq!((p.head[0][0].as_str(), p.tail[4][0].as_str()), ("1", "12"));
        let a = r["A"].values[0].preview.clone().unwrap();
        assert_eq!((a.rows, a.head.clone(), a.tail.len()), (2, vec![vec!["1".to_string(), "2".into()], vec!["3".into(), "4".into()]], 0));
        // A frame: dtypes, missing cells, and only the first PREVIEW_COLUMNS columns in the rows.
        let mut columns = vec![
            PlainColumn { name: "id".into(), unit: None, data: ColumnData::Text { values: vec![Some("a".into()), None] } },
            PlainColumn { name: "F".into(), unit: None, data: ColumnData::Number { values: vec![Some(2.5), Some(1e-9)] } },
        ];
        for i in 0..50 {
            columns.push(PlainColumn { name: format!("c{i}"), unit: None, data: ColumnData::Number { values: vec![None, None] } });
        }
        let f = preview_of(&Plain::Frame { columns, row_names: true }).unwrap();
        assert_eq!((f.rows, f.columns.len(), f.shown_columns, f.head[0].len()), (2, 52, PREVIEW_COLUMNS, PREVIEW_COLUMNS));
        assert_eq!((f.columns[0].dtype, f.columns[0].missing, f.columns[1].dtype), ("text", 1, "number"));
        assert_eq!((f.head[1][0].as_str(), f.head[1][1].as_str()), ("", "1e-9"));
        assert!(r["X"].values[0].shape.as_deref().unwrap().contains("12"));
    }

    #[test]
    fn always_unit_aware() {
        let mut e = Engine::new();
        let r = e.run(&[calc("L", "a", "L = 3 ft"), calc("X", "b", "2 × L = ?")]);
        assert!(r["X"].text.contains("1.8288"), "{}", r["X"].text);
    }

    #[test]
    fn memoizes_unchanged_cells_and_reruns_downstream() {
        let mut e = Engine::new();
        let mut cells = beam();
        e.run(&cells);
        assert_eq!(e.evaluated, 5);
        e.run(&cells);
        assert_eq!(e.evaluated, 0, "nothing changed");
        cells[1].source = "L = 26 ft".into(); // L, then M and the test downstream
        let r = e.run(&cells);
        assert_eq!(e.evaluated, 3);
        assert!(r["M"].text.ends_with("126.75 kip·ft"), "{}", r["M"].text);
        // Renaming L away: M re-runs and reports the missing name.
        cells[1].source = "span = 26 ft".into();
        let r = e.run(&cells);
        assert!(
            r["M"].error.as_deref().is_some_and(|m| m.contains('L')),
            "{:?}",
            r["M"]
        );
        assert!(!r["M"].error.as_ref().unwrap().contains('$'));
    }

    #[test]
    fn graph_errors_block_evaluation() {
        let mut e = Engine::new();
        let r = e.run(&[
            calc("A", "a", "x = 1"),
            calc("B", "b", "x = 2"),
            calc("C", "c", "y = x + 1 = ?"),
            // Hurmet needs a selector for a calculation: `p = q + 1` alone is displayed math.
            calc("P", "d", "p = q + 1 = ?"),
            calc("Q", "e", "q = p + 1 = ?"),
        ]);
        assert!(
            r["A"]
                .error
                .as_deref()
                .unwrap()
                .contains("defined in 1 other cell")
        );
        assert!(r["C"].error.as_deref().unwrap().contains("x has an error"));
        assert!(r["P"].error.as_deref().unwrap().contains("circular"));
        assert!(r["A"].tex.is_empty());
    }

    #[test]
    fn python_names_and_previews() {
        let mut e = Engine::new();
        let mut py = Cell::new(CellKind::Python, "a", "x = 2");
        py.id = "PY".into();
        py.defines = vec!["x".into()];
        let r = e.run(&[py, calc("C", "b", "y = 2 × x = ?"), calc("L", "c", "L = 3 m")]);
        assert_eq!(
            r["C"].error.as_deref(),
            Some("x comes from a Python cell; Python isn't set up yet")
        );
        // The Python cell's names are reported too (for the variable browser).
        assert_eq!(r["PY"].defines, ["x"]);
        assert!(r["PY"].values.is_empty());
        assert_eq!(r["PY"].python.as_ref().unwrap().state, PyState::NoPython);
        // A preview uses the document's values, without storing anything.
        let p = e.preview("A = L^2 = ?? m^2");
        assert!(
            p.text.ends_with("9 m^2") || p.text.ends_with("9 m²"),
            "{}",
            p.text
        );
        // An unknown name is reported, with Hurmet's `$…$` markers removed.
        let p = e.preview("z = nope + 1 = ?");
        assert!(
            p.error
                .as_deref()
                .is_some_and(|m| m.contains("nope") && !m.contains('$')),
            "{p:?}"
        );
        assert_eq!(
            e.names("M = w × L^2 / 8 = ?? kip·ft"),
            (
                vec!["M".to_string()],
                vec!["w".to_string(), "L".to_string()]
            )
        );
    }

    #[test]
    fn a_format_statement_applies_to_the_calcs_after_it() {
        let mut e = Engine::new();
        let r = e.run(&[
            calc("F", "a", "format = \"f2\""),
            calc("X", "b", "x = 1/3 = ?"),
        ]);
        assert!(r["X"].text.ends_with("0.33"), "{}", r["X"].text);
        assert_eq!(r["F"].defines, vec!["format".to_string()]);
    }

    // ADR-0036 (ADR-0032 ENG-4): from where it stands, as ADR-0034 §2 and Hurmet have it.
    // 1/3 under the default `h15` is 0.333333333333333 (15 significant digits); under `f2`
    // it is 0.33.
    #[test]
    fn a_format_statement_applies_from_where_it_stands() {
        let mut e = Engine::new();
        let r = e.run(&[
            calc("A", "a0", "a = 1/3 = ?"),
            calc("F", "a1", "format = \"f2\""),
            calc("B", "a2", "b = 1/3 = ?"),
        ]);
        assert!(r["B"].text.ends_with("0.33"), "{}", r["B"].text);
        assert!(r["A"].text.ends_with("0.333333333333333"), "the calc above the format statement shows {}", r["A"].text);
        // Moving the format calc below both puts both back on the starting format.
        let r = e.run(&[
            calc("A", "a0", "a = 1/3 = ?"),
            calc("B", "a2", "b = 1/3 = ?"),
            calc("F", "a3", "format = \"f2\""),
        ]);
        assert!(r["B"].text.ends_with("0.333333333333333"), "{}", r["B"].text);
    }

    // The skill suggests one for a section that needs other precision: a second section has a
    // second one. Each applies until the next; neither is a duplicate definition.
    #[test]
    fn two_format_statements_do_not_break_the_document() {
        let mut e = Engine::new();
        let r = e.run(&[
            calc("F1", "a0", "format = \"f2\""),
            calc("A", "a1", "a = 1/3 = ?"),
            calc("F2", "a2", "format = \"f4\""),
            calc("B", "a3", "b = 1/3 = ?"),
            calc("C", "a4", "c = a + b = ?"),
        ]);
        for id in ["F1", "A", "F2", "B", "C"] {
            assert!(r[id].error.is_none(), "{id}: {:?}", r[id].error);
        }
        assert!(r["A"].text.ends_with("0.33") && r["B"].text.ends_with("0.3333"), "A {} B {}", r["A"].text, r["B"].text);
        // 1/3 + 1/3 = 2/3 = 0.6667 to four places; the echo shows a as it was defined (0.33,
        // Hurmet's rule) and b to four places.
        assert!(r["C"].text.ends_with("0.6667"), "{}", r["C"].text);
        assert!(r["C"].tex.contains("0.33") && r["C"].tex.contains("0.3333"), "{}", r["C"].tex);
    }

    /// ADR-0046 §1 in a document: an integral's variable is its own (not a read, so no
    /// dependency on a document `x`), the result follows the inputs it does read, and a
    /// result short of its tolerance is kept with the warning on the cell.
    #[test]
    fn integrals_and_derivatives_in_a_document() {
        let mut e = Engine::new();
        let cells = [
            calc("W", "a0", "w = 2 'kN/m'"),
            calc("L", "a1", "L = 3 'm'"),
            calc("X", "a2", "x = 100 'm'"),
            calc("M", "a3", "M = integral(w × x, x, 0 'm', L) = ?? kN·m"),
            calc("D", "a4", "s = derivative(floor(10 × t), t, 0.5) = ?"),
        ];
        let r = e.run(&cells);
        assert!(r["M"].error.is_none(), "{:?}", r["M"].error);
        assert!(r["M"].text.ends_with("9 kN·m"), "{}", r["M"].text);
        assert!(r["M"].tex.contains("\\int_{0"), "{}", r["M"].tex);
        let mut reads = r["M"].reads.clone();
        reads.sort();
        assert_eq!(reads, ["L", "w"], "the bound x is not the document's");
        assert!(r["M"].warnings.is_empty(), "{:?}", r["M"].warnings);
        assert!(r["D"].error.is_none(), "{:?}", r["D"].error);
        assert!(r["D"].warnings.iter().any(|w| w.contains("didn't reach its tolerance")), "{:?}", r["D"].warnings);
        // A longer span: ∫₀⁴ 2x dx = 16 kN·m.
        let mut cells = cells.to_vec();
        cells[1] = calc("L", "a1", "L = 4 'm'");
        let r = e.run(&cells);
        assert!(r["M"].text.ends_with("16 kN·m"), "{}", r["M"].text);
    }

    // The document's setting is the format before any statement, and the format in force
    // after the last one is what a live preview uses.
    #[test]
    fn format_statements_start_from_the_document_setting() {
        let mut e = Engine::new();
        e.numbers = NumberFormat { separators: SEPARATORS[0].into(), format: "f3".into() };
        let cells = [
            calc("A", "a0", "a = 1/3 = ?"),
            calc("F", "a1", "format = \"f1\""),
            calc("B", "a2", "b = 2/3 = ?"),
        ];
        let r = e.run(&cells);
        assert!(r["A"].text.ends_with("0.333"), "{}", r["A"].text);
        assert!(r["B"].text.ends_with("0.7"), "{}", r["B"].text);
        assert!(e.preview("p = 1/4 = ?").text.ends_with("0.3"), "{}", e.preview("p = 1/4 = ?").text);
        // An invalid code is the format calc's own error, and changes nothing below it.
        let r = e.run(&[cells[0].clone(), calc("F", "a1", "format = \"zz\""), cells[2].clone()]);
        assert!(r["B"].text.ends_with("0.667"), "{}", r["B"].text);
    }

    // A samples(…) table (ADR-0050) is shown in the document's number setting, as any result.
    #[test]
    fn a_samples_table_follows_the_documents_number_setting() {
        let mut e = Engine::new();
        e.numbers = NumberFormat { separators: SEPARATORS[0].into(), format: "f3".into() };
        let r = e.run(&[
            calc("E", "a0", "E = 200 'GPa'"),
            calc("Y", "a1", "σ_y = 250 'MPa'"),
            calc("N", "a2", "n = 10"),
            calc("F", "a3", "ε(σ, E, σ_y, n) = σ / E + 0.002 × (σ / σ_y)^n"),
            calc("T", "a4", "p = samples(curve(ε(σ, E, σ_y, n), σ), σ, σ_y, 400 'MPa', 3) = ?"),
        ]);
        assert!(r["T"].error.is_none(), "{:?}", r["T"].error);
        assert!(r["T"].tex.contains("0.003&250.000") && !r["T"].tex.contains("0.00325"), "{}", r["T"].tex);
        // Significant digits (`r4`, the settings' "4 significant digits (1235, 0.003250)").
        e.numbers.format = "r4".into();
        let r = e.run(&[
            calc("E", "a0", "E = 200 'GPa'"),
            calc("Y", "a1", "σ_y = 250 'MPa'"),
            calc("N", "a2", "n = 10"),
            calc("F", "a3", "ε(σ, E, σ_y, n) = σ / E + 0.002 × (σ / σ_y)^n"),
            calc("T", "a4", "p = samples(curve(ε(σ, E, σ_y, n), σ), σ, σ_y, 400 'MPa', 3) = ?"),
            calc("B", "a5", "b = 1234.5 = ?"),
        ]);
        assert!(r["T"].tex.contains("0.003250&250.0"), "{}", r["T"].tex);
        assert!(r["B"].text.ends_with("1235") || r["B"].text.ends_with("1,235"), "{}", r["B"].text);
    }

    // ADR-0032 ENG-6: names unpacked from one value are shown in the format in force, as one
    // assigned name is: 1/3 and 2/3 to two places.
    #[test]
    fn names_unpacked_from_one_calc_follow_the_format() {
        let mut e = Engine::new();
        let r = e.run(&[
            calc("F", "a0", "format = \"f2\""),
            calc("V", "a1", "p, q = [1/3, 2/3] = !"),
            calc("S", "a2", "s = p + q = ?"),
        ]);
        assert!(r["V"].error.is_none(), "{:?}", r["V"].error);
        let tex = |n: &str| r["V"].values.iter().find(|v| v.name == n).map(|v| v.tex.clone()).unwrap();
        assert_eq!((tex("p").as_str(), tex("q").as_str()), ("0.33", "0.67"));
        assert!(r["S"].tex.contains("0.33") && r["S"].tex.contains("0.67") && !r["S"].tex.contains("0.333"), "{}", r["S"].tex);
    }

    fn py_cell(id: &str, key: &str, src: &str) -> Cell {
        let mut c = Cell::new(CellKind::Python, key, src);
        c.id = id.into();
        c
    }

    fn names(e: &mut Engine, src: &str, defines: &[&str], reads: &[&str]) {
        let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect();
        e.set_py_names(
            src,
            PyNames {
                defines: v(defines),
                reads: v(reads),
                ..Default::default()
            },
        );
    }

    fn done(defines: Vec<cruncha_kernel_py::Defined>) -> RunResult {
        RunResult {
            status: Status::Done,
            defines,
            stdout: String::new(),
            stderr: String::new(),
            outputs: vec![],
            error: None,
            ms: 1.0,
        }
    }

    // ADR-0032 ENG-5: a Python value is shown as a calc's would be where its cell stands, and
    // follows a change of separators or places without running again. 1234.5 is `1,234.5`
    // in the default style and `1.234,5` in `1.000.000,`; 1/3 is 0.33 under `f2`.
    #[test]
    fn python_values_follow_the_number_display() {
        let mut e = Engine::new();
        e.python_available = true;
        e.trusted = true;
        names(&mut e, "y = 1234.5", &["y"], &[]);
        names(&mut e, "t = 1/3", &["t"], &[]);
        let cells = vec![
            py_cell("PY", "a0", "y = 1234.5"),
            calc("Z", "a1", "z = y + 0 = ?"),
            calc("F", "a2", "format = \"f2\""),
            py_cell("PT", "a3", "t = 1/3"),
        ];
        e.approve(&cells);
        let r = e.evaluate(&cells);
        assert_eq!(r.jobs.len(), 2);
        let num = |x: f64| serde_json::json!({"type": "number", "value": {"type": "float", "value": x}});
        for (id, name, x) in [("PY", "y", 1234.5), ("PT", "t", 1.0 / 3.0)] {
            let job = r.jobs.iter().find(|j| j.id == id).unwrap();
            e.record(job, Ok(done(vec![cruncha_kernel_py::Defined { name: name.into(), summary: String::new(), plain: num(x) }])));
        }
        // TeX writes separators as `{,}` and `{.}`.
        let plain = |s: &str| s.replace(['{', '}'], "");
        let r = e.evaluate(&cells).results;
        assert_eq!(plain(&r["PY"].values[0].tex), "1,234.5");
        assert_eq!(r["PT"].values[0].tex, "0.33");
        assert!(plain(&r["Z"].tex).contains("1,234.5"), "{}", r["Z"].tex);

        e.numbers = NumberFormat { separators: "1.000.000,".into(), format: "h15".into() };
        let run = e.evaluate(&cells);
        assert!(run.jobs.is_empty(), "nothing runs again");
        let r = run.results;
        assert_eq!(plain(&r["PY"].values[0].tex), "1.234,5");
        assert!(plain(&r["Z"].tex).contains("1.234,5") && !plain(&r["Z"].tex).contains("1,234.5"), "{}", r["Z"].tex);
        assert_eq!(plain(&r["PT"].values[0].tex), "0,33");
    }

    #[test]
    fn python_cells_queue_run_and_feed_calcs() {
        let mut e = Engine::new();
        e.python_available = true;
        e.trusted = true;
        names(&mut e, "y = 2 * x", &["y"], &["x"]);
        let mut cells = vec![
            calc("X", "a", "x = 3 m"),
            py_cell("PY", "b", "y = 2 * x"),
            calc("Z", "c", "z = y + 1 'm' = ?? m"),
        ];

        // Not approved yet (typed here, never run): it waits for Run.
        let r = e.evaluate(&cells);
        assert!(r.jobs.is_empty());
        assert_eq!(
            r.results["PY"].python.as_ref().unwrap().state,
            PyState::Edited
        );
        assert!(
            r.results["Z"]
                .error
                .as_deref()
                .unwrap()
                .contains("hasn't run"),
            "{:?}",
            r.results["Z"]
        );

        // Approved: queued, with x sent as a quantity; z waits for it.
        e.approve(&cells);
        let r = e.evaluate(&cells);
        assert_eq!(r.jobs.len(), 1);
        let job = r.jobs[0].clone();
        assert_eq!(job.request.inputs["x"]["type"], "number");
        assert_eq!(job.request.inputs["x"]["unit"]["name"], "m");
        assert_eq!(
            r.results["PY"].python.as_ref().unwrap().state,
            PyState::Queued
        );
        assert!(r.results["Z"].pending);

        let six_m = serde_json::json!({"type": "number", "value": {"type": "float", "value": 6.0},
            "unit": {"name": "m", "factor": 1.0, "gauge": 0.0, "dims": [1, 0, 0, 0, 0, 0, 0, 0]}});
        e.record(
            &job,
            Ok(done(vec![cruncha_kernel_py::Defined {
                name: "y".into(),
                summary: "6 m".into(),
                plain: six_m,
            }])),
        );
        let r = e.evaluate(&cells);
        assert!(r.jobs.is_empty(), "memoized");
        assert!(r.results["Z"].text.ends_with("7 m"), "{:?}", r.results["Z"]);
        assert_eq!(
            r.results["PY"].python.as_ref().unwrap().state,
            PyState::Done
        );
        assert!(!r.results["PY"].values[0].tex.is_empty());

        // A changed input re-runs it on its own; an edit to its source waits for Run.
        cells[0].source = "x = 4 m".into();
        assert_eq!(e.evaluate(&cells).jobs.len(), 1);
        cells[1].source = "y = 3 * x".into();
        names(&mut e, "y = 3 * x", &["y"], &["x"]);
        let r = e.evaluate(&cells);
        assert!(r.jobs.is_empty());
        assert_eq!(
            r.results["PY"].python.as_ref().unwrap().state,
            PyState::Edited
        );

        // Untrusted documents and past versions don't run Python.
        e.trusted = false;
        e.approve(&cells);
        assert_eq!(
            e.evaluate(&cells).results["PY"]
                .python
                .as_ref()
                .unwrap()
                .state,
            PyState::Untrusted
        );
        let mut past = Engine::new();
        past.past = true;
        let r = past.evaluate(&cells);
        assert_eq!(
            r.results["PY"].python.as_ref().unwrap().state,
            PyState::Past
        );
    }

    #[test]
    fn python_values_calcs_cant_use_say_what_they_are() {
        let mut e = Engine::new();
        e.python_available = true;
        e.trusted = true;
        names(&mut e, "f = lambda t: t", &["f"], &[]);
        let cells = vec![
            py_cell("PY", "a", "f = lambda t: t"),
            calc("Z", "b", "z = f + 1 = ?"),
        ];
        e.approve(&cells);
        let job = e.evaluate(&cells).jobs.remove(0);
        let opaque = serde_json::json!({"type": "unsupported", "kind": "builtins.function", "summary": "function <lambda>"});
        e.record(
            &job,
            Ok(done(vec![cruncha_kernel_py::Defined {
                name: "f".into(),
                summary: "function <lambda>".into(),
                plain: opaque,
            }])),
        );
        let r = e.evaluate(&cells);
        assert!(
            r.results["Z"]
                .error
                .as_deref()
                .unwrap()
                .contains("f is a Python function <lambda>"),
            "{:?}",
            r.results["Z"]
        );
        assert_eq!(r.results["PY"].values[0].kind, "python");
    }

    #[test]
    fn python_input_hash_is_stable_and_order_independent() {
        let inputs = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        let a = py_input_hash(CellKind::Python, "y = L * 2", "env-1", inputs(&[("L", "calc:{\"v\":1}"), ("w", "python:ab")]));
        // A fixed encoding: this value must never change without bumping RESULT_FORMAT.
        assert_eq!(a, GOLDEN_HASH);
        let b = py_input_hash(CellKind::Python, "y = L * 2", "env-1", inputs(&[("w", "python:ab"), ("L", "calc:{\"v\":1}")]));
        assert_eq!(a, b, "the order of reads doesn't matter");
        for other in [
            py_input_hash(CellKind::Python, "y = L * 3", "env-1", inputs(&[("L", "calc:{\"v\":1}"), ("w", "python:ab")])),
            py_input_hash(CellKind::Python, "y = L * 2", "env-2", inputs(&[("L", "calc:{\"v\":1}"), ("w", "python:ab")])),
            py_input_hash(CellKind::Python, "y = L * 2", "env-1", inputs(&[("L", "calc:{\"v\":2}"), ("w", "python:ab")])),
            py_input_hash(CellKind::Python, "y = L * 2", "env-1", inputs(&[("L", "calc:{\"v\":1}")])),
            // Length-prefixed fields: moving text between fields changes the hash.
            py_input_hash(CellKind::Python, "y = L * 2env-1", "", inputs(&[("L", "calc:{\"v\":1}"), ("w", "python:ab")])),
        ] {
            assert_ne!(a, other);
        }
        assert_eq!(canonical_json(&serde_json::json!({"b": [1, {"d": 2, "c": "x"}], "a": null})), r#"{"a":null,"b":[1,{"c":"x","d":2}]}"#);
    }

    /// Also computed independently with Python's hashlib from the encoding in `py_input_hash`.
    #[test]
    fn base_hash_ignores_the_environment_and_is_distinct() {
        let inputs = vec![("L".to_string(), "calc:{\"v\":1}".to_string())];
        let b = py_base_hash(CellKind::Python, "y = L * 2", inputs.clone());
        assert_eq!(b, GOLDEN_BASE_HASH);
        assert_ne!(b, py_input_hash(CellKind::Python, "y = L * 2", "", inputs.clone()), "its own tag");
        assert_ne!(b, py_base_hash(CellKind::Python, "y = L * 3", inputs));
    }

    /// Also computed independently with Python's hashlib (no environment field).
    const GOLDEN_BASE_HASH: &str = "715f1511b0bde08b1262347c480fb5c34997ce17f04ae0fe6883a6af0397c16c";

    #[test]
    fn runs_from_another_environment_show_only_where_the_cell_cant_run() {
        let cells = vec![calc("A", "a0", "L = 2"), py_cell("PY", "a1", "y = L")];
        let mut e = Engine::new();
        e.python_available = true;
        e.env = "env-new".into();
        e.computed_by = "user:me@here".into();
        e.set_py_names("y = L", PyNames { defines: vec!["y".into()], reads: vec!["L".into()], ..Default::default() });
        let k = e.evaluate(&cells).missing[0].clone();
        let record = RunRecord {
            cell_id: "PY".into(),
            input_hash: "computed-under-env-old".into(),
            base_hash: Some(k.base.clone()),
            status: RunStatus::Done,
            values: serde_json::json!([]),
            outputs: serde_json::json!([{ "kind": "text", "text": "old" }]),
            stdout: String::new(),
            stderr: String::new(),
            error: None,
            duration_ms: 1,
            env: "env-old".into(),
            computed_at_us: 1,
            computed_by: "user:me@here".into(),
            doc_version: 1,
        };
        // Stored by this installation (AGENT-3: the host in `computed_by` alone doesn't say so).
        e.here.lock().unwrap().add([crate::ran_here::digest(&e.doc_id, &record)]);
        assert_eq!(e.use_foreign(&cells, vec![record]), 1);
        // Untrusted: it can't run, so the old environment's output shows, labelled.
        let r = e.evaluate(&cells);
        let py = r.results["PY"].python.as_ref().unwrap();
        assert_eq!(py.state, PyState::Done);
        let from = py.stored.as_ref().unwrap();
        assert!(from.other_env && !from.elsewhere);
        assert!(r.jobs.is_empty());
        // Trusted and approved: it runs instead.
        e.trusted = true;
        e.approve(&cells);
        let r = e.evaluate(&cells);
        assert_eq!(r.results["PY"].python.as_ref().unwrap().state, PyState::Queued);
        assert_eq!(r.jobs[0].base, k.base);
    }

    /// ADR-0038 (a sibling of SBX-1): a stored result for a source isn't an approval of it.
    /// Anyone who had the document could write the row; before, a matching row made the
    /// cell run by itself as soon as its inputs changed.
    #[test]
    fn a_stored_result_does_not_approve_its_code() {
        let mut cells = vec![calc("A", "a0", "L = 2"), py_cell("PY", "a1", "y = L")];
        let mut e = Engine::new();
        e.python_available = true;
        e.trusted = true;
        e.env = "env".into();
        e.set_py_names("y = L", PyNames { defines: vec!["y".into()], reads: vec!["L".into()], ..Default::default() });
        let k = e.evaluate(&cells).missing[0].clone();
        let record = RunRecord {
            cell_id: "PY".into(),
            input_hash: k.key.clone(),
            base_hash: Some(k.base.clone()),
            status: RunStatus::Done,
            values: serde_json::json!([]),
            outputs: serde_json::json!([]),
            stdout: "planted".into(),
            stderr: String::new(),
            error: None,
            duration_ms: 1,
            env: "env".into(),
            computed_at_us: 1,
            computed_by: "user:someone@elsewhere".into(),
            doc_version: 1,
        };
        assert_eq!(e.use_stored(&cells, vec![record]), 1);
        let r = e.evaluate(&cells);
        assert_eq!(r.results["PY"].python.as_ref().unwrap().state, PyState::Done, "shown, as data");
        // Its input changes: unapproved code waits for Run.
        cells[0] = calc("A", "a0", "L = 3");
        let r = e.evaluate(&cells);
        assert!(r.jobs.is_empty(), "the planted row made the code run: {:?}", r.jobs.iter().map(|j| &j.id).collect::<Vec<_>>());
        assert_eq!(r.results["PY"].python.as_ref().unwrap().state, PyState::Edited);
        // Approved code (Run, or approved on this computer before) runs.
        e.approve_codes([crate::trusted_code::code_hash(CellKind::Python, "y = L")]);
        assert_eq!(e.evaluate(&cells).jobs.len(), 1);
    }

    /// ADR-0032 SBX-6, ADR-0017-1: a stored run (from an untrusted document's `results/`) is
    /// held to the rules a fresh run is: a figure of a type that isn't allowlisted, a spec over
    /// 8 MB, an image that isn't an embedded PNG, endless text and too many outputs never reach
    /// the page; what is dropped says so.
    #[test]
    fn stored_outputs_are_checked_like_fresh_ones() {
        let cells = vec![py_cell("PY", "a0", "y = 1")];
        let mut e = Engine::new();
        e.python_available = true;
        e.env = "env".into();
        e.set_py_names("y = 1", PyNames { defines: vec!["y".into()], ..Default::default() });
        let k = e.evaluate(&cells).missing[0].clone();
        let png = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\nxx"));
        let mut outputs = vec![
            serde_json::json!({ "kind": "figure", "mime": "text/html", "spec": "{}", "summary": "" }),
            serde_json::json!({ "kind": "figure", "mime": "application/vnd.plotly.v1+json", "spec": format!("{{\"data\": [], \"t\": \"{}\"}}", "x".repeat(9 << 20)), "summary": "" }),
            serde_json::json!({ "kind": "image", "src": "https://evil.example/pixel.png", "width": 1, "height": 1 }),
            serde_json::json!({ "kind": "image", "src": "data:image/svg+xml;base64,PHN2Zy8+", "width": 1, "height": 1 }),
            serde_json::json!({ "kind": "image", "src": png, "width": 1, "height": 1 }),
            serde_json::json!({ "kind": "text", "text": "y".repeat(1 << 20) }),
        ];
        outputs.extend((0..2000).map(|i| serde_json::json!({ "kind": "text", "text": i.to_string() })));
        let record = RunRecord {
            cell_id: "PY".into(),
            input_hash: k.key.clone(),
            base_hash: Some(k.base.clone()),
            status: RunStatus::Done,
            values: serde_json::json!([]),
            outputs: serde_json::Value::Array(outputs),
            stdout: "z".repeat(50 << 20),
            stderr: String::new(),
            error: None,
            duration_ms: 1,
            env: "env".into(),
            computed_at_us: 1,
            computed_by: "user:someone@elsewhere".into(),
            doc_version: 1,
        };
        assert_eq!(e.use_stored(&cells, vec![record]), 1);
        let r = e.evaluate(&cells);
        let py = r.results["PY"].python.as_ref().unwrap();
        let o = &py.outputs;
        assert_eq!(o.len(), cruncha_kernel_py::limits::MAX_OUTPUTS + 1, "the cap and a note");
        let text = |i: usize| match &o[i] {
            OutputView::Text { text } => text.clone(),
            other => panic!("{i}: {other:?}"),
        };
        assert!(text(0).contains("not a figure type"), "{}", text(0));
        assert!(text(1).contains("over the 8 MB limit"), "{}", text(1));
        assert!(text(2).contains("only embedded PNG"), "{}", text(2));
        assert!(text(3).contains("only PNG"), "{}", text(3));
        assert!(matches!(&o[4], OutputView::Image { src, .. } if *src == png));
        assert!(text(5).len() <= cruncha_kernel_py::limits::MAX_TEXT + 3);
        assert!(text(o.len() - 1).contains("more outputs not shown"));
        assert!(!o.iter().any(|v| matches!(v, OutputView::Figure { .. })));
        assert!(py.stdout.len() < cruncha_kernel_py::limits::MAX_STREAM + 100 && py.stdout.contains("cut at"), "{}", py.stdout.len());
    }

    /// ADR-0038: code marked as new or changed at open says so, until it's approved.
    #[test]
    fn unvetted_code_says_so_until_approved() {
        let cells = vec![py_cell("OLD", "a0", "a = 1"), py_cell("NEW", "a1", "b = 2")];
        let mut e = Engine::new();
        e.python_available = true;
        e.trusted = true;
        e.set_py_names("a = 1", PyNames { defines: vec!["a".into()], ..Default::default() });
        e.set_py_names("b = 2", PyNames { defines: vec!["b".into()], ..Default::default() });
        e.approve_codes([crate::trusted_code::code_hash(CellKind::Python, "a = 1")]);
        e.mark_unvetted(&cells);
        assert_eq!(e.unvetted(&cells), vec!["NEW".to_owned()]);
        let r = e.evaluate(&cells);
        assert_eq!(r.jobs.iter().map(|j| j.id.as_str()).collect::<Vec<_>>(), vec!["OLD"]);
        let new = r.results["NEW"].python.as_ref().unwrap();
        assert_eq!((new.state, new.note.as_deref()), (PyState::Edited, Some(UNVETTED_NOTE)));
        e.approve(&cells[1..]);
        assert!(e.unvetted(&cells).is_empty());
    }

    const GOLDEN_HASH: &str = "a0945f69b484477f8210117d8a16fcaaf47694ca3477bce8caf3a4b86d6d7387";

    #[test]
    fn python_keys_follow_calc_values_and_the_environment() {
        let cells = vec![calc("A", "a0", "L = 2 m"), py_cell("PY", "a1", "y = L")];
        let mut e = Engine::new();
        e.python_available = true;
        e.trusted = true;
        e.approve(&cells);
        e.set_py_names("y = L", PyNames { defines: vec!["y".into()], reads: vec!["L".into()], ..Default::default() });
        let key = |e: &mut Engine, cells: &[Cell]| e.evaluate(cells).jobs[0].key.clone();
        let k1 = key(&mut e, &cells);
        assert_eq!(k1, key(&mut e, &cells), "same inputs, same key");
        assert_eq!(k1.len(), 64);
        let changed = vec![calc("A", "a0", "L = 3 m"), py_cell("PY", "a1", "y = L")];
        assert_ne!(k1, key(&mut e, &changed));
        e.env = "env-other".into();
        assert_ne!(k1, key(&mut e, &cells));
    }

    #[test]
    fn stored_runs_show_without_trust_and_feed_calcs() {
        let cells = vec![calc("A", "a0", "L = 2"), py_cell("PY", "a1", "y = L"), calc("B", "a2", "z = y + 1 = ?")];
        let mut e = Engine::new();
        e.python_available = true;
        e.computed_by = "user:me@here".into();
        e.set_py_names("y = L", PyNames { defines: vec!["y".into()], reads: vec!["L".into()], ..Default::default() });
        let run = e.evaluate(&cells);
        assert_eq!(run.results["PY"].python.as_ref().unwrap().state, PyState::Untrusted);
        let k = run.missing[0].clone();
        assert_eq!(run.keys["PY"], k);
        let (id, key) = (k.id.clone(), k.key.clone());
        let mut tmp = Engine::new();
        tmp.run(&[calc("T", "a", "y = 4")]);
        let plain = serde_json::to_value(tmp.vars.get("y").unwrap().to_plain()).unwrap();
        let record = RunRecord {
            cell_id: id,
            input_hash: key,
            base_hash: Some(k.base.clone()),
            status: RunStatus::Done,
            values: serde_json::json!([{ "name": "y", "summary": "4", "plain": plain }]),
            outputs: serde_json::json!([{ "kind": "text", "text": "hi" }]),
            stdout: String::new(),
            stderr: String::new(),
            error: None,
            duration_ms: 3,
            env: String::new(),
            computed_at_us: 1,
            computed_by: "user:them@there".into(),
            doc_version: 1,
        };
        assert_eq!(e.use_stored(&cells, vec![record]), 1);
        let run = e.evaluate(&cells);
        let py = run.results["PY"].python.as_ref().unwrap();
        assert_eq!(py.state, PyState::Done);
        assert!(py.stored.as_ref().unwrap().elsewhere);
        assert_eq!(py.outputs, vec![OutputView::Text { text: "hi".into() }]);
        assert!(run.missing.is_empty() && run.jobs.is_empty());
        assert!(run.results["B"].text.ends_with('5'), "{:?}", run.results["B"]);
    }

    /// A stored run as [`Engine::take_unstored`] gives it, for feeding back as `use_stored`.
    fn stored_from(e: &mut Engine, job: &PyJob, r: RunResult) -> RunRecord {
        e.record(job, Ok(r));
        e.take_unstored().pop().unwrap()
    }

    fn number(v: f64) -> serde_json::Value {
        serde_json::json!({"type": "number", "value": {"type": "float", "value": v}, "unit": null})
    }

    fn defined(name: &str, v: f64) -> RunResult {
        done(vec![cruncha_kernel_py::Defined { name: name.into(), summary: v.to_string(), plain: number(v) }])
    }

    /// ENG-3: Run on a cell whose stored result matches its inputs runs it; once it has run,
    /// its outcome stands again.
    #[test]
    fn run_ignores_a_matching_stored_result_until_the_cell_has_run() {
        let cells = vec![py_cell("R", "a0", "r = 1")];
        let mut e = Engine::new();
        e.python_available = true;
        e.trusted = true;
        names(&mut e, "r = 1", &["r"], &[]);
        e.approve(&cells);
        let job = e.evaluate(&cells).jobs.remove(0);
        let rec = stored_from(&mut e, &job, defined("r", 1.0));
        e.rerun(&["R".into()]);
        // What the stored-results lookup does next: it finds the run and offers it.
        let run = e.evaluate(&cells);
        assert_eq!(run.missing.len(), 1);
        e.use_stored(&cells, vec![rec]);
        let run = e.evaluate(&cells);
        assert_eq!(run.results["R"].python.as_ref().unwrap().state, PyState::Queued, "Run runs it");
        assert_eq!(run.jobs.len(), 1);
        e.record(&run.jobs[0], Ok(defined("r", 1.0)));
        let run = e.evaluate(&cells);
        assert!(run.jobs.is_empty(), "it ran: done");
        assert!(run.results["R"].python.as_ref().unwrap().stored.is_none());
        // A cell that can't run (untrusted) still shows its stored result after Run.
        let mut u = Engine::new();
        u.python_available = true;
        names(&mut u, "r = 1", &["r"], &[]);
        u.rerun(&["R".into()]);
        let k = u.evaluate(&cells).missing.remove(0);
        let mut rec = e.take_unstored().pop().unwrap();
        rec.input_hash = k.key;
        u.use_stored(&cells, vec![rec]);
        assert_eq!(u.evaluate(&cells).results["R"].python.as_ref().unwrap().state, PyState::Done);
    }

    /// ENG-1, ENG-2: a Python cell reading another Python cell is sent the key of the run the
    /// document shows for it; when the worker doesn't hold that run (its outcome came from
    /// the stored results, or the worker restarted), that cell runs first.
    #[test]
    fn a_python_input_the_worker_does_not_hold_runs_its_cell_first() {
        let mut cells = vec![calc("X", "a0", "x = 1"), py_cell("A", "a1", "a = x * 2"), py_cell("B", "a2", "b = a + 1")];
        let mut e = Engine::new();
        e.python_available = true;
        e.trusted = true;
        names(&mut e, "a = x * 2", &["a"], &["x"]);
        names(&mut e, "b = a + 1", &["b"], &["a"]);
        names(&mut e, "b = a + 10", &["b"], &["a"]);
        e.approve(&cells);
        // x = 1: A, then B, which names A's key.
        let a1 = e.evaluate_refilling(&cells).jobs.remove(0);
        assert_eq!(a1.id, "A");
        assert_eq!(a1.request.key, a1.key, "the worker keeps A's values with its key");
        let a1_run = stored_from(&mut e, &a1, defined("a", 2.0));
        let b1 = e.evaluate_refilling(&cells).jobs.remove(0);
        assert_eq!(b1.request.python_inputs, [("a".to_string(), a1.key.clone())].into());
        let b1_run = stored_from(&mut e, &b1, defined("b", 3.0));
        // x = 2: both run again; the worker holds A's x = 2 run.
        cells[0].source = "x = 2".into();
        let a2 = e.evaluate_refilling(&cells).jobs.remove(0);
        assert_ne!(a2.key, a1.key);
        e.record(&a2, Ok(defined("a", 4.0)));
        let b2 = e.evaluate_refilling(&cells).jobs.remove(0);
        e.record(&b2, Ok(defined("b", 5.0)));
        // Back to x = 1: both from the stored results.
        cells[0].source = "x = 1".into();
        e.evaluate(&cells);
        e.use_stored(&cells, vec![a1_run, b1_run]);
        let run = e.evaluate_refilling(&cells);
        assert!(run.jobs.is_empty() && run.refill.is_empty(), "nothing runs");
        assert_eq!(run.results["A"].values[0].tex, "2");
        // B is edited and run: A's shown run (x = 1) isn't in the worker, so A runs first.
        cells[2].source = "b = a + 10".into();
        e.approve(&cells[2..]);
        e.rerun(&["B".into()]);
        let run = e.evaluate(&cells);
        assert_eq!(run.refill, vec!["A".to_string()]);
        assert!(run.jobs.is_empty(), "B waits; without refilling nothing is sent");
        assert_eq!(run.results["B"].python.as_ref().unwrap().state, PyState::Queued);
        let run = e.evaluate_refilling(&cells);
        assert_eq!(run.jobs.len(), 1);
        assert_eq!((run.jobs[0].id.as_str(), run.jobs[0].key.as_str()), ("A", a1.key.as_str()));
        e.record(&run.jobs[0], Ok(defined("a", 2.0)));
        let b = e.evaluate_refilling(&cells).jobs.remove(0);
        assert_eq!(b.id, "B");
        assert_eq!(b.request.python_inputs["a"], a1.key, "the run the document shows");
        // After a worker restart nothing is held: B's next run waits for A again.
        e.record(&b, Ok(defined("b", 12.0)));
        e.python_restarted();
        e.rerun(&["B".into()]);
        let run = e.evaluate_refilling(&cells);
        assert_eq!(run.jobs[0].id, "A");
        // A failed run of A leaves nothing held: B is blocked, not sent.
        e.record(&run.jobs[0], Err("the Python worker stopped".into()));
        let run = e.evaluate_refilling(&cells);
        assert!(run.jobs.is_empty());
        assert_eq!(run.results["B"].python.as_ref().unwrap().state, PyState::Blocked);
    }
}
