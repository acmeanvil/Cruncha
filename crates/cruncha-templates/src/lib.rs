// SPDX-License-Identifier: GPL-3.0-or-later

//! Calculation templates and snippets (ADR-0014).
//!
//! A template is a `<id>.cruncha.md` file: TOML front matter between `+++` lines (the
//! [`Manifest`]: id, version, title, inputs, outputs, references, worked-example tests), then
//! the cells in order. Prose is Markdown; each calc, Python, Rust or TeX cell is a fenced block
//! whose info string names the kind and may set attributes (```` ```calc {description="…"} ````).
//! A calc fence holds one calc, or a group of steps to one answer, each step's description on
//! a `>` line before it.
//! Snippets use the same format with only `id`, `version` and `title` required.
//!
//! This crate reads the format ([`parse`]), checks it ([`validate`]) and runs its worked
//! examples with Cruncha's own calc engine ([`run_tests`]; code cells through a
//! [`CodeRunner`], [`run_tests_with`]). Inserting a template into a document (renames,
//! provenance) is the app's (ADR-0014 §3).
//!
//! A table template (ADR-0027) also has a `[table]`: a standard's size table. A row picked
//! from it inserts as one calc per column, then the cells ([`table_cells`]).
//!
//! A set of constants (ADR-0043) has a `[constants]` instead: a published table of constants,
//! each inserted as one calc with its name, edition and uncertainty ([`constant_cells`]).
//!
//! A template or table template may have a `[figure]` (ADR-0049): a labelled sketch as a list
//! of shapes, its labels checked against the template's names and drawn by [`figure::render`].
//! A file with one is `cruncha-template = 2`.
//!
//! A materials library (ADR-0051) is a `*.cruncha-materials.json` file, not a template: its
//! materials' properties, curves and fits insert as calcs ([`materials::material_cells`]).

use std::collections::BTreeMap;

use cruncha_eval::{Num, Options, Plain, UnitAware, Vars};
use serde::{Deserialize, Serialize};

mod constants;
pub mod figure;
pub mod materials;
pub mod materials_import;
mod table;
pub use constants::{Constant, Constants, constant_cells};
pub use figure::Figure;
pub use table::{Column, Table, Value, table_cells};

/// The format of a template without a figure (`cruncha-template = 1`).
pub const FORMAT: u32 = 1;

/// The format of a template with a `[figure]` (ADR-0049): a Cruncha that reads only 1 refuses it.
pub const FIGURE_FORMAT: u32 = 2;

/// The front matter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(rename = "cruncha-template")]
    pub format: u32,
    /// Dotted and stable (`structural.bolts.shearTension`): provenance in documents points to
    /// it, so it never changes once published.
    pub id: String,
    /// `major.minor.patch`.
    pub version: String,
    pub title: String,
    #[serde(default)]
    pub summary: Option<String>,
    /// The category path (`["Structural engineering", "Connections"]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub category: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Where it was converted from (`lacewing:structural.bolts`).
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    /// Names the template defines with a placeholder value, for the user to set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<String>,
    /// Names the template promises.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<String>,
    /// Why no worked example can check the template against something other than its own
    /// formula (no published example, table value, closed form or second method exists): a
    /// built-in template has a case with a [`TestCase::basis`] or says why not (ADR-0032 TPL-2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_independent_case: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<Reference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<TestCase>,
    /// A table template's size table (ADR-0027): the user picks a row, which inserts as calcs
    /// before the cells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<Table>,
    /// A set of constants (ADR-0043): the user picks constants, each inserted as a calc.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constants: Option<Constants>,
    /// Its figure (ADR-0049): what each variable is, drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure: Option<Figure>,
    /// The images its prose uses (ADR-0031 item 13), in the file itself so a template is one
    /// file wherever it goes: `[[asset]]` tables, last in the front matter.
    #[serde(default, rename = "asset", skip_serializing_if = "Vec::is_empty")]
    pub assets: Vec<Asset>,
}

/// An image a template's prose shows: its bytes, base64, named by their SHA-256 as in a
/// document's `assets/` (`![…](cruncha-asset:<sha256>)` refers to it).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub sha256: String,
    pub mime: String,
    pub data: String,
}

