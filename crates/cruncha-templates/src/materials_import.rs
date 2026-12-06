// SPDX-License-Identifier: GPL-3.0-or-later
//! Materials files from other apps, read into a Cruncha materials library (ADR-0051 item 2):
//!
//! - **Lacewing Lab and Cicada** export `*.cicada-materials.json` (`"format": "cicada-materials"`,
//!   version 1): a list of materials, each with its name, density, modulus and optional yield and
//!   ultimate strengths in SI, its type, group, specification and notes.
//! - **Puzzle** exports `"format": "puzzle-materials"` (version 1; its bare `library.json` and
//!   `custom.json` have no tag): materials keyed by id, each property a `{value, unit}` in a
//!   unit Pint reads, temperature tables (kelvin, SI), strain-life constants and families
//!   (`parent`, whose values a variant inherits).
//! - A Cruncha library (`cruncha-materials`) is read as it is.
//!
//! Values go into the units Cruncha's own libraries use (GPa, MPa, kg/m³, µm/(m·K), …) with
//! the names `scripts/gen-materials.py` gives them (E, ν, ρ, S_y, S_u, k, c_p, α), so a material
//! inserts the same way whichever app it came from. The sources an export cites are kept, with
//! the licence "see source": the user library is the engineer's, never the built-in one.

use crate::materials::{self, Curve, Fact, Fit, FitPlot, Library, LibraryInfo, Material, Param, Property, Source};
use cruncha_units::{Currencies, unit_from_name};
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashSet};

/// The licence of a source an export cites: the engineer's to check.
const SEE_SOURCE: &str = "see source";

/// Puzzle's property keys: Cruncha's calc name, its title and the unit it is shown in.
const PUZZLE_PROPERTIES: &[(&str, &str, &str, &str)] = &[
    ("density", "ρ", "Density", "kg/m³"),
    ("youngs_modulus", "E", "Young's modulus", "GPa"),
    ("shear_modulus", "G", "Shear modulus", "GPa"),
    ("poissons_ratio", "ν", "Poisson's ratio", ""),
    ("yield_strength", "S_y", "Yield strength", "MPa"),
    ("tensile_strength", "S_u", "Tensile strength", "MPa"),
    ("compressive_yield_strength", "S_yc", "Compressive yield strength", "MPa"),
    ("welded_tensile_strength", "S_uw", "Welded tensile strength", "MPa"),
    ("proof_strength", "S_p", "Proof strength", "MPa"),
    ("thermal_expansion", "α", "Mean coefficient of thermal expansion", "µm/(m·K)"),
    ("thermal_conductivity", "k", "Thermal conductivity", "W/(m·K)"),
    ("specific_heat", "c_p", "Specific heat", "J/(kg·K)"),
    ("electrical_conductivity", "σ_e", "Electrical conductivity", "MS/m"),
    ("relative_permeability", "μ_r", "Relative permeability", ""),
    ("relative_permittivity", "ε_r", "Relative permittivity", ""),
    ("dynamic_viscosity", "η", "Dynamic viscosity", "Pa·s"),
];

/// Entry fields that aren't properties.
const PUZZLE_FIELDS: &[&str] = &["name", "type", "group", "description", "sources", "parent", "tables", "fatigue", "models", "removed", "specification"];

/// Read a materials file of any kind Cruncha knows; `id` and `title` name the library when the
/// file doesn't (an export from Lacewing or Puzzle).
pub fn import(text: &str, id: &str, title: &str) -> Result<Library, String> {
    let json: Value = serde_json::from_str(text).map_err(|e| format!("not a materials file (not JSON: {e})"))?;
    let format = json.get("format").and_then(Value::as_str);
    let version = json.get("version").and_then(Value::as_u64).unwrap_or(1);
    match format {
        Some(materials::FORMAT) => materials::parse(text),
        Some("cicada-materials") if version > 1 => Err(format!("a Lacewing/Cicada materials file of version {version}, newer than Cruncha reads (1)")),
        Some("cicada-materials") => cicada(&json, id, title),
        Some("puzzle-materials") if version > 1 => Err(format!("a Puzzle materials file of version {version}, newer than Cruncha reads (1)")),
        Some("puzzle-materials") => puzzle(&json, id, title),
        None if json.get("materials").is_some_and(Value::is_object) => puzzle(&json, id, title),
        Some(f) => Err(format!("not a materials file Cruncha reads (format \"{f}\"; it reads cruncha-materials, cicada-materials and puzzle-materials)")),
        None => Err("not a materials file (no \"format\")".into()),
    }
}

