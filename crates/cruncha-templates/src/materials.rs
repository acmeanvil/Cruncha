// SPDX-License-Identifier: GPL-3.0-or-later

//! Materials libraries (ADR-0051): a `*.cruncha-materials.json` file of materials, each with its
//! scalar properties, its curves (a property against temperature, an S-N curve, a creep series),
//! its fits (strain-life) and its other facts (weld fillers, insulation), every item citing its
//! source. A library is data the app reads; a material's picks, or its whole record, are
//! inserted as cells ([`material_cells`]) through ADR-0014's insert path.
//!
//! A scalar inserts as a calc, `E = 205 GPa`, described by its name, basis and source. A curve
//! inserts as a one-line function holding its points, `E_T(T) = lerp([…] '°C', […] 'GPa', T)`,
//! then an ADR-0050 chart of it. A fit inserts its parameters as calcs and its formula as a
//! function of them. Shear modulus, when the record has E and ν but no G, inserts as its formula.

use std::collections::BTreeSet;

use cruncha_eval::{Options, UnitAware, Vars};
use serde::{Deserialize, Serialize};

use crate::Cell;

/// The file's `format` field.
pub const FORMAT: &str = "cruncha-materials";
/// The newest `version` this reader knows.
pub const VERSION: u32 = 1;

/// The source licences the built-in library may cite (ADR-0051 §2, item 1): US government work
/// in the public domain, and Cruncha's own generic materials.
pub const BUILTIN_LICENCES: [&str; 2] = ["public-domain", "cruncha"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub format: String,
    pub version: u32,
    pub library: LibraryInfo,
    pub sources: Vec<Source>,
    pub materials: Vec<Material>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryInfo {
    pub id: String,
    pub title: String,
    /// The library's own version (a date, or a semantic version): the inserted cells' provenance.
    pub version: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub title: String,
    #[serde(default)]
    pub link: String,
    /// `public-domain`, `cruncha`, or anything else (a local library's sources are as they are).
    #[serde(default)]
    pub licence: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub id: String,
    pub name: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub specification: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub properties: Vec<Property>,
    #[serde(default)]
    pub curves: Vec<Curve>,
    #[serde(default)]
    pub fits: Vec<Fit>,
    #[serde(default)]
    pub facts: Vec<Fact>,
}

/// A scalar: `E = 205 GPa`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Property {
    /// The calc name it inserts as (ADR-0051 §4: `E`, `G`, `ν`, `ρ`, `S_y`, `S_u`, …).
    pub key: String,
    /// "Young's modulus".
    pub name: String,
    pub value: f64,
    /// As the calc writes it (`GPa`); empty for a plain number.
    #[serde(default)]
    pub unit: String,
    /// "Spec minimum", "Typical", "at 77 K", …
    #[serde(default)]
    pub basis: String,
    /// An index into the library's `sources`.
    pub source: usize,
    #[serde(default)]
    pub reference: String,
}

/// A curve: a property against temperature, stress amplitude against cycles, creep strength
/// against temperature. Its points' x increases.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    /// The function's name (`E_T`).
    pub key: String,
    /// "Young's modulus against temperature".
    pub name: String,
    /// The variable's name (`T`, `N`) and unit (`°C`; empty for a count).
    pub x: String,
    #[serde(default)]
    pub x_unit: String,
    #[serde(default)]
    pub y_unit: String,
    pub points: Vec<[f64; 2]>,
    /// Read and drawn on log scales (an S-N curve).
    #[serde(default)]
    pub log: bool,
    #[serde(default)]
    pub basis: String,
    pub source: usize,
    #[serde(default)]
    pub reference: String,
}

