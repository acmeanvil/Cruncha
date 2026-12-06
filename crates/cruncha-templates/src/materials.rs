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
    /// Its stress–strain models (ADR-0053 §3). Optional and additive: a reader that doesn't know
    /// them ignores them, so the format stays at version 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<Model>,
}

/// A material's stress–strain model (ADR-0053 §3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    /// `asme-3d`, `elastic` or `linear-to-fracture`.
    pub kind: String,
    /// For `asme-3d`: the Table 3-D.1 class, by its key in [`ASME3D_CLASSES`].
    #[serde(default)]
    pub class: String,
    /// How the class was chosen: empty when the source assigned it, else what Cruncha inferred
    /// it from ("inferred from type and group").
    #[serde(default)]
    pub basis: String,
    #[serde(default)]
    pub source: usize,
    #[serde(default)]
    pub reference: String,
}

/// ASME VIII-2 Table 3-D.1's classes: the key a library uses (Lacewing's) and the row of the
/// class table template `materials.tables.asme3dClasses` (ADR-0053 §2).
pub const ASME3D_CLASSES: &[(&str, &str)] = &[
    ("ferritic", "Ferritic steel"),
    ("stainlessAndNickel", "Stainless steel and nickel base alloys"),
    ("duplex", "Duplex stainless steel"),
    ("precipitationHardeningNickel", "Precipitation-hardening, nickel-based austenitic alloys"),
    ("aluminum", "Aluminum"),
    ("copper", "Copper"),
    ("titanium", "Titanium and zirconium"),
];

/// Whether Annex 3-D applies to a material of `class` with these strengths (in one unit): R =
/// S_y / S_u below the class's r₀, so m₂ > 0.
pub fn asme3d_applies(class: &str, s_y: f64, s_u: f64) -> bool {
    let Some(label) = ASME3D_CLASSES.iter().find(|(k, _)| *k == class).map(|(_, l)| *l) else { return false };
    let Ok(t) = template(&CLASS_TABLE) else { return false };
    let Some(row) = t.manifest.table.as_ref().and_then(|t| t.row(label)) else { return false };
    let n = |i: usize| match row.get(i) {
        Some(crate::table::Value::Number(v)) => *v,
        _ => f64::NAN,
    };
    s_y > 0.0 && s_u > s_y && n(0) * (n(1) - s_y / s_u) > 0.0
}

/// An inferred Annex 3-D model for a metal with E, S_y and S_u (ADR-0053 §3), when its class can
/// be inferred and the model applies.
pub fn inferred_model(m: &Material, source: usize) -> Option<Model> {
    let value = |k: &str| m.properties.iter().find(|p| p.key == k);
    let (_, y, u) = (value("E")?, value("S_y")?, value("S_u")?);
    let class = infer_asme3d_class(&m.kind, &m.group, &m.name)?;
    (y.unit == u.unit && asme3d_applies(class, y.value, u.value)).then(|| Model {
        kind: "asme-3d".into(),
        class: class.into(),
        basis: "class inferred from type and group".into(),
        source,
        reference: String::new(),
    })
}

/// The model kinds a library may give.
pub const MODEL_KINDS: [&str; 3] = ["asme-3d", "elastic", "linear-to-fracture"];

