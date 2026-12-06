// SPDX-License-Identifier: GPL-3.0-or-later
//! Materials libraries (ADR-0051): the built-in library validates and holds only sources it may
//! (public domain, or Cruncha's own generic materials), and a material inserts as described
//! calcs, curves as `lerp` functions with charts, fits as parameters and a function.
//! The fixture's values are made up (a library's real data may be licensed: never put it here).

use cruncha_eval::{Options, UnitAware, Vars, calculate};
use cruncha_templates::Cell;
use cruncha_templates::materials::{self, BUILTIN_LICENCES, Library};
use cruncha_templates::materials_import;

fn builtin() -> Library {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../materials/cruncha.cruncha-materials.json");
    materials::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

const FIXTURE: &str = r#"{
  "format": "cruncha-materials", "version": 1,
  "library": {"id": "test", "title": "Test library", "version": "1"},
  "sources": [{"title": "Made-up handbook", "link": "", "licence": "cruncha"}],
  "materials": [{
    "id": "unobtainium", "name": "Unobtainium 1", "type": "Metal", "group": "Imaginary", "specification": "XS 1",
    "notes": "Made up for tests.",
    "properties": [
      {"key": "E", "name": "Young's modulus", "value": 200, "unit": "GPa", "basis": "Typical", "source": 0, "reference": "Table 1"},
      {"key": "ν", "name": "Poisson's ratio", "value": 0.25, "source": 0},
      {"key": "S_y", "name": "Yield strength", "value": 300, "unit": "MPa", "source": 0}
    ],
    "curves": [
      {"key": "E_T", "name": "Young's modulus against temperature", "x": "T", "x_unit": "°C", "y_unit": "GPa",
       "points": [[-200, 210], [20, 200], [400, 170]], "source": 0, "reference": "Table 2"},
      {"key": "S_a", "name": "S-N curve", "x": "N", "y_unit": "MPa", "points": [[10, 1000], [1000, 100]], "log": true, "source": 0}
    ],
    "fits": [
      {"name": "Strain-life, Langer", "params": [{"key": "A_L", "value": 7, "name": "Langer A"}, {"key": "B_L", "value": 2, "name": "Langer B"},
        {"key": "C_L", "value": 0.1, "name": "Langer C, %"}],
       "function": "ε_a(N, A_L, B_L, C_L) = (C_L + exp((A_L - ln(N)) / B_L)) / 100",
       "plot": {"series": "ε_a(N, A_L, B_L, C_L)", "x": "N", "from": "10", "to": "1000000", "options": "log x, log y"},
       "source": 0}
    ],
    "facts": [{"label": "Weld filler", "text": "ER-made-up (GTAW)", "source": 0}]
  }]
}"#;

fn calcs(cells: &[Cell]) -> Vec<(String, String)> {
    cells
        .iter()
        .filter_map(|c| match c {
            Cell::Calc { source, description } => Some((source.clone(), description.clone().unwrap_or_default())),
            _ => None,
        })
        .collect()
}

#[test]
fn the_builtin_library_validates_and_cites_only_what_it_may() {
    let lib = builtin();
    assert!(lib.materials.len() > 100, "{}", lib.materials.len());
    for s in &lib.sources {
        assert!(BUILTIN_LICENCES.contains(&s.licence.as_str()), "{} is {}", s.title, s.licence);
    }
    // Every material's whole record evaluates (curves as functions and charts, fits).
    assert_eq!(materials::validate(&lib, true), Vec::<String>::new());
    assert!(lib.materials.iter().any(|m| m.id.starts_with("generic-")));
}

#[test]
fn picks_insert_as_described_calcs_curves_and_fits() {
    let lib = materials::parse(FIXTURE).unwrap();
    let picks = ["p0".to_string(), "c0".to_string()];
    let cells = materials::material_cells(&lib, "unobtainium", Some(&picks)).unwrap();
    assert!(matches!(&cells[0], Cell::Prose { .. }), "a line naming the material first");
    let c = calcs(&cells);
    assert_eq!(c[0].0, "E = 200 GPa");
    assert_eq!(c[0].1, "Young's modulus, Unobtainium 1 · Typical · Made-up handbook, Table 1");
    assert_eq!(c[1].0, "E_T(T) = lerp([-200; 20; 400] '°C', [210; 200; 170] 'GPa', T)");
    assert_eq!(c[2].0, "plot_ET = plot(E_T(T), T, -200 '°C', 400 '°C') = ?? GPa, °C");
    assert_eq!(c.len(), 3, "only E and its curve: G needs ν too");
    // The function reads the curve anywhere in its range, in any temperature unit.
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    let mut vars = Vars::new();
    for (s, _) in &c {
        calculate(s, &mut vars, &opts);
    }
    assert_eq!(calculate("e = E_T(210 '°C') = ?? GPa", &mut vars, &opts), "e = E_T(210 '°C') = 185 GPa");
    assert!(calculate("e = E_T(500 '°C') = ?? GPa", &mut vars, &opts).contains("outside the table"));
}