/// The most image bytes one template carries.
pub const MAX_ASSET_BYTES: usize = 10 << 20;

impl Asset {
    /// An asset of these bytes.
    pub fn new(bytes: &[u8], mime: &str) -> Asset {
        use base64::Engine;
        Asset { sha256: sha256_hex(bytes), mime: mime.to_owned(), data: base64::engine::general_purpose::STANDARD.encode(bytes) }
    }

    /// Its bytes, if the data decodes and matches its name.
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        use base64::Engine;
        let b = base64::engine::general_purpose::STANDARD.decode(self.data.split_whitespace().collect::<String>()).map_err(|e| format!("asset {}: {e}", short(&self.sha256)))?;
        if sha256_hex(&b) != self.sha256 {
            return Err(format!("asset {}: its data isn't what its name says", short(&self.sha256)));
        }
        Ok(b)
    }
}

fn short(h: &str) -> &str {
    &h[..h.len().min(12)]
}

fn sha256_hex(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// The image hashes a template's prose uses, in order.
pub fn image_assets(cells: &[Cell]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in cells {
        if let Cell::Prose { source } = c {
            for h in cruncha_prose::assets(&cruncha_prose::parse_json(source)) {
                if !out.contains(&h) {
                    out.push(h);
                }
            }
        }
    }
    out
}

/// A source: a work, its edition and where in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub work: String,
    #[serde(default)]
    pub edition: Option<String>,
    /// Section, clause, equation, table or example.
    #[serde(default)]
    pub locator: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

/// A worked example: input values, and the outputs they must give.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestCase {
    pub name: String,
    /// Where the numbers come from.
    #[serde(default)]
    pub source: Option<String>,
    /// How the expected values were found without the template's own formula (one of
    /// [`BASES`]); `source` then cites the work or shows the arithmetic. None: a hand check of
    /// the template's own formula.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basis: Option<String>,
    /// Input values as calc literals (`"0.75 in"`), replacing the placeholders.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, String>,
    /// Expected values as calc literals (`"17.9 kips"`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub expect: BTreeMap<String, String>,
    /// Relative tolerance: `"0.3%"` or `"0.003"`. Default 1e-9.
    #[serde(default)]
    pub tolerance: Option<String>,
    /// `"pass"`: every `@test` holds; `"fail"`: at least one doesn't.
    #[serde(default)]
    pub checks: Option<String>,
    /// How many figures the code cells show (ADR-0017).
    #[serde(default)]
    pub figures: Option<usize>,
}

/// A worked example's [`TestCase::basis`]: where its expected values come from, outside the
/// template's own formula (ADR-0032 pattern 7).
pub const BASES: &[(&str, &str)] = &[
    ("published", "a worked example, problem or design example in a cited work"),
    ("table", "a value tabulated or charted in a cited work"),
    ("closed-form", "a limiting case with a known exact answer"),
    ("other-method", "a hand calculation by a different method from the template's"),
];

/// Runs a template's code cells for its worked examples. The library test gives it a real
/// Python worker; without one, templates with code cells are skipped.
pub trait CodeRunner {
    /// Start a test case afresh (no names left from the last one).
    fn reset(&mut self) -> Result<(), String>;
    /// What the cell defines and reads.
    fn scan(&mut self, lang: &str, source: &str) -> Result<(Vec<String>, Vec<String>), String>;
    /// Run the cell. `inputs` are the calc values it reads; `code_inputs` are names it reads
    /// that earlier code cells defined (already in the worker).
    fn run(&mut self, lang: &str, source: &str, defines: &[String], inputs: BTreeMap<String, Plain>, code_inputs: Vec<String>)
    -> Result<CodeOutcome, String>;
}

/// What a code cell gave back.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CodeOutcome {
    /// Each name it defined that converts to a calc value.
    pub defined: BTreeMap<String, Plain>,
    /// How many figures it showed.
    pub figures: usize,
}

/// One cell of a template, without an id or order key (those are made on insert).
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    /// ProseMirror JSON, as documents store prose (`cruncha_prose::to_json`).
    Prose { source: String },
    Calc { source: String, description: Option<String> },
    /// `python`, `rust` or `tex`.
    Code { lang: String, source: String, description: Option<String> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub manifest: Manifest,
    pub cells: Vec<Cell>,
}

