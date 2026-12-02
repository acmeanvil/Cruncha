// SPDX-License-Identifier: GPL-3.0-or-later
//! Every built-in template (`templates/**/*.cruncha.md`) parses, validates, and passes its
//! worked examples (ADR-0014 §6). Code cells run on the real Python worker when the
//! environment is set up (see `support/py.rs`); without it, those templates are skipped.

use std::path::{Path, PathBuf};

mod support {
    pub mod py;
}

fn templates(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            templates(&p, out);
        } else if p.to_string_lossy().ends_with(".cruncha.md") {
            out.push(p);
        }
    }
}

#[test]
fn every_built_in_template_is_valid_and_passes_its_examples() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates");
    let mut files = Vec::new();
    templates(&root, &mut files);
    files.sort();
    assert!(!files.is_empty(), "no templates under {}", root.display());
    let mut failures = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    let mut py = support::py::PyRunner::start();
    if py.is_none() {
        eprintln!("no Python environment: templates with code cells are skipped");
    }
    for f in &files {
        let name = f.strip_prefix(&root).unwrap().display().to_string();
        let t = match cruncha_templates::parse(&std::fs::read_to_string(f).unwrap()) {
            Ok(t) => t,
            Err(e) => {
                failures.push(format!("{name}: {e}"));
                continue;
            }
        };
        if !name.ends_with(&format!("{}.cruncha.md", t.manifest.id)) {
            failures.push(format!("{name}: the file is named after its id, {}.cruncha.md", t.manifest.id));
        }
        if !ids.insert(t.manifest.id.clone()) {
            failures.push(format!("{name}: id {} is used twice", t.manifest.id));
        }
        for p in cruncha_templates::validate(&t) {
            failures.push(format!("{name}: {p}"));
        }
        // An independent worked example (or why there is none), and every output expected
        // (ADR-0032 TPL-2, TPL-3).
        for p in cruncha_templates::library_problems(&t) {
            failures.push(format!("{name}: {p}"));
        }
        // A table template's rows are its values, each checked by validate (ADR-0027 §4).
        if t.manifest.tests.is_empty() && t.manifest.table.is_none() && t.manifest.constants.is_none() {
            failures.push(format!("{name}: a built-in template carries at least one worked example"));
        }
        let runner = py.as_mut().map(|r| r as &mut dyn cruncha_templates::CodeRunner);
        for r in cruncha_templates::run_tests_with(&t, runner) {
            if r.skipped.is_none() && !r.passed {
                failures.push(format!("{name}: test {:?}:\n    {}", r.name, r.lines.join("\n    ")));
            }
            println!("{name} · {} · {}", r.name, if r.passed { "passed" } else if r.skipped.is_some() { "skipped" } else { "FAILED" });
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Rows whose tabulated radius of gyration differs from √(I/A) of the same row by more than
/// rounding, and is what the source prints (the page was read; the value is kept as printed).
const RADIUS_AS_PRINTED: &[(&str, &str, &str)] = &[
    // Aluminum Design Manual 2015, Part V Table 5 (p. V-8): r_y 0.41 and 0.50 in.
    ("structural.tables.adm.table5", "C 3 × 1.73", "r_y"),
    ("structural.tables.adm.table5", "C 6 × 3.63", "r_y"),
    // ADM 2015 Part V Table 9 (p. V-13): r_x 3.44 in.
    ("structural.tables.adm.table9", "WF 8 × 8.32", "r_x"),
    // ADM 2015 Part V Table 18 (p. V-25): r_x 0.433 in, r_y 0.57 in.
    ("structural.tables.adm.table18", "T 1.50 × 1.50 × 0.68", "r_x"),
    ("structural.tables.adm.table18", "T 1.25 × 2.50 × 1.00", "r_y"),
    // ArcelorMittal V2026-1 p. 111: i_y 7.60 cm, i_v 4.88 cm, with A 133.0 cm².
    ("structural.tables.en.l", "L 250 x 250 x 28", "i_y"),
    ("structural.tables.en.l", "L 250 x 250 x 28", "i_v"),
];

/// Tables whose every A, I and r is the source's own, checked value by value against it, and
/// whose radii the source rounds from its unrounded section, so they differ from √(I/A) of the
/// rounded I and A by more than rounding: the table's id prefix and the largest such difference.
/// The AISC Shapes Database v16.0: all 11,769 A, I and r values of the AISC tables are equal to
/// the database's (the largest difference: Pipe10STD, r 3.68 in against √(151/11.5) = 3.62).
const RADIUS_SLACK: &[(&str, f64)] = &[("structural.tables.aisc.", 0.016)];

/// The decimals `x` shows (a trailing zero isn't kept in the file: 0.50 shows as 0.5).
fn shown(x: f64) -> i32 {
    format!("{}", (x * 1e6).round() / 1e6).split_once('.').map_or(0, |(_, f)| f.len() as i32)
}

/// The decimals a column is printed to: the most common among its values.
fn decimals(values: impl Iterator<Item = f64>) -> i32 {
    let mut n = std::collections::BTreeMap::new();
    for x in values {
        *n.entry(shown(x)).or_insert(0) += 1;
    }
    n.into_iter().max_by_key(|&(d, c)| (c, -d)).map_or(0, |(d, _)| d)
}

/// Half a unit in the last printed place of `x`, in a column printed to `dec` decimals (more
/// where `x` shows more), or to three significant figures, whichever is coarser.
fn half_unit(x: f64, dec: i32) -> f64 {
    let sig3 = 10f64.powi(x.abs().log10().floor() as i32 - 2);
    0.5 * sig3.max(10f64.powi(-dec.max(shown(x))))
}

/// Every shape table's radius of gyration agrees with √(I/A) of its own row within the
/// rounding of the three printed values (ADR-0032 TPL-1: the EN programme's radii were cut to
/// one decimal, up to 5.4 % low). The expected value comes from the row's own I and A, not
/// from the radius column.
#[test]
fn every_tabulated_radius_of_gyration_is_the_square_root_of_i_over_a() {
    use cruncha_templates::Value;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates");
    let mut files = Vec::new();
    templates(&root, &mut files);
    files.sort();
    let (mut compared, mut bad, mut used) = (0, Vec::new(), std::collections::BTreeSet::new());
    for f in &files {
        let t = cruncha_templates::parse(&std::fs::read_to_string(f).unwrap()).unwrap();
        let Some(table) = &t.manifest.table else { continue };
        let col =|var: &str| table.columns.iter().position(|c| c.var == var);
        let Some(a) = col("A") else { continue };
        for (k, c) in table.columns.iter().enumerate() {
            let Some(axis) = c.var.strip_prefix("r_").or_else(|| c.var.strip_prefix("i_")) else { continue };
            if !matches!(axis, "x" | "y" | "z" | "u" | "v") {
                continue;
            }
            let Some(i) = col(&format!("I_{axis}")) else { continue };
            let dec = |k: usize| decimals(table.rows.iter().filter_map(|r| if let Value::Number(x) = r[1 + k] { Some(x) } else { None }));
            let (dr, di, da) = (dec(k), dec(i), dec(a));
            let slack = RADIUS_SLACK.iter().find(|(p, _)| t.manifest.id.starts_with(p)).map_or(0.0, |s| s.1);
            for row in &table.rows {
                let Value::Text(size) = &row[0] else { continue };
                let (Value::Number(r), Value::Number(big), Value::Number(area)) = (&row[1 + k], &row[1 + i], &row[1 + a]) else {
                    continue;
                };
                compared += 1;
                let want = (big / area).sqrt();
                // r = √(I/A): dr/r = (dI/I − dA/A)/2, each term at most half a printed unit.
                let allowed = half_unit(*r, dr) + 0.5 * want * (half_unit(*big, di) / big + half_unit(*area, da) / area) + slack * want;
                if (r - want).abs() > allowed * (1.0 + 1e-9) {
                    let key = (t.manifest.id.as_str(), size.as_str(), c.var.as_str());
                    if RADIUS_AS_PRINTED.contains(&key) {
                        used.insert((key.0.to_string(), key.1.to_string(), key.2.to_string()));
                    } else {
                        bad.push(format!("{} {size}: {} = {r}, √({}/A) = {want:.4}", t.manifest.id, c.var, table.columns[i].var));
                    }
                }
            }
        }
    }
    for &(id, size, var) in RADIUS_AS_PRINTED {
        if !used.contains(&(id.to_string(), size.to_string(), var.to_string())) {
            bad.push(format!("RADIUS_AS_PRINTED lists {id} {size} {var}, which now agrees (or is gone): remove it"));
        }
    }
    assert!(compared > 1000, "only {compared} radii compared");
    assert!(bad.is_empty(), "{} of {compared} radii differ from √(I/A) by more than rounding:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn every_built_in_template_writes_back_as_itself() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates");
    let entries = cruncha_templates::load_dir(&root);
    assert!(entries.len() >= 13, "load_dir found {}", entries.len());
    for e in entries {
        let t = e.template.unwrap_or_else(|err| panic!("{}: {err}", e.path));
        let text = cruncha_templates::write(&t).unwrap();
        let back = cruncha_templates::parse(&text).unwrap_or_else(|err| panic!("{}: {err}\n{text}", e.path));
        assert_eq!(back, t, "{} doesn't write back as itself:\n{text}", e.path);
    }
}
