// SPDX-License-Identifier: GPL-3.0-or-later

//! Constant sets (ADR-0043): a published table of constants in the front matter
//! (`[constants]`), from which the user picks. A constant inserts as one calc,
//! `G = 6.67430e-11 m³/(kg·s²)`, described by its name, edition and uncertainty, so the value
//! and where it came from are in the document. Nothing here makes a name resolve by itself.

use serde::{Deserialize, Serialize};

use crate::{Cell, Template};

/// A set of constants from one edition of one source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Constants {
    /// "CODATA 2022": each inserted calc's description says it.
    pub edition: String,
    /// A newer edition's file is in the library: this one stays so provenance resolves, off
    /// the palette's first list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub superseded: bool,
    /// What the set leaves out of its source, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    pub rows: Vec<Constant>,
}

/// One constant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Constant {
    /// As the source prints it ("Newtonian constant of gravitation").
    pub name: String,
    /// The calc name it inserts as (`G`).
    pub var: String,
    /// The digits as printed, without spaces (`6.67430e-11`): a calc reads them exactly.
    pub value: String,
    /// The standard uncertainty as printed, or `exact`.
    pub uncertainty: String,
    /// The unit as a calc writes it (`m³/(kg·s²)`); empty for a ratio.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
    /// Listed first in the palette.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub common: bool,
    /// An exact value the source prints cut short (`8.314 462 618...`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

/// The source's abbreviations, written out for a description.
const ABBREVIATIONS: &[(&str, &str)] = &[("gyromag.", "gyromagnetic"), ("mag.", "magnetic"), ("mom.", "moment")];

impl Constant {
    /// The name as a description gives it: abbreviations written out, a capital first.
    pub fn title(&self) -> String {
        let mut s = self.name.clone();
        for (short, long) in ABBREVIATIONS {
            s = s.replace(short, long);
        }
        let mut c = s.chars();
        match c.next() {
            Some(f) => f.to_uppercase().chain(c).collect(),
            None => s,
        }
    }

    pub fn exact(&self) -> bool {
        self.uncertainty == "exact"
    }

    /// How many digits the value is printed to.
    fn digits(&self) -> usize {
        let mantissa = self.value.split(['e', 'E']).next().unwrap_or("");
        mantissa.trim_start_matches(['-', '0', '.']).chars().filter(char::is_ascii_digit).count()
    }

    /// How sure the value is: `exact`, `exact, shown to 10 digits`, or the standard uncertainty.
    pub fn certainty(&self) -> String {
        match (self.exact(), self.truncated) {
            (true, true) => format!("exact, shown to {} digits", self.digits()),
            (true, false) => "exact".into(),
            (false, _) => format!("standard uncertainty {}", self.uncertainty),
        }
    }

    /// The calc it inserts as (`G = 6.67430e-11 m³/(kg·s²)`).
    pub fn calc(&self) -> String {
        if self.unit.is_empty() { format!("{} = {}", self.var, self.value) } else { format!("{} = {} {}", self.var, self.value, self.unit) }
    }

    /// The calc's description: "Newtonian constant of gravitation · CODATA 2022 · standard
    /// uncertainty 0.00015e-11".
    pub fn description(&self, edition: &str) -> String {
        format!("{} · {edition} · {}", self.title(), self.certainty())
    }
}

impl Constants {
    /// The constant named `name`: as the source names it, or by its calc name.
    pub fn find(&self, name: &str) -> Option<&Constant> {
        self.rows.iter().find(|c| c.name == name).or_else(|| self.rows.iter().find(|c| c.var == name))
    }
}

/// The cells constants insert as (ADR-0043 §1): one calc each, in the order asked for.
pub fn constant_cells(t: &Template, names: &[String]) -> Result<Vec<Cell>, String> {
    let set = t.manifest.constants.as_ref().ok_or_else(|| format!("{} isn't a set of constants", t.manifest.id))?;
    if names.is_empty() {
        return Err(format!("{}: name the constants to insert", t.manifest.id));
    }
    let mut out = Vec::new();
    let mut taken: Vec<&str> = Vec::new();
    for name in names {
        let c = set.find(name).ok_or_else(|| {
            let near: Vec<&str> = {
                let q = name.to_lowercase();
                let hits: Vec<&str> = set.rows.iter().filter(|c| c.name.to_lowercase().contains(&q)).map(|c| c.name.as_str()).take(8).collect();
                if hits.is_empty() { set.rows.iter().filter(|c| c.common).map(|c| c.name.as_str()).take(8).collect() } else { hits }
            };
            format!("{} has no constant {name:?} (it has {}, …)", t.manifest.id, near.join(", "))
        })?;
        if taken.contains(&c.name.as_str()) {
            return Err(format!("{:?} is asked for twice", c.name));
        }
        taken.push(&c.name);
        out.push(Cell::Calc { source: c.calc(), description: Some(c.description(&set.edition)) });
    }
    Ok(out)
}

