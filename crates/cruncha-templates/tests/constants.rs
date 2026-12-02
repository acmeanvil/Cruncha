// SPDX-License-Identifier: GPL-3.0-or-later
//! Constant sets (ADR-0043): the `[constants]` section, validation, the calcs constants insert
//! as, and the built-in CODATA 2022 set against NIST's table and a hand-typed list.

use std::path::Path;

use cruncha_templates::{Cell, constant_cells, parse, validate, write};

const SET: &str = r#"+++
cruncha-template = 1
id = "test.constants"
version = "1.0.0"
title = "Some constants"

[constants]
edition = "CODATA 2022"
rows = [
  { name = "speed of light in vacuum", var = "c", value = "299792458", uncertainty = "exact", unit = "m/s", common = true },
  { name = "Newtonian constant of gravitation", var = "G", value = "6.67430e-11", uncertainty = "0.00015e-11", unit = "m³/(kg·s²)" },
  { name = "molar gas constant", var = "R", value = "8.314462618", uncertainty = "exact", unit = "J/(mol·K)", truncated = true },
  { name = "electron mag. mom. to Bohr magneton ratio", var = "μ_(e,B)", value = "-1.00115965218046", uncertainty = "0.00000000000018" },
]
+++
"#;

fn calcs(cells: &[Cell]) -> Vec<(String, String)> {
    cells
        .iter()
        .map(|c| match c {
            Cell::Calc { source, description } => (source.clone(), description.clone().unwrap_or_default()),
            other => panic!("not a calc: {other:?}"),
        })
        .collect()
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_set_parses_validates_and_writes_back() {
    let t = parse(SET).unwrap();
    assert_eq!(validate(&t), Vec::<String>::new());
    assert_eq!(parse(&write(&t).unwrap()).unwrap(), t);
}

#[test]
fn a_constant_inserts_as_one_calc_with_its_name_edition_and_uncertainty() {
    let t = parse(SET).unwrap();
    // By the source's name or by the calc name, in the order asked for.
    let cells = constant_cells(&t, &names(&["Newtonian constant of gravitation", "c", "R", "μ_(e,B)"])).unwrap();
    assert_eq!(
        calcs(&cells),
        [
            ("G = 6.67430e-11 m³/(kg·s²)".to_owned(), "Newtonian constant of gravitation · CODATA 2022 · standard uncertainty 0.00015e-11".to_owned()),
            ("c = 299792458 m/s".to_owned(), "Speed of light in vacuum · CODATA 2022 · exact".to_owned()),
            ("R = 8.314462618 J/(mol·K)".to_owned(), "Molar gas constant · CODATA 2022 · exact, shown to 10 digits".to_owned()),
            (
                "μ_(e,B) = -1.00115965218046".to_owned(),
                "Electron magnetic moment to Bohr magneton ratio · CODATA 2022 · standard uncertainty 0.00000000000018".to_owned()
            ),
        ]
    );
}

#[test]
fn asking_for_what_a_set_does_not_have_says_what_it_has() {
    let t = parse(SET).unwrap();
    let e = constant_cells(&t, &names(&["gas"])).unwrap_err();
    assert!(e.contains("no constant \"gas\"") && e.contains("molar gas constant"), "{e}");
    assert!(constant_cells(&t, &names(&["c", "speed of light in vacuum"])).unwrap_err().contains("twice"));
    assert!(constant_cells(&t, &[]).unwrap_err().contains("name the constants"));
    let plain = parse("+++\ncruncha-template = 1\nid = \"test.plain\"\nversion = \"1.0.0\"\ntitle = \"Plain\"\n+++\n").unwrap();
    assert!(constant_cells(&plain, &names(&["c"])).unwrap_err().contains("isn't a set of constants"));
}

#[test]
fn validation_finds_what_is_wrong_with_a_set() {
    let bad = |from: &str, to: &str| {
        assert!(SET.contains(from), "{from}");
        validate(&parse(&SET.replace(from, to)).unwrap()).join("\n")
    };
    // A name used twice, and a name a calc can't define.
    assert!(bad("var = \"G\"", "var = \"c\"").contains("used twice"));
    assert!(bad("var = \"G\"", "var = \"m_p_over_m_e\"").contains("\"Newtonian constant of gravitation\""));
    // A value that isn't a number as printed, a unit the engine doesn't read.
    assert!(bad("value = \"299792458\"", "value = \"299 792 458\"").contains("isn't a number as printed"));
    assert!(bad("unit = \"m/s\"", "unit = \"furlongs/c\"").contains("speed of light in vacuum"));
    // An uncertainty that is neither `exact` nor a number; cut short but not exact.
    assert!(bad("uncertainty = \"0.00015e-11\"", "uncertainty = \"about 22 ppm\"").contains("uncertainty"));
    assert!(bad("unit = \"m³/(kg·s²)\"", "unit = \"m³/(kg·s²)\", truncated = true").contains("cut short"));
    // A set has no cells, inputs or worked examples.
    assert!(validate(&parse(&format!("{SET}\n```calc\nx = 2 × c\n```\n")).unwrap()).join("\n").contains("no cells of its own"));
}

fn built_in() -> cruncha_templates::Template {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/constants/constants.codata2022.cruncha.md");
    parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// NIST's table, read here and not by the generator: (name, value, uncertainty) with the
/// spaces and the `...` of a value cut short removed.
fn nist_table() -> Vec<(String, String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/codata/2022-allascii.txt");
    let text = std::fs::read_to_string(path).unwrap();
    let squeeze = |s: &str| s.replace("...", "").replace(' ', "");
    text.lines()
        .skip_while(|l| !l.starts_with("-----"))
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let field = |a: usize, b: usize| l.get(a..b.min(l.len())).unwrap_or("").trim().to_owned();
            let uncertainty = field(85, 110);
            (field(0, 60), squeeze(&field(60, 85)), if uncertainty == "(exact)" { "exact".to_owned() } else { squeeze(&uncertainty) })
        })
        .collect()
}