/// A template as a `.cruncha.md` file that [`parse`] reads back as the same template: the
/// manifest as TOML, then each cell (prose as Markdown, one fence per calc or code cell).
pub fn write(t: &Template) -> Result<String, String> {
    // The format follows the figure: 2 with one, 1 without (ADR-0049 §1).
    let mut manifest = t.manifest.clone();
    manifest.format = manifest.needed_format();
    let front = toml::to_string(&manifest).map_err(|e| format!("front matter: {e}"))?;
    let mut out = format!("+++\n{}+++\n", front);
    for c in &t.cells {
        let block = match c {
            Cell::Prose { source } => {
                let md = cruncha_prose::to_markdown(&cruncha_prose::parse_json(source));
                if md.trim().is_empty() {
                    continue;
                }
                md
            }
            Cell::Calc { source, description } => fence("calc", source, description.as_deref()),
            Cell::Code { lang, source, description } => fence(lang, source, description.as_deref()),
        };
        out.push('\n');
        out.push_str(block.trim_end());
        out.push('\n');
    }
    Ok(out)
}

/// A fenced cell, its description as an attribute; the fence is longer than any run of its
/// character in the source. CommonMark reads backslash escapes in the info string, so the
/// attribute's own escapes (`\"`, `\\`) are escaped again; a description with a backtick
/// takes a `~~~` fence, since a backtick fence's info string can't hold one.
fn fence(lang: &str, source: &str, description: Option<&str>) -> String {
    let description = description.map(str::trim).filter(|d| !d.is_empty());
    let mark = if description.is_some_and(|d| d.contains('`')) { '~' } else { '`' };
    let mut longest = 0;
    let mut run = 0;
    for ch in source.chars() {
        run = if ch == mark { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let ticks = mark.to_string().repeat(longest.max(2) + 1);
    let attrs = match description {
        Some(d) => {
            let attr = d.replace('\\', "\\\\").replace('"', "\\\"");
            format!(" {{description=\"{}\"}}", attr.replace('\\', "\\\\"))
        }
        None => String::new(),
    };
    format!("{ticks}{lang}{attrs}\n{}\n{ticks}", source.trim_end_matches('\n'))
}

/// The names calcs define with a placeholder value (`h = 4 in _`): a snippet's inputs, in
/// document order.
pub fn placeholder_inputs(cells: &[Cell]) -> Vec<String> {
    let o = opts();
    let mut out = Vec::new();
    for c in cells {
        if let Cell::Calc { source, .. } = c
            && source.trim_end().ends_with('_')
            && let Ok(stmt) = cruncha_eval::prepare(source, &o)
        {
            for n in stmt.defines {
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
    }
    out
}

/// A template file found in a library folder.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Relative to the folder, with `/` separators.
    pub path: String,
    /// The template, or why it doesn't read.
    pub template: Result<Template, String>,
}

/// Every `*.cruncha.md` file under `dir` (sorted by path; hidden folders such as `.trash`
/// skipped). A missing folder is an empty library.
pub fn load_dir(dir: &std::path::Path) -> Vec<Entry> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<Entry>) {
        let Ok(read) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = read.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = e.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if name.ends_with(".cruncha.md") {
                let rel = path.strip_prefix(root).unwrap_or(&path);
                let rel = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
                let template = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| parse(&t));
                out.push(Entry { path: rel, template });
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Read a `.cruncha.md` file.
pub fn parse(text: &str) -> Result<Template, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = text
        .strip_prefix("+++\n")
        .or_else(|| text.strip_prefix("+++\r\n"))
        .ok_or("a template starts with a +++ line (its TOML front matter)")?;
    let end = rest
        .find("\n+++\n")
        .or_else(|| rest.find("\n+++\r\n"))
        .or_else(|| rest.strip_suffix("\n+++").map(|r| r.len()))
        .ok_or("the front matter ends with a +++ line")?;
    let mut manifest: Manifest = toml::from_str(&rest[..end]).map_err(|e| format!("front matter: {e}"))?;
    // Names as a calc reads them: `λ_1` is `λ₁` (a trailing numeric subscript).
    let name = |n: &String| cruncha_lang::hurmet::check_for_numeric_subscript(n);
    manifest.inputs = manifest.inputs.iter().map(name).collect();
    manifest.outputs = manifest.outputs.iter().map(name).collect();
    for t in &mut manifest.tests {
        t.inputs = std::mem::take(&mut t.inputs).into_iter().map(|(k, v)| (name(&k), v)).collect();
        t.expect = std::mem::take(&mut t.expect).into_iter().map(|(k, v)| (name(&k), v)).collect();
    }
    let body = rest[end + 4..].trim_start_matches(['\r', '\n']);
    let cells = cruncha_prose::from_markdown(body)
        .into_iter()
        .map(|p| match p {
            cruncha_prose::Piece::Prose(b) => Cell::Prose { source: cruncha_prose::to_json(&b) },
            cruncha_prose::Piece::Calc { source, mut attrs } => Cell::Calc { source, description: attrs.remove("description") },
            cruncha_prose::Piece::Code { lang, source, mut attrs } => {
                Cell::Code { lang, source, description: attrs.remove("description") }
            }
        })
        .collect();
    Ok(Template { manifest, cells })
}

pub(crate) fn opts() -> Options {
    Options { unit_aware: UnitAware::Always, ..Options::default() }
}

/// What each calc cell defines (empty for one that doesn't prepare).
fn calc_defines(t: &Template) -> Vec<(usize, Vec<String>)> {
    let o = opts();
    t.cells
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match c {
            Cell::Calc { source, .. } => Some((i, cruncha_eval::prepare(source, &o).map(|s| s.defines).unwrap_or_default())),
            _ => None,
        })
        .collect()
}

/// Everything wrong with a template, in words (empty: it's valid). Calcs are evaluated at
/// their placeholder values; code cells aren't run here.
pub fn validate(t: &Template) -> Vec<String> {
    let m = &t.manifest;
    let mut problems = Vec::new();
    if m.format != FORMAT && m.format != FIGURE_FORMAT {
        problems.push(format!("cruncha-template is {}; this Cruncha reads {FORMAT} and {FIGURE_FORMAT}", m.format));
    } else if m.format != m.needed_format() {
        problems.push(match m.figure {
            Some(_) => format!("a template with a [figure] is cruncha-template = {FIGURE_FORMAT}"),
            None => format!("cruncha-template = {FIGURE_FORMAT} is for a template with a [figure]; this one is {FORMAT}"),
        });
    }
    if let Some(f) = &m.figure {
        if m.constants.is_some() {
            problems.push("a set of constants has no figure".into());
        } else {
            problems.extend(figure::validate(f, &figure_names(m)));
        }
    }
    let segment_ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !m.id.split('.').all(segment_ok) {
        problems.push(format!("id {:?}: dotted segments of letters, digits, _ and -", m.id));
    }
    let parts: Vec<&str> = m.version.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.parse::<u64>().is_err()) {
        problems.push(format!("version {:?}: major.minor.patch", m.version));
    }
    if m.title.trim().is_empty() {
        problems.push("the title is empty".into());
    }
    // A table template's cells read the row's values: checked with rows (ADR-0027 §4).
    if m.table.is_some() && m.constants.is_some() {
        problems.push("a template has a [table] or [constants], not both".into());
    }
    if let Some(table) = &m.table {
        problems.extend(table::validate_table(t, table));
        if !m.inputs.is_empty() || !m.tests.is_empty() {
            problems.push("a table template has no inputs or worked examples: its rows are its values".into());
        }
        return problems;
    }
    // A set of constants has no cells: its rows are its calcs (ADR-0043 §5).
    if let Some(set) = &m.constants {
        problems.extend(constants::validate_constants(t, set));
        if !m.inputs.is_empty() || !m.outputs.is_empty() || !m.tests.is_empty() {
            problems.push("a set of constants has no inputs, outputs or worked examples: its rows are its values".into());
        }
        return problems;
    }
    let defines = calc_defines(t);
    let defined_by = |name: &str| defines.iter().find(|(_, d)| d.iter().any(|n| n == name)).map(|(i, _)| *i);
    let has_code = t.cells.iter().any(|c| matches!(c, Cell::Code { .. }));
    for name in &m.inputs {
        match defined_by(name) {
            Some(i) => {
                if let Cell::Calc { source, .. } = &t.cells[i]
                    && !source.trim_end().ends_with('_')
                {
                    problems.push(format!("input {name} is defined without a placeholder (end its value with _)"));
                }
            }
            None => problems.push(format!("input {name} isn't defined by a calc")),
        }
    }
    for name in &m.outputs {
        if defined_by(name).is_none() && !has_code {
            problems.push(format!("output {name} isn't defined"));
        }
    }
    // Every calc evaluates, in order, at the placeholder values.
    let o = opts();
    let mut vars = Vars::new();
    let mut defined: Vec<String> = Vec::new();
    for c in &t.cells {
        if let Cell::Calc { source, .. } = c {
            match cruncha_eval::prepare(source, &o) {
                Err(e) => problems.push(format!("calc {source:?} doesn't parse: {e}")),
                Ok(stmt) => {
                    // A document refuses a second definition (ADR-0004), so a template must
                    // not have one; and the engine's lints are problems here (ADR-0025).
                    for name in &stmt.defines {
                        if defined.contains(name) {
                            problems.push(format!("calc {source:?} defines {name} again"));
                        } else {
                            defined.push(name.clone());
                        }
                    }
                    for w in cruncha_eval::lints(source, &stmt) {
                        problems.push(format!("calc {source:?}: {w}"));
                    }
                    let out = cruncha_eval::evaluate(&stmt, &vars, &o);
                    // A calc reading a code cell's names can't evaluate here.
                    if let Some(e) = out.error
                        && !has_code
                    {
                        problems.push(format!("calc {source:?}: {e}"));
                    }
                    for (n, v) in out.values {
                        vars.insert(n, v);
                    }
                }
            }
        }
    }
    for (k, case) in m.tests.iter().enumerate() {
        let label = if case.name.is_empty() { format!("test {}", k + 1) } else { format!("test {:?}", case.name) };
        for name in case.inputs.keys() {
            if !m.inputs.contains(name) {
                problems.push(format!("{label}: {name} isn't one of the template's inputs"));
            }
        }
        if case.expect.is_empty() && case.checks.is_none() {
            problems.push(format!("{label} expects nothing"));
        }
        if let Some(tol) = &case.tolerance
            && parse_tolerance(tol).is_none()
        {
            problems.push(format!("{label}: tolerance {tol:?} is not \"0.3%\" or a number"));
        }
        if let Some(c) = &case.checks
            && c != "pass"
            && c != "fail"
        {
            problems.push(format!("{label}: checks is \"pass\" or \"fail\", not {c:?}"));
        }
        if let Some(b) = &case.basis {
            if !BASES.iter().any(|(k, _)| k == b) {
                let kinds: Vec<&str> = BASES.iter().map(|(k, _)| *k).collect();
                problems.push(format!("{label}: basis is one of {}, not {b:?}", kinds.join(", ")));
            }
            if case.source.as_deref().is_none_or(|s| s.trim().is_empty()) {
                problems.push(format!("{label}: a case with a basis says in its source where the numbers come from"));
            }
        }
    }
    if let Some(why) = &m.no_independent_case {
        if why.trim().is_empty() {
            problems.push("no_independent_case says why; it is empty".into());
        }
        if m.tests.iter().any(|c| c.basis.is_some()) {
            problems.push("no_independent_case is set, but a worked example has a basis: remove it".into());
        }
    }
    // Images (ADR-0031 item 13): every one the prose shows is in the file, intact; none extra.
    let used = image_assets(&t.cells);
    let mut total = 0;
    for h in &used {
        match m.assets.iter().find(|a| &a.sha256 == h) {
            None => problems.push(format!("an image ({}) isn't in the template's [[asset]] list", short(h))),
            Some(a) => match a.bytes() {
                Ok(b) => total += b.len(),
                Err(e) => problems.push(e),
            },
        }
    }
    for a in &m.assets {
        if !used.contains(&a.sha256) {
            problems.push(format!("asset {} isn't used by any image", short(&a.sha256)));
        }
    }
    if total > MAX_ASSET_BYTES {
        problems.push(format!("its images are {} MB; a template carries up to {} MB", total >> 20, MAX_ASSET_BYTES >> 20));
    }
    problems
}