#[test]
fn the_whole_record_is_an_appendix_with_g_from_e_and_nu() {
    let lib = materials::parse(FIXTURE).unwrap();
    let cells = materials::material_cells(&lib, "unobtainium", None).unwrap();
    let c = calcs(&cells);
    let sources: Vec<&str> = c.iter().map(|(s, _)| s.as_str()).collect();
    assert!(sources.contains(&"G = E / (2 × (1 + ν)) = ?? GPa"), "{sources:?}");
    assert!(sources.contains(&"S_a(N) = lerp([10; 1000], [1000; 100] 'MPa', N, \"log\")"), "{sources:?}");
    assert!(sources.contains(&"plot_Sa = plot(S_a(N), N, 10, 1000, \"log x, log y\") = ?? MPa"), "{sources:?}");
    assert!(sources.contains(&"A_L = 7"), "{sources:?}");
    // A heading, the line on what it is, "Sources:" and its list, and the fact.
    assert!(matches!(&cells[0], Cell::Prose { source } if source.contains("heading") && source.contains("Unobtainium 1")));
    let prose = cells.iter().filter(|c| matches!(c, Cell::Prose { .. })).count();
    assert_eq!(prose, 5);
    assert_eq!(materials::validate(&lib, true), Vec::<String>::new());
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    let mut vars = Vars::new();
    for (s, _) in &c {
        calculate(s, &mut vars, &opts);
    }
    // 100 cycles, halfway on log scales: 10^2.5 MPa.
    assert_eq!(calculate("s = S_a(100) = ?? MPa", &mut vars, &opts), "s = S_a(100) = 316.227766016838 MPa");
    assert_eq!(calculate("g = G = ?? GPa", &mut vars, &opts), "g = G = 80 GPa");
}

#[test]
fn a_library_says_what_is_wrong() {
    let newer = FIXTURE.replace("\"version\": 1,", "\"version\": 9,");
    assert!(materials::parse(&newer).unwrap_err().contains("newer Cruncha"));
    let licensed = FIXTURE.replace("\"licence\": \"cruncha\"", "\"licence\": \"see source\"");
    let lib = materials::parse(&licensed).unwrap();
    assert!(materials::validate(&lib, true)[0].contains("isn't one the built-in library may hold"));
    assert!(materials::validate(&lib, false).is_empty(), "a user library may cite anything");
    let backwards = FIXTURE.replace("[[-200, 210], [20, 200], [400, 170]]", "[[20, 200], [-200, 210]]");
    let lib = materials::parse(&backwards).unwrap();
    assert!(materials::validate(&lib, false).iter().any(|p| p.contains("x must increase")));
    assert!(materials::material_cells(&lib, "unobtainium", Some(&[])).unwrap_err().contains("Pick at least one"));
}

// ADR-0051 item 2: exports from Lacewing Lab (and Cicada) and from Puzzle read into a library.
// Made-up values, in each app's own format.
#[test]
fn a_lacewing_export_reads_as_a_library() {
    let file = r#"{"format": "cicada-materials", "version": 1, "exportedAt": "2026-12-01T00:00:00Z", "materials": [
      {"name": "Unobtainium 2", "densityKgM3": 7000, "modulusOfElasticityPa": 2.05e11, "yieldStrengthPa": 3.1e8,
       "materialType": "Metal", "materialGroup": "Imaginary", "specification": "XS 2", "notes": "Made up."},
      {"name": "Unobtainium 2", "densityKgM3": 1000, "modulusOfElasticityPa": 1e9}
    ]}"#;
    let lib = materials_import::import(file, "mine", "My export").unwrap();
    assert_eq!(lib.library.title, "My export (from Lacewing Lab)");
    assert_eq!(lib.sources[0].licence, "see source");
    let m = &lib.materials[0];
    assert_eq!((m.id.as_str(), m.kind.as_str(), m.group.as_str(), m.specification.as_str()), ("unobtainium-2", "Metal", "Imaginary", "XS 2"));
    let keys: Vec<(&str, f64, &str)> = m.properties.iter().map(|p| (p.key.as_str(), p.value, p.unit.as_str())).collect();
    assert_eq!(keys, [("E", 205.0, "GPa"), ("ρ", 7000.0, "kg/m³"), ("S_y", 310.0, "MPa")]);
    assert_eq!(lib.materials[1].id, "unobtainium-2-2", "names that repeat get their own ids");
    assert_eq!(materials::validate(&lib, false), Vec::<String>::new());
    let newer = file.replace("\"version\": 1", "\"version\": 2");
    assert!(materials_import::import(&newer, "x", "x").unwrap_err().contains("newer than Cruncha reads"));
}