/// A fitted model: its parameters as calcs, its formula as a function of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fit {
    /// "Strain-life, Langer (NUREG/CR-6909)".
    pub name: String,
    /// The parameters, in order: name, value, unit, what it is.
    pub params: Vec<Param>,
    /// The function it defines: `ε_a(N, A_L, B_L, C_L) = …` (its parameters' names as above).
    pub function: String,
    /// What the chart draws, `ε_a(N, A_L, B_L, C_L)`, against `x` from `from` to `to`; options.
    #[serde(default)]
    pub plot: Option<FitPlot>,
    pub source: usize,
    #[serde(default)]
    pub reference: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub key: String,
    pub value: f64,
    #[serde(default)]
    pub unit: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FitPlot {
    pub series: String,
    pub x: String,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub options: String,
    #[serde(default)]
    pub units: String,
}

/// Something said, not calculated: a weld filler, an insulation rating, a note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    /// "Weld filler", "Dielectric strength".
    pub label: String,
    pub text: String,
    pub source: usize,
    #[serde(default)]
    pub reference: String,
}

/// Read a library from its JSON text, refusing a newer format.
pub fn parse(json: &str) -> Result<Library, String> {
    let lib: Library = serde_json::from_str(json).map_err(|e| format!("not a materials library: {e}"))?;
    if lib.format != FORMAT {
        return Err(format!("not a materials library (format \"{}\")", lib.format));
    }
    if lib.version > VERSION {
        return Err(format!("made by a newer Cruncha (version {}; this one reads {VERSION})", lib.version));
    }
    Ok(lib)
}

/// What one pick names: a property (`p3`), a curve (`c0`), a fit (`f1`) or a fact (`t2`).
fn picked(sel: Option<&[String]>, tag: char, i: usize) -> bool {
    sel.is_none_or(|s| s.iter().any(|k| k.strip_prefix(tag).and_then(|n| n.parse::<usize>().ok()) == Some(i)))
}

/// A number as a calc writes it: the shortest form that reads back as the same value.
fn num(v: f64) -> String {
    cruncha_units::jsnum::to_string(v)
}

fn with_unit(v: f64, unit: &str) -> String {
    if unit.is_empty() { num(v) } else { format!("{} {unit}", num(v)) }
}

/// A value with its unit quoted, as a call's argument: `-269.15 '°C'`.
fn quoted(v: f64, unit: &str) -> String {
    if unit.is_empty() { num(v) } else { format!("{} '{unit}'", num(v)) }
}

fn vector(xs: impl Iterator<Item = f64>, unit: &str) -> String {
    let v = format!("[{}]", xs.map(num).collect::<Vec<_>>().join("; "));
    if unit.is_empty() { v } else { format!("{v} '{unit}'") }
}

fn prose(text: String) -> Cell {
    let t = cruncha_prose::Inline::Text { text, marks: Default::default() };
    Cell::Prose { source: cruncha_prose::to_json(&cruncha_prose::Block::Paragraph(vec![t])) }
}

fn calc(source: String, description: String) -> Cell {
    Cell::Calc { source, description: Some(description) }
}

impl Library {
    fn cite(&self, source: usize, reference: &str) -> String {
        let title = self.sources.get(source).map_or("unknown source", |s| s.title.as_str());
        if reference.is_empty() { title.to_owned() } else { format!("{title}, {reference}") }
    }

    pub fn find(&self, id: &str) -> Option<&Material> {
        self.materials.iter().find(|m| m.id == id)
    }
}

/// The calcs of a curve: its function, then its chart.
fn curve_cells(lib: &Library, m: &Material, c: &Curve) -> Vec<Cell> {
    let xs = c.points.iter().map(|p| p[0]);
    let ys = c.points.iter().map(|p| p[1]);
    let log = if c.log { ", \"log\"" } else { "" };
    let function = format!("{}({}) = lerp({}, {}, {}{log})", c.key, c.x, vector(xs, &c.x_unit), vector(ys, &c.y_unit), c.x);
    let first = c.points.first().map_or(0.0, |p| p[0]);
    let last = c.points.last().map_or(0.0, |p| p[0]);
    let options = if c.log { ", \"log x, log y\"" } else { "" };
    let units = match (c.y_unit.as_str(), c.x_unit.as_str()) {
        ("", "") => String::new(),
        (y, "") => format!(" ?? {y}"),
        (y, x) => format!(" ?? {y}, {x}"),
    };
    let chart = format!(
        "plot_{} = plot({}({}), {}, {}, {}{options}) ={}",
        c.key.replace('_', ""),
        c.key,
        c.x,
        c.x,
        quoted(first, &c.x_unit),
        quoted(last, &c.x_unit),
        if units.is_empty() { " ?".to_owned() } else { units },
    );
    let basis = if c.basis.is_empty() { String::new() } else { format!(" · {}", c.basis) };
    vec![
        calc(function, format!("{}, {}{basis} · {}", c.name, m.name, lib.cite(c.source, &c.reference))),
        calc(chart, format!("{}, {}", c.name, m.name)),
    ]
}