/// The names a figure's labels may use: the inputs and outputs, or a table's column names
/// and symbols.
pub fn figure_names(m: &Manifest) -> Vec<String> {
    let mut names: Vec<String> = m.inputs.iter().chain(&m.outputs).cloned().collect();
    if let Some(t) = &m.table {
        for c in &t.columns {
            names.push(c.var.clone());
            names.push(c.symbol.clone());
        }
    }
    names
}

impl Manifest {
    /// The format this manifest's file needs: [`FIGURE_FORMAT`] with a figure, else [`FORMAT`].
    pub fn needed_format(&self) -> u32 {
        if self.figure.is_some() { FIGURE_FORMAT } else { FORMAT }
    }
}

/// What a built-in calculation template needs beyond being valid (ADR-0014 §6, ADR-0032
/// TPL-2 and TPL-3; the library test and the check example ask it):
///
/// - a worked example whose expected values come from outside the template's own formula: a
///   case with a [`TestCase::basis`], or one whose `source` names a published example,
///   problem, table, figure or equation (the cases written before `basis` existed); or else
///   [`Manifest::no_independent_case`] saying why there is none;
/// - every output expected by at least one case.
///
/// Table templates and snippets (no outputs, no cases) have nothing to answer here.
pub fn library_problems(t: &Template) -> Vec<String> {
    let m = &t.manifest;
    let mut problems = Vec::new();
    if m.table.is_some() || (m.tests.is_empty() && m.outputs.is_empty()) {
        return problems;
    }
    let independent = m.tests.iter().any(|c| c.basis.is_some() || c.source.as_deref().is_some_and(cites_published_case));
    if !independent && m.no_independent_case.is_none() {
        problems.push(
            "every worked example checks the template against its own formula: add a case with a basis (published, table, \
             closed-form or other-method), or say in no_independent_case why there can't be one"
                .into(),
        );
    }
    let name = |n: &String| cruncha_lang::hurmet::check_for_numeric_subscript(n);
    for out in &m.outputs {
        let o = name(out);
        if !m.tests.iter().any(|c| c.expect.keys().any(|k| name(k) == o)) {
            problems.push(format!("output {out} isn't expected by any worked example"));
        }
    }
    problems
}