fn library(id: &str, title: &str, notes: String) -> Library {
    Library {
        format: materials::FORMAT.into(),
        version: materials::VERSION,
        library: LibraryInfo { id: id.into(), title: title.into(), version: "1".into(), notes },
        sources: Vec::new(),
        materials: Vec::new(),
    }
}

/// A value to 10 significant digits, so a conversion doesn't print 209.99999999999997.
fn round(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let digits = 10 - 1 - v.abs().log10().floor() as i32;
    if !(-300..=300).contains(&digits) {
        return v;
    }
    let p = 10f64.powi(digits);
    (v * p).round() / p
}

/// `value` in `from` (a Pint or Cruncha unit; empty: SI) to `to`; `None` when either doesn't
/// read or their dimensions differ.
fn convert(value: f64, from: &str, to: &str) -> Option<f64> {
    let none = Currencies::new();
    let read = |u: &str| -> Option<cruncha_units::Unit> {
        let u = u.trim();
        if u.is_empty() || u == "dimensionless" || u == "1" {
            return unit_from_name("", &none).ok();
        }
        unit_from_name(&u.replace('*', "·").replace("**", "^"), &none).ok()
    };
    let (f, t) = (read(from)?, read(to)?);
    if f.expos != t.expos {
        return None;
    }
    let si = (value + f.gauge.to_f64()) * f.factor.to_f64();
    Some(round(si / t.factor.to_f64() - t.gauge.to_f64()))
}