/// The class a metal's type, group and name suggest, by Lacewing Lab's rule
/// (`CurveModel.infer`): `None` for a non-metal or a group with no class.
pub fn infer_asme3d_class(kind: &str, group: &str, name: &str) -> Option<&'static str> {
    if !kind.is_empty() && kind != "Metal" {
        return None;
    }
    let name = name.to_lowercase();
    Some(if name.contains("duplex") {
        "duplex"
    } else if name.contains("17-4") {
        "ferritic"
    } else if name.contains("718") {
        "precipitationHardeningNickel"
    } else {
        match group {
            "Stainless Steel" | "Super Alloy" => "stainlessAndNickel",
            "Carbon Steel" => "ferritic",
            "Aluminum" => "aluminum",
            "Copper" | "Brass/Bronze" => "copper",
            "Titanium" => "titanium",
            _ => return None,
        }
    })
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
    // Stress–strain models last: they read E, S_y and S_u (ADR-0053 §4).
    for c in out.iter() {
        if let Cell::Calc { source, .. } = c {
            keys.extend(defines(source));
        }
    }
    for x in m.models.iter().enumerate().filter(|(i, _)| picked(picks, 'm', *i)).map(|(_, x)| x) {
        out.extend(model_cells(lib, m, x, &mut keys)?);
    }
    if out.len() == 1 && !whole {
        return Err("Pick at least one property, curve, fit, fact or model".to_owned());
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
    let sources = m.properties.iter().map(|p| p.source).chain(m.curves.iter().map(|c| c.source)).chain(m.fits.iter().map(|f| f.source)).chain(m.facts.iter().map(|f| f.source)).chain(m.models.iter().map(|x| x.source));
    for x in &m.models {
        if !MODEL_KINDS.contains(&x.kind.as_str()) {
            out.push(format!("stress–strain model {:?}: the kinds are {}", x.kind, MODEL_KINDS.join(", ")));
        } else if x.kind == "asme-3d" {
            if !ASME3D_CLASSES.iter().any(|(k, _)| *k == x.class) {
                out.push(format!("Annex 3-D class {:?} isn't one of Table 3-D.1's", x.class));
            }
            let value = |k: &str| m.properties.iter().find(|p| p.key == k);
            match (value("E"), value("S_y"), value("S_u")) {
                (Some(_), Some(y), Some(u)) => {
                    if ASME3D_CLASSES.iter().any(|(k, _)| *k == x.class) && !(y.unit == u.unit && asme3d_applies(&x.class, y.value, u.value)) {
                        let r = if y.unit == u.unit { num(y.value / u.value) } else { "in different units".into() };
                        out.push(format!("Annex 3-D needs S_y / S_u below the class's r₀ (m₂ > 0); here it is {r}"));
                    }
                }
                _ => out.push("the Annex 3-D model needs E, S_y and S_u".to_owned()),
            }
        }
    }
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

// The templates a stress–strain model inserts (ADR-0053 §4), built into Cruncha as the library
// bundles them.
static ASME3D_TEMPLATE: std::sync::LazyLock<Result<crate::Template, String>> =
    std::sync::LazyLock::new(|| crate::parse(include_str!("../../../templates/materials/materials.asme3d.curve.cruncha.md")));
static RO_TEMPLATE: std::sync::LazyLock<Result<crate::Template, String>> =
    std::sync::LazyLock::new(|| crate::parse(include_str!("../../../templates/materials/materials.rambergOsgood.curve.cruncha.md")));
static CLASS_TABLE: std::sync::LazyLock<Result<crate::Template, String>> =
    std::sync::LazyLock::new(|| crate::parse(include_str!("../../../templates/materials/tables/materials.tables.asme3dClasses.cruncha.md")));

fn template(t: &'static std::sync::LazyLock<Result<crate::Template, String>>) -> Result<&'static crate::Template, String> {
    t.as_ref().map_err(|e| format!("a built-in template doesn't read: {e}"))
}

/// The names a calc defines (`x = …`, `f(a) = …`), or none.
fn defines(source: &str) -> Vec<String> {
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    cruncha_eval::prepare(source, &opts).map(|s| s.defines).unwrap_or_default()
}

/// `name` with a suffix, as ADR-0014's `suffix` writes it: `α` → `α_RO`, `S_y` → `S_(y,RO)`,
/// `ε_(t,y)` → `ε_(t,y,RO)`.
fn suffixed(name: &str, sfx: &str) -> String {
    match name.split_once('_') {
        None => format!("{name}_{sfx}"),
        Some((base, sub)) => match sub.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
            Some(inner) => format!("{base}_({inner},{sfx})"),
            None => format!("{base}_({sub},{sfx})"),
        },
    }
}

/// `source` with each whole name in `renames` replaced: a name is bounded by characters that
/// can't continue one (letters, digits, `_`, `′`, and a subscript's parentheses).
fn rename_names(source: &str, renames: &[(String, String)]) -> String {
    let mut out = source.to_owned();
    for (from, to) in renames {
        let mut result = String::with_capacity(out.len());
        let mut rest = out.as_str();
        let cont = |c: char| c.is_alphanumeric() || c == '_' || c == '′';
        while let Some(i) = rest.find(from.as_str()) {
            let before = rest[..i].chars().next_back();
            let after = rest[i + from.len()..].chars().next();
            let bounded = !before.is_some_and(cont) && !after.is_some_and(|c| cont(c) || (c == '(' && from.ends_with('_')));
            result.push_str(&rest[..i]);
            result.push_str(if bounded { to } else { from });
            rest = &rest[i + from.len()..];
        }
        result.push_str(rest);
        out = result;
    }
    out
}

/// A template's cells for a composite insert: each input it doesn't need (already defined) left
/// out, each input in `values` set to that expression, and each name it defines that the
/// insert already has renamed with `sfx` (an input set to a value too: `E` → `E_3D`). The
/// names it defines are added to `have`; the renames are returned, for a later part to read.
fn template_part(t: &crate::Template, values: &[(&str, String)], have: &mut BTreeSet<String>, sfx: &str) -> (Vec<Cell>, Vec<(String, String)>) {
    let inputs = &t.manifest.inputs;
    let valued = |n: &String| values.iter().any(|(k, _)| k == n);
    let mut renames: Vec<(String, String)> = Vec::new();
    for c in &t.cells {
        if let Cell::Calc { source, .. } = c {
            for n in defines(source) {
                if (!inputs.contains(&n) || valued(&n)) && have.contains(&n) && !renames.iter().any(|(a, _)| *a == n) {
                    let mut new = suffixed(&n, sfx);
                    while have.contains(&new) {
                        new = suffixed(&new, sfx);
                    }
                    renames.push((n, new));
                }
            }
        }
    }
    // Longer names first, so `ε_(t,y)` isn't caught by a rename of `ε`.
    renames.sort_by_key(|(a, _)| std::cmp::Reverse(a.chars().count()));
    let mut out = Vec::new();
    for c in &t.cells {
        match c {
            Cell::Calc { source, description } => {
                let names = defines(source);
                let input = names.iter().find(|n| inputs.contains(n));
                if let Some(n) = input {
                    if let Some((_, v)) = values.iter().find(|(k, _)| k == n) {
                        let name = renames.iter().find(|(a, _)| a == n).map_or(n.clone(), |(_, b)| b.clone());
                        out.push(Cell::Calc { source: format!("{name} = {v}"), description: description.clone() });
                        have.insert(name);
                    } else if !have.contains(n) {
                        out.push(c.clone());
                        have.insert(n.clone());
                    }
                    continue;
                }
                // A function's parameters are its own (functions are pure): only its name is
                // renamed, never its parameters or body.
                let function = names.first().filter(|n| source.trim_start().starts_with(&format!("{n}(")));
                let source = match function {
                    Some(n) => match renames.iter().find(|(a, _)| a == n) {
                        Some((_, b)) => format!("{b}{}", &source.trim_start()[n.len()..]),
                        None => source.clone(),
                    },
                    None => rename_names(source, &renames),
                };
                have.extend(defines(&source));
                out.push(Cell::Calc { source, description: description.clone() });
            }
            other => out.push(other.clone()),
        }
    }
    (out, renames)
}

/// The temperature range all of `curves` cover, when they share one.
fn common_range(curves: &[&Curve]) -> Option<(f64, f64)> {
    let lo = curves.iter().map(|c| c.points.first().map_or(f64::NAN, |p| p[0])).fold(f64::NEG_INFINITY, f64::max);
    let hi = curves.iter().map(|c| c.points.last().map_or(f64::NAN, |p| p[0])).fold(f64::INFINITY, f64::min);
    (lo.is_finite() && hi.is_finite() && lo <= hi).then_some((lo, hi))
}

/// Whether a material's Annex 3-D model is inserted at a temperature T_d (ADR-0053 §5): it has
/// E, S_y and S_u against temperature over a common range, and the temperature T_d starts at.
pub fn model_temperature(m: &Material) -> Option<f64> {
    at_temperature(m).map(|(_, t)| t)
}

/// A material's E, S_y and S_u against temperature, in one temperature unit, with the
/// temperature they all cover nearest 20 °C (ADR-0053 §5): `None` when it hasn't all three.
fn at_temperature(m: &Material) -> Option<([&Curve; 3], f64)> {
    let find = |k: &str| m.curves.iter().find(|c| c.key == k && c.x == "T" && !c.log);
    let curves = [find("E_T")?, find("S_yT")?, find("S_uT")?];
    if curves.iter().any(|c| c.x_unit != curves[0].x_unit) || curves[0].x_unit != "°C" {
        return None;
    }
    let (lo, hi) = common_range(&curves)?;
    Some((curves, 20f64.clamp(lo, hi)))
}

/// The cells of a stress–strain model (ADR-0053 §4). `have` holds the names the insert defines
/// so far; the material's E, S_y and S_u are added when the insert doesn't have them yet.
fn model_cells(lib: &Library, m: &Material, model: &Model, have: &mut BTreeSet<String>) -> Result<Vec<Cell>, String> {
    let cite = lib.cite(model.source, &model.reference);
    let basis = if model.basis.is_empty() { String::new() } else { format!(", {}", model.basis) };
    match model.kind.as_str() {
        "elastic" => return Ok(vec![prose(format!("Stress–strain model, {}: elastic only, the line of E ({cite}).", m.name))]),
        "linear-to-fracture" => return Ok(vec![prose(format!("Stress–strain model, {}: linear to fracture, the line of E up to S_u ({cite}).", m.name))]),
        "asme-3d" => {}
        k => return Err(format!("{}: unknown stress–strain model {k:?}", m.name)),
    }
    let label = ASME3D_CLASSES.iter().find(|(k, _)| *k == model.class).map(|(_, l)| *l).ok_or_else(|| format!("{}: unknown Annex 3-D class {:?}", m.name, model.class))?;
    let mut out = vec![prose(format!("Stress–strain model, {}: ASME VIII-2 Annex 3-D, class {label}{basis} ({cite})", m.name))];
    // At temperature (ADR-0053 §5): T_d, the three curves' functions, and E, S_y and S_u read
    // from them at T_d; else the room-temperature values.
    let warm = at_temperature(m);
    let mut values: Vec<(&str, String)> = vec![("T_d", "20 °C".into())];
    match warm {
        Some((curves, t)) => {
            values[0].1 = with_unit(t, "°C");
            for c in curves {
                if !have.contains(&c.key) {
                    out.push(curve_cells(lib, m, c).remove(0));
                    have.insert(c.key.clone());
                }
            }
            for (input, c) in ["E", "S_y", "S_u"].into_iter().zip(curves) {
                values.push((input, format!("{}(T_d) = ?? {}", c.key, c.y_unit).trim_end().to_owned()));
            }
        }
        None => {
            for key in ["E", "S_y", "S_u"] {
                if have.contains(key) {
                    continue;
                }
                let p = m.properties.iter().find(|p| p.key == key).ok_or_else(|| format!("{}: the Annex 3-D model needs {key}", m.name))?;
                let basis = if p.basis.is_empty() { String::new() } else { format!(" · {}", p.basis) };
                out.push(calc(format!("{} = {}", p.key, with_unit(p.value, &p.unit)), format!("{}, {}{basis} · {}", p.name, m.name, lib.cite(p.source, &p.reference))));
                have.insert(key.to_owned());
            }
        }
    }
    for c in crate::table::table_cells(template(&CLASS_TABLE)?, label, None)? {
        if let Cell::Calc { source, .. } = &c {
            have.extend(defines(source));
        }
        out.push(c);
    }
    let (cells, renamed) = template_part(template(&ASME3D_TEMPLATE)?, &values, have, "3D");
    out.extend(cells);
    // The Ramberg–Osgood part reads the Annex 3-D part's names, renamed or not.
    let name = |n: &str| renamed.iter().find(|(a, _)| a == n).map_or(n.to_owned(), |(_, b)| b.clone());
    let mut ro = vec![
        ("σ_y", format!("{} = ?? MPa", name("S_y"))),
        ("n", format!("{} = ??", name("n_RO"))),
        ("σ_max", format!("{} = ?? MPa", name("S_u"))),
        ("σ_u", format!("{} = ?? MPa", name("S_u"))),
        ("ε_u", format!("{} = ??", name("ε_(u,3D)"))),
    ];
    if name("E") != "E" {
        ro.push(("E", format!("{} = ?? GPa", name("E"))));
    }
    out.extend(template_part(template(&RO_TEMPLATE)?, &ro, have, "RO").0);
    Ok(out)
}

/// The true curve of a material's Annex 3-D model, for a preview: (true strain, true stress in
/// MPa) at 24 even steps of stress to the true ultimate; empty when it can't be drawn.
pub fn model_preview(lib: &Library, id: &str, index: usize) -> Vec<[f64; 2]> {
    let Some(m) = lib.find(id) else { return vec![] };
    let Some(model) = m.models.get(index).filter(|x| x.kind == "asme-3d") else { return vec![] };
    let mut have = BTreeSet::new();
    let Ok(cells) = model_cells(lib, m, model, &mut have) else { return vec![] };
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    let mut vars = Vars::new();
    for c in &cells {
        if let Cell::Calc { source, .. } = c {
            if source.contains("plot(") || source.contains("samples(") {
                continue;
            }
            cruncha_eval::calculate(source, &mut vars, &opts);
            if source.starts_with("ε_(t,u)") {
                break; // the 3-D model is complete
            }
        }
    }
    let top = vars.get("σ_(t,u)").and_then(|v| v.as_base_f64()).unwrap_or(f64::NAN);
    if top.is_nan() || top <= 0.0 {
        return vec![];
    }
    (0..=24)
        .filter_map(|i| {
            let s = top * f64::from(i) / 24.0;
            calc_value(&format!("x_pv = ε_3D({} 'Pa', E, S_y, S_u, K, m_1, m_2, A_1, A_2, ε_p) = ??", num(s)), &mut vars, &opts).map(|e| [e, s * 1e-6])
        })
        .collect()
}

fn calc_value(source: &str, vars: &mut Vars, opts: &Options) -> Option<f64> {
    cruncha_eval::calculate(source, vars, opts);
    vars.get("x_pv").and_then(|v| v.as_base_f64()).filter(|x| x.is_finite())
}