/// Whether a case's source names a published example, problem, table, figure or equation
/// (`Shigley 10th Ex. 8-1`, `Table 3-23`, `after Den Hartog §20i`), not only "By hand".
fn cites_published_case(source: &str) -> bool {
    const MARKS: &[&str] = &["Example", "Ex.", "Problem", "Prob.", "Table", "Fig.", "Figure", "Eq.", "Sample"];
    if MARKS.iter().any(|w| source.contains(w)) {
        return true;
    }
    // "Case 3" of a cited work; "after Marks 10th Sec. 3.3": a number quoted from a named work.
    let followed = |pat: &str, f: fn(char) -> bool| source.match_indices(pat).any(|(i, _)| source[i + pat.len()..].chars().next().is_some_and(f));
    followed("Case ", |c| c.is_ascii_digit()) || followed("after ", char::is_uppercase)
}

fn parse_tolerance(s: &str) -> Option<f64> {
    let s = s.trim();
    match s.strip_suffix('%') {
        Some(p) => p.trim().parse::<f64>().ok().map(|x| x / 100.0),
        None => s.parse().ok(),
    }
}

/// A test case's outcome.
#[derive(Debug, Clone, PartialEq)]
pub struct TestReport {
    pub name: String,
    pub passed: bool,
    /// One line per expected value or check, and any error.
    pub lines: Vec<String>,
    /// Why it wasn't run (code cells, which need the app's workers).
    pub skipped: Option<String>,
}