/// A printed number as an `f64` (`6.67430e-11`).
fn printed(value: &str) -> Option<f64> {
    let ok = !value.is_empty() && value.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | '-'));
    value.parse::<f64>().ok().filter(|x| ok && x.is_finite())
}

/// What's wrong with a set of constants (ADR-0043 §5).
pub(crate) fn validate_constants(t: &Template, set: &Constants) -> Vec<String> {
    let mut problems = Vec::new();
    if set.edition.trim().is_empty() {
        problems.push("the edition is empty".into());
    }
    if set.rows.is_empty() {
        problems.push("the set has no constants".into());
    }
    if !t.cells.is_empty() {
        problems.push("a set of constants has no cells of its own: its rows are its calcs".into());
    }
    let mut names = std::collections::BTreeSet::new();
    let mut vars = std::collections::BTreeSet::new();
    let o = crate::opts();
    for c in &set.rows {
        if c.name.trim().is_empty() {
            problems.push(format!("a constant ({}) has no name", c.var));
            continue;
        }
        if !names.insert(c.name.as_str()) {
            problems.push(format!("{:?} is listed twice", c.name));
        }
        if !vars.insert(c.var.as_str()) {
            problems.push(format!("{:?}: the name {} is used twice", c.name, c.var));
        }
        if set.rows.iter().any(|k| k.name == c.var && !std::ptr::eq(k, c)) {
            problems.push(format!("{:?}: {} is also another constant's name", c.name, c.var));
        }
        let Some(want) = printed(&c.value) else {
            problems.push(format!("{:?}: the value {:?} isn't a number as printed (digits, a dot, e)", c.name, c.value));
            continue;
        };
        if !c.exact() && printed(&c.uncertainty).is_none() {
            problems.push(format!("{:?}: the uncertainty is \"exact\" or a number, not {:?}", c.name, c.uncertainty));
        }
        if c.truncated && !c.exact() {
            problems.push(format!("{:?}: only an exact value is printed cut short", c.name));
        }
        // It inserts as a calc that defines its name and evaluates to its own number in its
        // own unit: the same number of that unit as the value printed.
        let src = c.calc();
        let stmt = match cruncha_eval::prepare(&src, &o) {
            Ok(s) => s,
            Err(e) => {
                problems.push(format!("{:?}: {src:?} doesn't parse: {e}", c.name));
                continue;
            }
        };
        if stmt.defines != [cruncha_lang::hurmet::check_for_numeric_subscript(&c.var)] {
            problems.push(format!("{:?}: {src:?} defines {:?}, not {}", c.name, stmt.defines, c.var));
            continue;
        }
        let got = cruncha_eval::evaluate(&stmt, &cruncha_eval::Vars::new(), &o);
        if let Some(e) = got.error {
            problems.push(format!("{:?}: {src:?}: {e}", c.name));
            continue;
        }
        let one = if c.unit.is_empty() { "x = 1".to_owned() } else { format!("x = 1 {}", c.unit) };
        let unit = cruncha_eval::prepare(&one, &o).ok().map(|s| cruncha_eval::evaluate(&s, &cruncha_eval::Vars::new(), &o));
        let si = |out: &cruncha_eval::Outcome| out.values.first().and_then(|(_, v)| crate::si(v));
        match (si(&got), unit.as_ref().and_then(si)) {
            (Some((x, dims)), Some((per, unit_dims))) => {
                let ratio = x / per;
                if dims != unit_dims || ((ratio - want) / want).abs() > 1e-12 {
                    problems.push(format!("{:?}: {src:?} is {ratio} of its unit, not {want}", c.name));
                }
            }
            _ => problems.push(format!("{:?}: {src:?} isn't a number with a unit", c.name)),
        }
    }
    problems
}