/// A material id from its name: lower case, words joined by `-`, unique in the library.
fn slug(name: &str, taken: &mut HashSet<String>) -> String {
    let mut s = String::new();
    for c in name.chars() {
        if c.is_alphanumeric() {
            s.extend(c.to_lowercase());
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let base = s.trim_end_matches('-').to_owned();
    let base = if base.is_empty() { "material".to_owned() } else { base };
    let mut id = base.clone();
    let mut n = 2;
    while !taken.insert(id.clone()) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

fn source_index(lib: &mut Library, title: &str) -> usize {
    if let Some(i) = lib.sources.iter().position(|s| s.title == title) {
        return i;
    }
    let link = title.split_whitespace().find(|w| w.starts_with("http")).unwrap_or_default().trim_end_matches([')', '.', ',']).to_owned();
    lib.sources.push(Source { title: title.into(), link, licence: SEE_SOURCE.into() });
    lib.sources.len() - 1
}

fn prop(key: &str, name: &str, value: f64, unit: &str, source: usize) -> Property {
    Property { key: key.into(), name: name.into(), value, unit: unit.into(), basis: String::new(), source, reference: String::new() }
}

fn blank(id: String, name: String) -> Material {
    Material {
        id,
        name,
        kind: String::new(),
        group: String::new(),
        specification: String::new(),
        notes: String::new(),
        properties: Vec::new(),
        curves: Vec::new(),
        fits: Vec::new(),
        facts: Vec::new(),
        models: Vec::new(),
    }
}

/// Lacewing Lab's and Cicada's export: the values its materials file carries.
fn cicada(json: &Value, id: &str, title: &str) -> Result<Library, String> {
    let list = json.get("materials").and_then(Value::as_array).ok_or("the Lacewing/Cicada materials file has no material list")?;
    let exported = json.get("exportedAt").and_then(Value::as_str).unwrap_or_default();
    let mut lib = library(id, &format!("{title} (from Lacewing Lab)"), format!("Read from a Lacewing Lab / Cicada materials file{}.", if exported.is_empty() { String::new() } else { format!(" exported {exported}") }));
    let src = source_index(&mut lib, "Lacewing Lab / Cicada materials file (the values as exported; their sources are in Lacewing)");
    let mut taken = HashSet::new();
    for (i, m) in list.iter().enumerate() {
        let name = m.get("name").and_then(Value::as_str).ok_or(format!("material {} has no name", i + 1))?;
        let num = |k: &str| m.get(k).and_then(Value::as_f64);
        let text = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let mut out = blank(slug(name, &mut taken), name.into());
        out.kind = text("materialType");
        out.group = text("materialGroup");
        out.specification = text("specification");
        out.notes = text("notes");
        let (rho, e) = (num("densityKgM3").ok_or(format!("{name} has no density"))?, num("modulusOfElasticityPa").ok_or(format!("{name} has no modulus"))?);
        out.properties.push(prop("E", "Young's modulus", round(e * 1e-9), "GPa", src));
        out.properties.push(prop("ρ", "Density", round(rho), "kg/m³", src));
        if let Some(v) = num("yieldStrengthPa") {
            out.properties.push(prop("S_y", "Yield strength", round(v * 1e-6), "MPa", src));
        }
        if let Some(v) = num("ultimateStrengthPa") {
            out.properties.push(prop("S_u", "Tensile strength", round(v * 1e-6), "MPa", src));
        }
        // ADR-0053 §3: a metal's Annex 3-D model, its class inferred as Lacewing infers it.
        out.models.extend(materials::inferred_model(&out, src));
        lib.materials.push(out);
    }
    Ok(lib)
}

/// Puzzle's entry `key` with its families' values under it (a variant's own win).
fn resolved(all: &Map<String, Value>, key: &str) -> Map<String, Value> {
    let mut chain = vec![key.to_owned()];
    let mut seen = BTreeSet::from([key.to_owned()]);
    while let Some(p) = all.get(chain.last().unwrap()).and_then(|e| e.get("parent")).and_then(Value::as_str) {
        if !seen.insert(p.to_owned()) || !all.contains_key(p) {
            break;
        }
        chain.push(p.to_owned());
    }
    let mut out = Map::new();
    for k in chain.iter().rev() {
        let Some(e) = all.get(k).and_then(Value::as_object) else { continue };
        for (f, v) in e {
            if f == "tables" {
                let tables = out.entry("tables").or_insert_with(|| Value::Object(Map::new()));
                if let (Some(t), Some(v)) = (tables.as_object_mut(), v.as_object()) {
                    t.extend(v.clone());
                }
            } else if f != "sources" || !v.as_array().is_some_and(Vec::is_empty) {
                out.insert(f.clone(), v.clone());
            }
        }
    }
    out
}

/// A property's name for a function of temperature: E_T, S_yT, c_pT.
fn curve_key(key: &str) -> String {
    if key.contains('_') { format!("{key}T") } else { format!("{key}_T") }
}

fn puzzle(json: &Value, id: &str, title: &str) -> Result<Library, String> {
    let all = json.get("materials").and_then(Value::as_object).ok_or("the Puzzle materials file has no materials")?;
    let exported = json.get("exported").and_then(Value::as_str).unwrap_or_default();
    let mut lib = library(id, &format!("{title} (from Puzzle)"), format!("Read from a Puzzle materials file{}.", if exported.is_empty() { String::new() } else { format!(" exported {exported}") }));
    let mut taken = HashSet::new();
    for key in all.keys() {
        let e = resolved(all, key);
        if e.get("removed").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let name = e.get("name").and_then(Value::as_str).unwrap_or(key).to_owned();
        let text = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let mut out = blank(slug(key, &mut taken), name.clone());
        out.kind = text("type");
        out.group = text("group");
        out.specification = text("specification");
        out.notes = text("description");
        let titles: Vec<String> = e.get("sources").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
        let src = match titles.first() {
            Some(t) => source_index(&mut lib, t),
            None => source_index(&mut lib, "Puzzle materials file (no source given)"),
        };
        for t in titles.iter().skip(1) {
            let s = source_index(&mut lib, t);
            out.facts.push(Fact { label: "Source".into(), text: t.clone(), source: s, reference: String::new() });
        }
        // Properties: Cruncha's names for Puzzle's, others under their own key.
        for (k, v) in &e {
            if PUZZLE_FIELDS.contains(&k.as_str()) {
                continue;
            }
            let Some(value) = v.get("value").and_then(Value::as_f64).or_else(|| v.as_f64()) else { continue };
            let unit = v.get("unit").and_then(Value::as_str).unwrap_or_default();
            let (ckey, cname, cunit) = match PUZZLE_PROPERTIES.iter().find(|p| p.0 == k) {
                Some(&(_, ck, cn, cu)) => (ck.to_owned(), cn.to_owned(), cu.to_owned()),
                None => (k.clone(), k.replace('_', " "), unit.replace('*', "·")),
            };
            let shown = convert(value, unit, &cunit).map(|x| (x, cunit.clone())).unwrap_or((value, unit.replace('*', "·")));
            out.properties.push(prop(&ckey, &cname, shown.0, &shown.1, src));
        }
        // Temperature tables: a curve against °C in the property's unit.
        if let Some(tables) = e.get("tables").and_then(Value::as_object) {
            for (k, t) in tables {
                let unit = t.get("unit").and_then(Value::as_str).unwrap_or_default();
                let (ckey, cname, cunit) = match PUZZLE_PROPERTIES.iter().find(|p| p.0 == k) {
                    Some(&(_, ck, cn, cu)) => (ck.to_owned(), cn.to_owned(), cu.to_owned()),
                    None => (k.clone(), k.replace('_', " "), unit.replace('*', "·")),
                };
                let y_unit = if convert(1.0, unit, &cunit).is_some() { cunit.clone() } else { unit.replace('*', "·") };
                let points: Vec<[f64; 2]> = t
                    .get("points")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|p| {
                        let (x, y) = (p.get(0)?.as_f64()?, p.get(1)?.as_f64()?);
                        Some([round(x - 273.15), convert(y, unit, &y_unit).unwrap_or(y)])
                    })
                    .collect();
                if points.len() < 2 {
                    continue;
                }
                out.curves.push(Curve {
                    key: curve_key(&ckey),
                    name: format!("{cname} against temperature"),
                    x: "T".into(),
                    x_unit: "°C".into(),
                    y_unit,
                    points,
                    log: false,
                    basis: String::new(),
                    source: src,
                    reference: String::new(),
                });
            }
        }
        // Strain life (Coffin-Manson-Basquin), with the material's E.
        if let Some(sl) = e.get("fatigue").and_then(|f| f.get("strain_life")).filter(|s| s.get("model").and_then(Value::as_str) == Some("coffin_manson_basquin")) {
            let n = |k: &str| sl.get(k).and_then(Value::as_f64);
            let modulus = out.properties.iter().find(|p| p.key == "E").map(|p| p.value);
            if let (Some(sf), Some(b), Some(ef), Some(c), Some(em)) = (n("fatigue_strength"), n("strength_exponent"), n("fatigue_ductility"), n("ductility_exponent"), modulus) {
                let s = match sl.get("source").and_then(Value::as_str) {
                    Some(t) => source_index(&mut lib, t),
                    None => src,
                };
                out.fits.push(Fit {
                    name: "Strain-life, Coffin-Manson-Basquin: ε_a = σ_F/E (2N)^b + ε_F (2N)^c".into(),
                    params: vec![
                        Param { key: "σ_F".into(), value: round(sf * 1e-6), unit: "MPa".into(), name: "Fatigue strength coefficient σ_F'".into() },
                        Param { key: "b_F".into(), value: b, unit: String::new(), name: "Fatigue strength exponent b".into() },
                        Param { key: "ε_F".into(), value: ef, unit: String::new(), name: "Fatigue ductility coefficient ε_F'".into() },
                        Param { key: "c_F".into(), value: c, unit: String::new(), name: "Fatigue ductility exponent c".into() },
                        Param { key: "E_F".into(), value: em, unit: "GPa".into(), name: "Young's modulus of the fit (the material's E)".into() },
                    ],
                    function: "ε_aC(N, σ_F, b_F, ε_F, c_F, E_F) = σ_F / E_F × (2 × N)^b_F + ε_F × (2 × N)^c_F".into(),
                    plot: Some(FitPlot {
                        series: "ε_aC(N, σ_F, b_F, ε_F, c_F, E_F)".into(),
                        x: "N".into(),
                        from: "10".into(),
                        to: "10000000".into(),
                        options: "log x, log y".into(),
                        units: String::new(),
                    }),
                    source: s,
                    reference: String::new(),
                });
            }
        }
        if out.properties.is_empty() && out.curves.is_empty() && out.fits.is_empty() {
            continue; // a family with nothing of its own to insert
        }
        out.models.extend(materials::inferred_model(&out, src));
        lib.materials.push(out);
    }
    if lib.materials.is_empty() {
        return Err("the Puzzle materials file has no material with values".into());
    }
    Ok(lib)
}