/// A value in SI base units with its dimensions, if it is a real number.
fn si(v: &cruncha_eval::Value) -> Option<(f64, Vec<f64>)> {
    match v.to_plain() {
        Plain::Number { value, unit } => {
            let x = match value {
                Num::Float { value } => value,
                Num::Exact { num, den } => num.parse::<f64>().ok()? / den.parse::<f64>().ok()?,
            };
            Some(match unit {
                Some(u) => ((x + u.gauge) * u.factor, u.dims.to_vec()),
                None => (x, vec![0.0; 8]),
            })
        }
        _ => None,
    }
}

/// A value as a worked example compares it.
enum Measured {
    Scalar,
    /// A vector or matrix, row-major, in SI, with its dimensions.
    Array(Vec<f64>, Vec<f64>),
    Text(String),
}

fn measured(v: &cruncha_eval::Value) -> Option<Measured> {
    match v.to_plain() {
        Plain::Array { values, unit, .. } => Some(match unit {
            Some(u) => Measured::Array(values.iter().map(|x| (x + u.gauge) * u.factor).collect(), u.dims.to_vec()),
            None => Measured::Array(values, vec![0.0; 8]),
        }),
        Plain::Text { value } => Some(Measured::Text(value)),
        _ => si(v).map(|_| Measured::Scalar),
    }
}