/// ADR-0043 §5: the set's rows are the pinned table's rows, value and uncertainty digit for
/// digit, less the rows its notes name.
#[test]
fn the_built_in_set_is_nists_table_less_what_its_notes_name() {
    let t = built_in();
    let set = t.manifest.constants.as_ref().unwrap();
    assert_eq!(set.edition, "CODATA 2022");
    let table = nist_table();
    assert_eq!(table.len(), 355, "NIST's 2022 table has 355 rows");
    let mut left_out = Vec::new();
    for (name, value, uncertainty) in &table {
        match set.rows.iter().find(|c| &c.name == name) {
            Some(c) => {
                assert_eq!(&c.value, value, "{name}");
                assert_eq!(&c.uncertainty, uncertainty, "{name}");
            }
            None => {
                assert!(set.notes.iter().any(|n| n.contains(name.as_str())), "{name} is left out and no note says so");
                left_out.push(name.as_str());
            }
        }
    }
    assert_eq!(left_out, ["natural unit of momentum in MeV/c", "Newtonian constant of gravitation over h-bar c"]);
    assert_eq!(set.rows.len(), table.len() - left_out.len());
    for c in &set.rows {
        assert!(table.iter().any(|(n, ..)| n == &c.name), "{} isn't in NIST's table", c.name);
    }
}

/// The seven defining constants of the SI and six measured ones, typed here from the SI
/// Brochure (9th ed., §2.2) and NIST's page for each constant (physics.nist.gov/cgi-bin/cuu/Value,
/// read 2026-12-01), not from the generator's input.
#[test]
fn the_built_in_set_has_the_published_values() {
    let t = built_in();
    let set = t.manifest.constants.as_ref().unwrap();
    #[rustfmt::skip]
    let published = [
        ("hyperfine transition frequency of Cs-133", "Δν_Cs", "9192631770", "exact", "Hz"),
        ("speed of light in vacuum", "c", "299792458", "exact", "m/s"),
        ("Planck constant", "h", "6.62607015e-34", "exact", "J/Hz"),
        ("elementary charge", "q_e", "1.602176634e-19", "exact", "C"),
        ("Boltzmann constant", "k_B", "1.380649e-23", "exact", "J/K"),
        ("Avogadro constant", "N_A", "6.02214076e23", "exact", "1/mol"),
        ("luminous efficacy", "K_cd", "683", "exact", "lm/W"),
        ("Newtonian constant of gravitation", "G", "6.67430e-11", "0.00015e-11", "m³/(kg·s²)"),
        ("fine-structure constant", "α", "7.2973525643e-3", "0.0000000011e-3", ""),
        ("electron mass", "m_e", "9.1093837139e-31", "0.0000000028e-31", "kg"),
        ("proton mass", "m_p", "1.67262192595e-27", "0.00000000052e-27", "kg"),
        ("Rydberg constant", "R_inf", "10973731.568157", "0.000012", "1/m"),
        ("Bohr radius", "a_0", "5.29177210544e-11", "0.00000000082e-11", "m"),
    ];
    for (name, var, value, uncertainty, unit) in published {
        let c = set.find(name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!((c.var.as_str(), c.value.as_str(), c.uncertainty.as_str(), c.unit.as_str()), (var, value, uncertainty, unit), "{name}");
    }
    // The names engineers reach for first are there, and `e` and `ℏ` stay the built-ins.
    for var in ["g_n", "R", "σ_SB", "p_atm", "ε_0", "μ_0", "F", "hbar"] {
        assert!(set.rows.iter().any(|c| c.var == var && c.common), "{var}");
    }
    assert!(!set.rows.iter().any(|c| matches!(c.var.as_str(), "e" | "ℏ" | "π" | "j" | "pi")));
    let cells = constant_cells(&t, &["standard acceleration of gravity".to_owned(), "σ_SB".to_owned()]).unwrap();
    assert_eq!(
        calcs(&cells),
        [
            ("g_n = 9.80665 m/s²".to_owned(), "Standard acceleration of gravity · CODATA 2022 · exact".to_owned()),
            ("σ_SB = 5.670374419e-8 W/(m²·K⁴)".to_owned(), "Stefan-Boltzmann constant · CODATA 2022 · exact, shown to 10 digits".to_owned()),
        ]
    );
}