fn fit_cells(lib: &Library, m: &Material, f: &Fit) -> Vec<Cell> {
    let mut out: Vec<Cell> = f
        .params
        .iter()
        .map(|p| calc(format!("{} = {}", p.key, with_unit(p.value, &p.unit)), format!("{}, {} · {}", p.name, f.name, m.name)))
        .collect();
    out.push(calc(f.function.clone(), format!("{}, {} · {}", f.name, m.name, lib.cite(f.source, &f.reference))));
    if let Some(p) = &f.plot {
        let options = if p.options.is_empty() { String::new() } else { format!(", \"{}\"", p.options) };
        let units = if p.units.is_empty() { "?".to_owned() } else { format!("?? {}", p.units) };
        let name = p.series.split('(').next().unwrap_or("fit").replace('_', "");
        out.push(calc(format!("plot_{name} = plot({}, {}, {}, {}{options}) = {units}", p.series, p.x, p.from, p.to), format!("{}, {}", f.name, m.name)));
    }
    out
}

/// The cells a material inserts: the picked items (`p3`, `c0`, `f1`, `t2`), or with `None` its
/// whole record (ADR-0051 §4): a heading, a line on what it is, its sources, every property
/// (shear modulus from E and ν when it has no G), every curve with its chart, its fits and its
/// facts. A pick starts with a line naming the material and its library.
pub fn material_cells(lib: &Library, id: &str, picks: Option<&[String]>) -> Result<Vec<Cell>, String> {
    let m = lib.find(id).ok_or_else(|| format!("{} has no material {id}", lib.library.title))?;
    let whole = picks.is_none();
    let mut out = Vec::new();
    if whole {
        let h = cruncha_prose::Inline::Text { text: m.name.clone(), marks: Default::default() };
        out.push(Cell::Prose { source: cruncha_prose::to_json(&cruncha_prose::Block::Heading { level: 3, content: vec![h] }) });
        let what: Vec<&str> = [m.kind.as_str(), m.group.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
        let mut line = what.join(", ");
        if !m.specification.is_empty() {
            line = format!("{line}. Specification: {}", m.specification);
        }
        if !m.notes.is_empty() {
            line = format!("{line}. {}", m.notes);
        }
        out.push(prose(format!("{line} ({}).", lib.library.title)));
        // Its sources, each once, in the order the record cites them.
        let mut cited = Vec::new();
        let all = m.properties.iter().map(|p| p.source).chain(m.curves.iter().map(|c| c.source)).chain(m.fits.iter().map(|f| f.source)).chain(m.facts.iter().map(|f| f.source));
        for s in all {
            if !cited.contains(&s) {
                cited.push(s);
            }
        }
        let items: Vec<Vec<cruncha_prose::Block>> = cited
            .iter()
            .filter_map(|&s| lib.sources.get(s))
            .map(|s| {
                let t = cruncha_prose::Inline::Text { text: s.title.clone(), marks: Default::default() };
                vec![cruncha_prose::Block::Paragraph(vec![t])]
            })
            .collect();
        if !items.is_empty() {
            out.push(prose("Sources:".to_owned()));
            out.push(Cell::Prose { source: cruncha_prose::to_json(&cruncha_prose::Block::BulletList(items)) });
        }
    } else {
        out.push(prose(format!("{} ({})", m.name, lib.library.title)));
    }
    let mut keys = BTreeSet::new();
    for p in m.properties.iter().enumerate().filter(|(i, _)| picked(picks, 'p', *i)).map(|(_, p)| p) {
        let basis = if p.basis.is_empty() { String::new() } else { format!(" · {}", p.basis) };
        out.push(calc(
            format!("{} = {}", p.key, with_unit(p.value, &p.unit)),
            format!("{}, {}{basis} · {}", p.name, m.name, lib.cite(p.source, &p.reference)),
        ));
        keys.insert(p.key.clone());
    }
    // Shear modulus from E and ν for an isotropic material, when the record gives no G.
    if keys.contains("E") && keys.contains("ν") && !keys.contains("G") && (whole || m.properties.iter().all(|p| p.key != "G")) {
        out.push(calc("G = E / (2 × (1 + ν)) = ?? GPa".to_owned(), format!("Shear modulus from E and ν (isotropic), {}", m.name)));
    }
    for c in m.curves.iter().enumerate().filter(|(i, _)| picked(picks, 'c', *i)).map(|(_, c)| c) {
        out.extend(curve_cells(lib, m, c));
    }
    for f in m.fits.iter().enumerate().filter(|(i, _)| picked(picks, 'f', *i)).map(|(_, f)| f) {
        out.extend(fit_cells(lib, m, f));
    }
    for t in m.facts.iter().enumerate().filter(|(i, _)| picked(picks, 't', *i)).map(|(_, t)| t) {
        out.push(prose(format!("{}: {} ({}).", t.label, t.text, lib.cite(t.source, &t.reference))));
    }
    if out.len() == 1 && !whole {
        return Err("Pick at least one property, curve, fit or fact".to_owned());
    }
    Ok(out)
}

/// What is wrong with a library (empty: nothing), checked by evaluating what each material
/// inserts (ADR-0051 §6): every calc evaluates, curves' x increases, sources exist. `builtin`
/// also requires every source's licence to be one the built-in library may hold.
pub fn validate(lib: &Library, builtin: bool) -> Vec<String> {
    let mut out = Vec::new();
    if builtin {
        for s in &lib.sources {
            if !BUILTIN_LICENCES.contains(&s.licence.as_str()) {
                out.push(format!("source \"{}\": licence \"{}\" isn't one the built-in library may hold", s.title, s.licence));
            }
        }
    }
    let mut ids = BTreeSet::new();
    for m in &lib.materials {
        if !ids.insert(m.id.as_str()) {
            out.push(format!("{}: a second material with this id", m.id));
        }
        out.extend(material_problems(lib, m).into_iter().map(|p| format!("{}: {p}", m.name)));
    }
    out
}

/// One material's problems: its sources, its curves' order, and every calc it inserts.
pub fn material_problems(lib: &Library, m: &Material) -> Vec<String> {
    let mut out = Vec::new();
    let sources = m.properties.iter().map(|p| p.source).chain(m.curves.iter().map(|c| c.source)).chain(m.fits.iter().map(|f| f.source)).chain(m.facts.iter().map(|f| f.source));
    for s in sources {
        if s >= lib.sources.len() {
            out.push(format!("cites source {s}, which the library doesn't have"));
        }
    }
    for c in &m.curves {
        if c.points.len() < 2 {
            out.push(format!("{}: a curve needs two points", c.name));
        } else if c.points.windows(2).any(|w| w[1][0] <= w[0][0]) {
            out.push(format!("{}: its x must increase", c.name));
        }
        if c.log && c.points.iter().any(|p| p[0] <= 0.0 || p[1] <= 0.0) {
            out.push(format!("{}: a log curve's values must be above zero", c.name));
        }
    }
    let Ok(cells) = material_cells(lib, &m.id, None) else { return out };
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    let mut vars = Vars::new();
    for c in &cells {
        if let Cell::Calc { source, .. } = c {
            let shown = cruncha_eval::calculate(source, &mut vars, &opts);
            if shown.contains("Error") || shown.contains("error") {
                out.push(format!("`{source}` gives {}", shown.rsplit(" = ").next().unwrap_or(&shown)));
            }
        }
    }
    out
}