/// Run every worked example: each test's inputs replace the placeholders, the calcs are
/// evaluated in order, and the expected outputs are compared in SI within the tolerance.
/// Templates with code cells are skipped (see [`run_tests_with`]).
pub fn run_tests(t: &Template) -> Vec<TestReport> {
    run_tests_with(t, None)
}

/// [`run_tests`], with code cells run by `runner` in document order between the calcs.
pub fn run_tests_with(t: &Template, mut runner: Option<&mut dyn CodeRunner>) -> Vec<TestReport> {
    let has_code = t.cells.iter().any(|c| matches!(c, Cell::Code { .. }));
    let defines = calc_defines(t);
    let o = opts();
    t.manifest
        .tests
        .iter()
        .map(|case| {
            if has_code && runner.is_none() {
                return TestReport {
                    name: case.name.clone(),
                    passed: false,
                    lines: Vec::new(),
                    skipped: Some("the template has code cells and no worker was given".into()),
                };
            }
            let mut lines = Vec::new();
            let mut passed = true;
            let mut vars = Vars::new();
            let mut checks: Vec<(String, Option<bool>)> = Vec::new();
            let mut figures = 0;
            let mut code_names: Vec<String> = Vec::new();
            if let Some(r) = runner.as_deref_mut()
                && let Err(e) = r.reset()
            {
                passed = false;
                lines.push(format!("the worker didn't reset: {e}"));
            }
            for (i, c) in t.cells.iter().enumerate() {
                if let (Cell::Code { lang, source, .. }, Some(r)) = (c, runner.as_deref_mut()) {
                    let first = source.lines().next().unwrap_or_default();
                    let ran = r.scan(lang, source).and_then(|(defs, reads)| {
                        let mut inputs = BTreeMap::new();
                        let mut from_code = Vec::new();
                        for n in reads {
                            if code_names.contains(&n) {
                                from_code.push(n);
                            } else if let Some(v) = vars.get(&n) {
                                inputs.insert(n, v.to_plain());
                            }
                        }
                        r.run(lang, source, &defs, inputs, from_code).map(|out| (defs, out))
                    });
                    match ran {
                        Err(e) => {
                            passed = false;
                            lines.push(format!("{lang} cell \"{first}\": {e}"));
                        }
                        Ok((defs, out)) => {
                            code_names.extend(defs);
                            figures += out.figures;
                            for (n, p) in out.defined {
                                match cruncha_eval::Value::from_plain(&p) {
                                    Ok(v) => {
                                        vars.insert(n, v);
                                    }
                                    Err(e) => lines.push(format!("note: {n} from the {lang} cell isn't a calc value ({e})")),
                                }
                            }
                        }
                    }
                    continue;
                }
                let Cell::Calc { source, .. } = c else { continue };
                let defs = defines.iter().find(|(j, _)| *j == i).map(|(_, d)| d.as_slice()).unwrap_or(&[]);
                let source = match defs {
                    [name] if case.inputs.contains_key(name) => format!("{name} = {}", case.inputs[name]),
                    _ => source.clone(),
                };
                match cruncha_eval::prepare(&source, &o) {
                    Err(e) => {
                        passed = false;
                        lines.push(format!("calc {source:?} doesn't parse: {e}"));
                    }
                    Ok(stmt) => {
                        let out = cruncha_eval::evaluate(&stmt, &vars, &o);
                        if let Some(e) = &out.error {
                            passed = false;
                            lines.push(format!("calc {source:?}: {e}"));
                        }
                        if source.trim_start().starts_with("@test") {
                            checks.push((source.clone(), out.check));
                        }
                        for (n, v) in out.values {
                            vars.insert(n, v);
                        }
                    }
                }
            }
            let tol = case.tolerance.as_deref().and_then(parse_tolerance).unwrap_or(1e-9);
            for (name, want) in &case.expect {
                let mut scratch = Vars::new();
                cruncha_eval::calculate(&format!("expected = {want}"), &mut scratch, &o);
                let expected = scratch.get("expected");
                // A vector or matrix, element by element; text exactly.
                if let Some(e) = expected.and_then(|e| measured(e).filter(|m| !matches!(m, Measured::Scalar))) {
                    let (ok, got) = match (vars.get(name).and_then(measured), &e) {
                        (Some(Measured::Text(g)), Measured::Text(w)) => (g == *w, format!("{g:?}")),
                        (Some(Measured::Array(g, gd)), Measured::Array(w, wd)) => {
                            let close = |a: f64, b: f64| if b == 0.0 { a.abs() <= tol } else { ((a - b) / b).abs() <= tol };
                            let ok = gd == *wd && g.len() == w.len() && g.iter().zip(w).all(|(a, b)| close(*a, *b));
                            (ok, format!("{} values in SI {g:?}{}", g.len(), if gd != *wd { " (different dimensions)" } else { "" }))
                        }
                        (Some(_), _) => (false, "a value of another kind".into()),
                        (None, _) => (false, "nothing (not defined)".into()),
                    };
                    passed &= ok;
                    lines.push(format!("{} {name}: expected {want}, got {got}", if ok { "ok" } else { "FAIL" }));
                    continue;
                }
                let got = vars.get(name).and_then(si);
                let expected = expected.and_then(si);
                match (got, expected) {
                    (Some((g, gd)), Some((e, ed))) => {
                        let rel = if e == 0.0 { g.abs() } else { ((g - e) / e).abs() };
                        let ok = gd == ed && rel <= tol;
                        passed &= ok;
                        lines.push(format!(
                            "{} {name}: expected {want}, got {}{}",
                            if ok { "ok" } else { "FAIL" },
                            g / if e == 0.0 { 1.0 } else { e / want_number(want).unwrap_or(e) },
                            if gd != ed { " (different dimensions)" } else { "" }
                        ));
                    }
                    (None, _) => {
                        passed = false;
                        lines.push(format!("FAIL {name}: not defined, or not a number"));
                    }
                    (_, None) => {
                        passed = false;
                        lines.push(format!("FAIL {name}: the expected value {want:?} doesn't evaluate"));
                    }
                }
            }
            if let Some(want) = case.figures {
                let ok = figures == want;
                passed &= ok;
                lines.push(format!("{} figures: expected {want}, got {figures}", if ok { "ok" } else { "FAIL" }));
            }
            if let Some(want) = &case.checks {
                // "fail" means a check evaluated and doesn't hold; one that wasn't evaluated
                // (an error before it) is neither.
                let all = checks.iter().all(|(_, c)| *c == Some(true));
                let one_fails = checks.iter().any(|(_, c)| *c == Some(false));
                let ok = if want == "pass" { all } else { one_fails };
                passed &= ok;
                lines.push(format!(
                    "{} checks: expected {want}; {}",
                    if ok { "ok" } else { "FAIL" },
                    checks
                        .iter()
                        .map(|(s, c)| format!("{} {}", s.trim_start_matches("@test").trim(), match c {
                            Some(true) => "OK",
                            Some(false) => "NOT OK",
                            None => "not evaluated",
                        }))
                        .collect::<Vec<_>>()
                        .join("; ")
                ));
            }
            TestReport { name: case.name.clone(), passed, lines, skipped: None }
        })
        .collect()
}

/// The number at the start of a literal (`"17.9 kips"` → 17.9), to report results in the
/// expected value's unit.
fn want_number(want: &str) -> Option<f64> {
    let n: String = want.trim().chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | 'e' | 'E' | '+')).collect();
    n.parse().ok().filter(|x: &f64| *x != 0.0)
}