#[test]
fn a_puzzle_export_reads_with_its_families_tables_and_strain_life() {
    let file = r#"{"format": "puzzle-materials", "version": 1, "scope": "user", "materials": {
      "imaginary_steel": {"name": "Imaginary steel", "type": "Metal", "group": "Imaginary",
        "sources": ["Made-up handbook, table 9"],
        "density": {"value": 7800, "unit": "kg/m^3"}, "youngs_modulus": {"value": 200, "unit": "GPa"},
        "poissons_ratio": {"value": 0.3}, "thermal_expansion": {"value": 1.2e-5, "unit": "1/K"},
        "thermal_conductivity": {"value": 50, "unit": "W/(m*K)"},
        "tables": {"youngs_modulus": {"unit": "Pa", "points": [[293.15, 2.0e11], [673.15, 1.6e11]]}},
        "fatigue": {"strain_life": {"model": "coffin_manson_basquin", "fatigue_strength": 9.0e8,
          "strength_exponent": -0.1, "fatigue_ductility": 1.0, "ductility_exponent": -0.6, "source": "Made-up fatigue paper"}}},
      "imaginary_steel_hot": {"name": "Imaginary steel, hot rolled", "parent": "imaginary_steel",
        "yield_strength": {"value": 300, "unit": "MPa"}}
    }}"#;
    let lib = materials_import::import(file, "p", "Puzzle export").unwrap();
    assert_eq!(lib.library.title, "Puzzle export (from Puzzle)");
    let base = lib.find("imaginary-steel").unwrap();
    let value = |m: &materials::Material, k: &str| m.properties.iter().find(|p| p.key == k).map(|p| (p.value, p.unit.clone()));
    assert_eq!(value(base, "α"), Some((12.0, "µm/(m·K)".into())));
    assert_eq!(value(base, "k"), Some((50.0, "W/(m·K)".into())));
    assert_eq!(value(base, "ν"), Some((0.3, String::new())));
    assert_eq!(base.curves[0].key, "E_T");
    assert_eq!(base.curves[0].points, [[20.0, 200.0], [400.0, 160.0]]);
    assert_eq!(base.curves[0].y_unit, "GPa");
    assert_eq!(base.fits[0].params[4].value, 200.0, "the strain-life fit takes the material's E");
    assert!(lib.sources.iter().any(|s| s.title == "Made-up fatigue paper"));
    // The variant inherits its family's values and adds its own.
    let hot = lib.find("imaginary-steel-hot").unwrap();
    assert_eq!(value(hot, "E"), Some((200.0, "GPa".into())));
    assert_eq!(value(hot, "S_y"), Some((300.0, "MPa".into())));
    assert_eq!(hot.curves.len(), 1);
    assert_eq!(materials::validate(&lib, false), Vec::<String>::new());
    // A Puzzle library.json has no tag; a Cruncha library reads as it is.
    let bare = file.replace(r#""format": "puzzle-materials", "version": 1, "scope": "user", "#, "");
    assert_eq!(materials_import::import(&bare, "p", "P").unwrap().materials.len(), 2);
    assert_eq!(materials_import::import(FIXTURE, "x", "x").unwrap().library.id, "test");
    assert!(materials_import::import(r#"{"format": "something"}"#, "x", "x").unwrap_err().contains("cicada-materials"));
}

// ADR-0053: a material's Annex 3-D model inserts the class row, the Annex 3-D template and the
// Ramberg–Osgood template fitted beside it, all reading the material's E, S_y and S_u.
fn with_model(class: &str, s_u: f64) -> Library {
    let mut lib = materials::parse(FIXTURE).unwrap();
    let m = &mut lib.materials[0];
    m.properties.push(materials::Property {
        key: "S_u".into(), name: "Tensile strength".into(), value: s_u, unit: "MPa".into(), basis: String::new(), source: 0, reference: String::new(),
    });
    m.properties.push(materials::Property {
        key: "α".into(), name: "Mean coefficient of thermal expansion".into(), value: 12.0, unit: "µm/(m·K)".into(), basis: String::new(), source: 0, reference: String::new(),
    });
    m.models.push(materials::Model { kind: "asme-3d".into(), class: class.into(), basis: "inferred from type and group".into(), source: 0, reference: String::new() });
    lib
}

#[test]
fn a_stress_strain_model_inserts_annex_3d_with_ramberg_osgood_beside_it() {
    let lib = with_model("ferritic", 450.0);
    let picks = ["m0".to_string()];
    let cells = materials::material_cells(&lib, "unobtainium", Some(&picks)).unwrap();
    let c = calcs(&cells);
    let sources: Vec<&str> = c.iter().map(|(s, _)| s.as_str()).collect();
    // The material's E, S_y and S_u, the class row, then the two templates' calcs.
    for want in ["E = 200 GPa", "S_y = 300 MPa", "S_u = 450 MPa", "c_m2 = 0.6", "T_d = 20 °C", "σ_y = S_y = ?? MPa", "n = n_RO = ??", "σ_max = S_u = ?? MPa", "ε_u = ε_(u,3D) = ??"] {
        assert!(sources.contains(&want), "{want} missing: {sources:?}");
    }
    assert!(!sources.iter().any(|s| s.starts_with("E = 200 GPa_") || s.ends_with('_')), "no placeholder is left: {sources:?}");
    // Every calc evaluates, and the Ramberg–Osgood fit agrees with the Annex 3-D one.
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    let mut vars = Vars::new();
    for (s, _) in &c {
        let shown = calculate(s, &mut vars, &opts);
        assert!(!shown.contains("Error"), "{s} → {shown}");
    }
    let n = |x: &str| vars.get(x).and_then(|v| v.as_f64()).unwrap_or_else(|| panic!("{x}: {:?}", vars.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>()));
    assert!((n("n_fit") - n("n_RO")).abs() < 1e-12);
    assert!(n("m₂") > 0.0);
    // The preview draws the true curve to the true ultimate.
    let pv = materials::model_preview(&lib, "unobtainium", 0);
    assert_eq!(pv.len(), 25);
    assert!((pv[24][1] - n("σ_(t,u)")).abs() < 1e-6, "{pv:?}");
}

#[test]
fn the_whole_record_keeps_its_own_alpha_and_renames_the_fits() {
    let lib = with_model("ferritic", 450.0);
    let cells = materials::material_cells(&lib, "unobtainium", None).unwrap();
    let sources: Vec<String> = calcs(&cells).into_iter().map(|(s, _)| s).collect();
    assert!(sources.contains(&"α = 12 µm/(m·K)".to_string()));
    assert!(sources.iter().any(|s| s.starts_with("α_RO = ")), "the Ramberg–Osgood α is renamed: {sources:?}");
    assert_eq!(materials::validate(&lib, false), Vec::<String>::new());
}

#[test]
fn a_model_outside_annex_3d_says_so() {
    // R = 300/305 is above r₀ = 0.95 for duplex: m₂ < 0.
    let lib = with_model("duplex", 305.0);
    assert!(materials::validate(&lib, false).iter().any(|p| p.contains("below the class's r₀")), "{:?}", materials::validate(&lib, false));
    let lib = with_model("unknownClass", 450.0);
    assert!(materials::validate(&lib, false).iter().any(|p| p.contains("isn't one of Table 3-D.1's")));
    assert_eq!(materials::infer_asme3d_class("Metal", "Aluminum", "6061 T6, AL"), Some("aluminum"));
    assert_eq!(materials::infer_asme3d_class("Polymer", "Plastic Unfilled", "PEEK"), None);
    // Every class is a row of the class table.
    let table = cruncha_templates::parse(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../templates/materials/tables/materials.tables.asme3dClasses.cruncha.md")).unwrap()).unwrap();
    let rows: Vec<String> = table.manifest.table.unwrap().rows.iter().map(|r| format!("{:?}", r[0])).collect();
    for (_, label) in materials::ASME3D_CLASSES {
        assert!(rows.iter().any(|r| r.contains(label)), "{label} isn't a row: {rows:?}");
    }
}

// ADR-0053 §5: with E, S_y and S_u against temperature, the model is inserted at a temperature
// T_d, and its curves follow it (made-up values).
fn warm(t0: f64) -> Library {
    let mut lib = with_model("ferritic", 450.0);
    let m = &mut lib.materials[0];
    let curve = |key: &str, unit: &str, pts: [[f64; 2]; 3]| materials::Curve {
        key: key.into(), name: format!("{key} against temperature"), x: "T".into(), x_unit: "°C".into(), y_unit: unit.into(),
        points: pts.to_vec(), log: false, basis: String::new(), source: 0, reference: String::new(),
    };
    m.curves = vec![
        curve("E_T", "GPa", [[t0, 205.0], [200.0, 190.0], [400.0, 170.0]]),
        curve("S_yT", "MPa", [[t0, 310.0], [200.0, 260.0], [400.0, 210.0]]),
        curve("S_uT", "MPa", [[t0, 460.0], [200.0, 420.0], [400.0, 380.0]]),
    ];
    lib
}

fn evaluate(sources: &[String], extra: &[&str]) -> Vars {
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    let mut vars = Vars::new();
    for s in sources.iter().map(String::as_str).chain(extra.iter().copied()) {
        let shown = calculate(s, &mut vars, &opts);
        assert!(!shown.contains("Error"), "{s} → {shown}");
    }
    vars
}

#[test]
fn a_model_with_values_against_temperature_follows_t_d() {
    let lib = warm(0.0);
    let picks = ["m0".to_string()];
    let cells = materials::material_cells(&lib, "unobtainium", Some(&picks)).unwrap();
    let sources: Vec<String> = calcs(&cells).into_iter().map(|(s, _)| s).collect();
    for want in ["T_d = 20 °C", "E = E_T(T_d) = ?? GPa", "S_y = S_yT(T_d) = ?? MPa", "S_u = S_uT(T_d) = ?? MPa"] {
        assert!(sources.iter().any(|s| s == want), "{want}: {sources:?}");
    }
    assert!(sources.iter().any(|s| s.starts_with("E_T(T) = lerp(")), "the curves' functions come with it");
    let at = |t: &str| {
        let changed: Vec<String> = sources.iter().map(|s| if s.starts_with("T_d = ") { format!("T_d = {t}") } else { s.clone() }).collect();
        let v = evaluate(&changed, &[]);
        let n = |x: &str| v.get(x).and_then(|v| v.as_f64()).unwrap();
        (n("E"), n("σ_(t,u)"), n("n_RO"), n("n_fit"))
    };
    let (e20, top20, n20, fit20) = at("20 °C");
    let (e300, top300, _, _) = at("300 °C");
    assert!((e20 - 203.5).abs() < 1e-9, "E at 20 °C is read off its curve: {e20}");
    assert!((e300 - 180.0).abs() < 1e-9, "{e300}");
    assert!(top300 < top20, "a hotter steel's true ultimate is lower");
    assert!((n20 - fit20).abs() < 1e-12);
}

#[test]
fn the_whole_record_keeps_room_values_and_names_the_ones_at_temperature() {
    let lib = warm(0.0);
    let cells = materials::material_cells(&lib, "unobtainium", None).unwrap();
    let sources: Vec<String> = calcs(&cells).into_iter().map(|(s, _)| s).collect();
    assert!(sources.contains(&"E = 200 GPa".to_string()), "the room value stays E");
    assert!(sources.contains(&"E_3D = E_T(T_d) = ?? GPa".to_string()), "{sources:?}");
    assert!(sources.contains(&"S_(y,3D) = S_yT(T_d) = ?? MPa".to_string()), "{sources:?}");
    assert!(sources.contains(&"E_RO = E_3D = ?? GPa".to_string()), "Ramberg–Osgood reads the values at temperature: {sources:?}");
    assert!(sources.contains(&"σ_y = S_(y,3D) = ?? MPa".to_string()), "{sources:?}");
    let v = evaluate(&sources, &[]);
    assert!((v.get("E_3D").and_then(|x| x.as_f64()).unwrap() - 203.5).abs() < 1e-9);
    assert_eq!(materials::validate(&lib, false), Vec::<String>::new());
}

#[test]
fn curves_that_miss_20_c_start_where_they_all_reach() {
    // Data from 50 °C up: T_d starts at 50 °C, inside every curve.
    let lib = warm(50.0);
    let cells = materials::material_cells(&lib, "unobtainium", Some(&["m0".to_string()])).unwrap();
    assert!(calcs(&cells).iter().any(|(s, _)| s == "T_d = 50 °C"));
}
