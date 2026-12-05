// SPDX-License-Identifier: GPL-3.0-or-later
//! Charts from calcs (ADR-0050 stage 1): `plot(…)` samples a series, keeps its jumps, shows
//! it in the units the calc asks for, and names its series and axes from the source.

use cruncha_chart::Chart;
use cruncha_eval::{Options, UnitAware, Vars, calculate, evaluate, prepare};

fn opts() -> Options {
    Options { unit_aware: UnitAware::Always, ..Options::default() }
}

/// The last line's chart (or its error), after the lines before it.
fn chart(lines: &[&str]) -> Result<Chart, String> {
    let opts = opts();
    let mut vars = Vars::new();
    let (last, before) = lines.split_last().unwrap();
    for l in before {
        calculate(l, &mut vars, &opts);
    }
    let stmt = prepare(last, &opts).map_err(|e| format!("{last}: {e}"))?;
    let out = evaluate(&stmt, &vars, &opts);
    match (out.chart, out.error) {
        (Some(c), None) => Ok(c),
        (_, Some(e)) => Err(e),
        _ => Err(format!("no chart: {}", out.result)),
    }
}

const BEAM: [&str; 5] = [
    "L = 6 'm'",
    "a = 2 'm'",
    "P = 30 'kN'",
    "R_A = P × (L - a) / L = ?? kN",
    "V(x, a, P, R_A) = { R_A if x < a; R_A - P otherwise }",
];

#[test]
fn a_shear_diagram_keeps_its_jump_at_the_load() {
    let mut lines = BEAM.to_vec();
    lines.push("shear = plot(V(x, a, P, R_A), x, 0 'm', L) = ?? kN, m");
    let c = chart(&lines).unwrap();
    assert_eq!((c.x.label.as_str(), c.x.unit.as_str(), c.y.label.as_str(), c.y.unit.as_str()), ("x", "m", "V", "kN"));
    let p = &c.series[0].points;
    assert_eq!(p.first().unwrap(), &[0.0, 20.0]);
    assert_eq!(p.last().unwrap(), &[6.0, -10.0]);
    // The step at x = a: its two sides a billionth of the span apart, 20 kN and −10 kN.
    let k = p.windows(2).position(|w| (w[0][1] - w[1][1]).abs() > 1.0).expect("a jump");
    let (left, right) = (p[k], p[k + 1]);
    assert!((left[0] - 2.0).abs() < 1e-7 && (right[0] - 2.0).abs() < 1e-7, "{left:?} {right:?}");
    assert_eq!((left[1], right[1]), (20.0, -10.0));
    // Flat runs need few samples: nothing near the even steps' count.
    assert!(p.len() < 90, "{} points", p.len());
}

#[test]
fn a_moment_diagram_is_sampled_closely_where_it_bends() {
    // A uniform load: M(x) = w x (L − x) / 2, a parabola; the chart stays within 0.3 % of it.
    let lines = ["w = 4 'kN/m'", "L = 5 'm'", "M(x, w, L) = w × x × (L - x) / 2", "moment = plot(M(x, w, L), x, 0 'm', L) = ?? kN·m"];
    let c = chart(&lines).unwrap();
    assert_eq!(c.y.unit, "kN·m");
    let p = &c.series[0].points;
    let peak = 4.0 * 25.0 / 8.0;
    for w in p.windows(2) {
        let xm = 0.5 * (w[0][0] + w[1][0]);
        let exact = 4.0 * xm * (5.0 - xm) / 2.0;
        assert!((0.5 * (w[0][1] + w[1][1]) - exact).abs() < 0.003 * peak, "between {w:?}");
    }
    assert!(p.iter().any(|q| (q[0] - 2.5).abs() < 0.1 && (q[1] - peak).abs() < 1e-9));
}

#[test]
fn units_come_from_the_display_or_as_stated() {
    let mut lines = BEAM.to_vec();
    lines.push("s1 = plot(V(x, a, P, R_A), x, 0 'mm', L) = ?? N");
    let c = chart(&lines).unwrap();
    // x as the range was stated (mm), y as asked (N).
    assert_eq!((c.x.unit.as_str(), c.y.unit.as_str()), ("mm", "N"));
    assert_eq!(c.series[0].points[0], [0.0, 20000.0]);
    assert_eq!(c.series[0].points.last().unwrap(), &[6000.0, -10000.0]);
    let mut lines = BEAM.to_vec();
    lines.push("s2 = plot(V(x, a, P, R_A), x, 0 'm', L) = ?? kN·m");
    assert!(chart(&lines).unwrap_err().contains("kN·m isn't a unit of the chart's y-axis"), "{:?}", chart(&lines));
}

#[test]
fn a_parametric_curve_plots_strain_against_stress() {
    // Ramberg–Osgood: ε = σ/E + 0.002 (σ/σ_y)^n, strain on the x-axis in %.
    let lines = [
        "E = 200 'GPa'",
        "σ_y = 350 'MPa'",
        "n = 12",
        "ε(σ, E, σ_y, n) = σ / E + 0.002 × (σ / σ_y)^n",
        "σ_t(σ, ε) = σ × (1 + ε)",
        "ε_t(ε) = ln(1 + ε)",
        "both = plot([curve(ε(σ, E, σ_y, n), σ); curve(ε_t(ε(σ, E, σ_y, n)), σ_t(σ, ε(σ, E, σ_y, n)))], σ, 0 'MPa', 450 'MPa') = ?? MPa, %",
    ];
    let c = chart(&lines).unwrap();
    assert_eq!((c.x.label.as_str(), c.x.unit.as_str(), c.y.unit.as_str()), ("ε", "%", "MPa"));
    assert_eq!(c.series.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), ["σ", "σ_t"]);
    // At σ = 350 MPa: ε = 0.175 % + 0.2 % = 0.375 %.
    let eng = &c.series[0].points;
    let near = eng.iter().min_by(|a, b| (a[1] - 350.0).abs().total_cmp(&(b[1] - 350.0).abs())).unwrap();
    let want = 100.0 * (near[1] / 200e3 + 0.002 * (near[1] / 350.0f64).powi(12));
    assert!((near[0] - want).abs() < 1e-9, "{near:?}");
    assert!(eng.last().unwrap()[0] > 2.0, "the curve runs past 2 % strain");
    // The true curve lies above the engineering one in stress.
    assert!(c.series[1].points.last().unwrap()[1] > 450.0);
}

#[test]
fn data_points_go_with_a_curve() {
    let lines = [
        "ε_test = [0.001; 0.002; 0.004]",
        "σ_test = [200; 330; 370] 'MPa'",
        "E = 200 'GPa'",
        "f = plot([curve(σ / E, σ); points(ε_test, σ_test)], σ, 0 'MPa', 400 'MPa') = ?? MPa",
    ];
    let c = chart(&lines).unwrap();
    assert!(c.series[1].markers && !c.series[0].markers);
    assert_eq!(c.series[1].points, [[0.001, 200.0], [0.002, 330.0], [0.004, 370.0]]);
    assert_eq!(c.series[1].label, "σ_test");
}

#[test]
fn options_and_errors_say_what_to_do() {
    let mut lines = BEAM.to_vec();
    lines.push("s = plot(V(x, a, P, R_A), x, 0 'm', L, \"from zero, log y\")");
    let c = chart(&lines).unwrap();
    assert!(c.from_zero && c.y.log);
    let mut lines = BEAM.to_vec();
    lines.push("s = plot(V(x, a, P, R_A), x, 0 'm', L, \"logy\")");
    assert!(chart(&lines).unwrap_err().contains("the options are log x"));
    let mut lines = BEAM.to_vec();
    lines.push("s = plot(V(x, a, P, R_A), x, L, 0 'm')");
    assert!(chart(&lines).unwrap_err().contains("must be above its start"));
    let mut lines = BEAM.to_vec();
    lines.push("s = plot([V(x, a, P, R_A); x], x, 0 'm', L)");
    assert!(chart(&lines).unwrap_err().contains("one chart has one y-axis"));
    // x is the call's own: the document's x doesn't matter, and the chart reads no x.
    let stmt = prepare("s = plot(V(x, a, P, R_A), x, 0 'm', L)", &opts()).unwrap();
    assert!(!stmt.reads.contains(&"x".to_string()) && stmt.reads.contains(&"R_A".to_string()), "{:?}", stmt.reads);
}

/// The probe (ADR-0050 §4): values evaluated by the engine at the x asked for, with the slope
/// and the secant, each worked by hand.
#[test]
fn a_probe_reads_the_engine_not_the_samples() {
    let probe = |lines: &[&str], x: f64| {
        let opts = opts();
        let mut vars = Vars::new();
        let (last, before) = lines.split_last().unwrap();
        for l in before {
            calculate(l, &mut vars, &opts);
        }
        cruncha_eval::chart_probe(&prepare(last, &opts).unwrap(), &vars, &opts, x).unwrap()
    };
    // Shear: 20 kN left of the load, flat.
    let mut lines = BEAM.to_vec();
    lines.push("shear = plot(V(x, a, P, R_A), x, 0 'm', L) = ?? kN, m");
    let p = probe(&lines, 1.0);
    assert_eq!((p.series[0].y, p.series[0].slope, p.series[0].t), (Some(20.0), Some(0.0), Some(1.0)));
    assert_eq!((p.slope_unit.as_str(), p.var_unit.as_str()), ("kN/m", "m"));
    // Moment under a uniform load at 1.5 m: w x (L − x)/2 = 4 × 1.5 × 3.5 / 2 = 10.5 kN·m;
    // slope w (L − 2x)/2 = 4 kN; secant 10.5 / 1.5 = 7 kN.
    let p = probe(&["w = 4 'kN/m'", "L = 5 'm'", "M(x, w, L) = w × x × (L - x) / 2", "m = plot(M(x, w, L), x, 0 'm', L) = ?? kN·m"], 1.5);
    let s = &p.series[0];
    assert!((s.y.unwrap() - 10.5).abs() < 1e-9 && (s.slope.unwrap() - 4.0).abs() < 1e-6 && (s.secant.unwrap() - 7.0).abs() < 1e-9, "{s:?}");
    assert_eq!(p.slope_unit, "kN·m/m");
    // Ramberg–Osgood at 0.375 % strain: σ = 350 MPa; E_t = 1 / (1/E + 0.002 n σ^(n−1)/σ_y^n)
    // = 1 / (5e-6 + 6.857143e-5) = 13592.2 MPa; E_s = 350 / 0.00375 = 93333.3 MPa.
    let p = probe(
        &["E = 200 'GPa'", "σ_y = 350 'MPa'", "n = 12", "ε(σ, E, σ_y, n) = σ / E + 0.002 × (σ / σ_y)^n", "c = plot(curve(ε(σ, E, σ_y, n), σ), σ, 0 'MPa', 450 'MPa') = ?? MPa, %"],
        0.375,
    );
    let s = &p.series[0];
    assert!((s.y.unwrap() - 350.0).abs() < 1e-6 && (s.t.unwrap() - 350.0).abs() < 1e-6, "{s:?}");
    assert!((s.slope.unwrap() - 13592.233).abs() < 0.5, "tangent modulus {s:?}");
    assert!((s.secant.unwrap() - 93333.333).abs() < 0.01, "secant modulus {s:?}");
    assert_eq!((p.slope_unit.as_str(), p.var_unit.as_str()), ("MPa", "MPa"));
}

/// The calcs a pinned probe keeps (app/src/lib/editor/chartView.test.ts writes these exact
/// sources) evaluate to the probe's values.
#[test]
fn kept_probes_evaluate_to_what_the_probe_showed() {
    let run = |lines: &[&str]| {
        let opts = opts();
        let mut vars = Vars::new();
        let mut out = String::new();
        for l in lines {
            out = calculate(l, &mut vars, &opts);
        }
        out.rsplit(" = ").next().unwrap_or_default().to_string()
    };
    let with = |extra: &str| {
        let mut l = BEAM.to_vec();
        l.push(extra);
        run(&l)
    };
    assert_eq!(with("V_p = V((1 'm'), a, P, R_A) = ?? kN"), "20 kN");
    assert!(with("V_tan = derivative(V(x, a, P, R_A), x, 1 'm') = ?? kN/m").starts_with('0'), "{}", with("V_tan = derivative(V(x, a, P, R_A), x, 1 'm') = ?? kN/m"));
    assert_eq!(with("V_sec = V((1 'm'), a, P, R_A) / (1 'm') = ?? kN/m"), "20 kN/m");
    let ro = ["E = 200 'GPa'", "σ_y = 350 'MPa'", "n = 12", "ε(σ, E, σ_y, n) = σ / E + 0.002 × (σ / σ_y)^n"];
    let with_ro = |extra: &str| {
        let mut l = ro.to_vec();
        l.push(extra);
        run(&l)
    };
    let tan = with_ro("σ_tan = derivative(σ, σ, 350 'MPa') / derivative(ε(σ, E, σ_y, n), σ, 350 'MPa') = ?? MPa");
    assert!(tan.replace(",", "").starts_with("13592.23"), "{tan}");
    let sec = with_ro("σ_sec = (350 'MPa') / ε((350 'MPa'), E, σ_y, n) = ?? MPa");
    assert!(sec.replace(",", "").starts_with("93333.3"), "{sec}");
}

/// `samples(…)` (ADR-0050 §5): a chart's series at even steps, as a data frame in units.
#[test]
fn samples_are_a_live_data_frame() {
    let frame = |lines: &[&str]| {
        let opts = opts();
        let mut vars = Vars::new();
        let (last, before) = lines.split_last().unwrap();
        for l in before {
            calculate(l, &mut vars, &opts);
        }
        let out = evaluate(&prepare(last, &opts).unwrap(), &vars, &opts);
        assert!(out.error.is_none(), "{:?}", out.error);
        out.result
    };
    let mut lines = BEAM.to_vec();
    lines.push("s = samples(V(x, a, P, R_A), x, 0 'm', L, 4) = ?");
    let r = frame(&lines);
    // x at 0, 2, 4 and 6 m; at x = 2 m the load is applied: x < a fails, so −10 kN.
    // Rows of plain numbers in the columns' units (x in m, V in kN), not fractions.
    for want in ["x\tV", "m\tkN", "0\t20", "2\t-10", "6\t-10"] {
        assert!(r.contains(want), "{want:?} in {r}");
    }
    let ro = [
        "E = 200 'GPa'",
        "σ_y = 350 'MPa'",
        "n = 12",
        "ε(σ, E, σ_y, n) = σ / E + 0.002 × (σ / σ_y)^n",
        "post = samples(curve(ε(σ, E, σ_y, n), σ), σ, 350 'MPa', 450 'MPa', 3) = ?",
    ];
    let r = frame(&ro);
    // A curve gives its x and its y: ε (plain) and σ (MPa), at 350, 400 and 450 MPa.
    for want in ["ε", "σ", "MPa", "350", "400", "450", "0.00375"] {
        assert!(r.contains(want), "{want} in {r}");
    }
    // The Ramberg–Osgood template's table: each curve's columns named after their functions,
    // stresses in the unit σ was stated in (not Pa), and the table on the line under the call.
    let template = [
        "E = 200 'GPa'",
        "σ_y = 250 'MPa'",
        "σ_max = 400 'MPa'",
        "n = 10",
        "ε(σ, E, σ_y, n) = σ / E + 0.002 × (σ / σ_y)^n",
        "σ_t(σ, ε) = σ × (1 + ε)",
        "ε_t(ε) = ln(1 + ε)",
        "post = samples([curve(ε(σ, E, σ_y, n), σ); curve(ε_t(ε(σ, E, σ_y, n)), σ_t(σ, ε(σ, E, σ_y, n)))], σ, σ_y, σ_max, 3) = ?",
    ];
    let opts = opts();
    let mut vars = Vars::new();
    for l in &template[..template.len() - 1] {
        calculate(l, &mut vars, &opts);
    }
    let out = evaluate(&prepare(template.last().unwrap(), &opts).unwrap(), &vars, &opts);
    assert!(out.error.is_none(), "{:?}", out.error);
    let r = &out.result;
    for want in ["ε\tσ\tε_t\tσ_t", "\tMPa\tnull\tMPa", "\t250\t", "\t400\t"] {
        assert!(r.contains(want), "{want:?} in {r}");
    }
    assert!(!r.contains("kg"), "{r}");
    assert!(out.tex.starts_with("\\begin{aligned}") && out.tex.contains("\\\\&= "), "{}", out.tex);
    let mut bad = BEAM.to_vec();
    bad.push("s = samples(V(x, a, P, R_A), x, 0 'm', L, 1) = ?");
    let mut vars = Vars::new();
    for l in &bad[..bad.len() - 1] {
        calculate(l, &mut vars, &opts);
    }
    let out = evaluate(&prepare(bad.last().unwrap(), &opts).unwrap(), &vars, &opts);
    assert!(out.error.unwrap_or_default().contains("2 to 10000 values"));
}

/// A chart's Export range (app/src/lib/editor/chartView.test.ts writes these sources) gives a
/// frame the engine evaluates.
#[test]
fn exported_ranges_evaluate() {
    let opts = opts();
    let mut vars = Vars::new();
    for l in BEAM.iter().chain(&["E = 200 'GPa'", "σ_y = 350 'MPa'", "n = 12", "ε(σ, E, σ_y, n) = σ / E + 0.002 × (σ / σ_y)^n"]) {
        calculate(l, &mut vars, &opts);
    }
    for src in ["V_r = samples(V(x, a, P, R_A), x, 0 'm', 4 'm', 21)", "σ_r = samples(curve(ε(σ, E, σ_y, n), σ), σ, 350 'MPa', 450 'MPa', 21)", "x_s = [0; 2] 'm'", "ε_s = [0.00375]"] {
        let out = evaluate(&prepare(src, &opts).unwrap(), &vars, &opts);
        assert!(out.error.is_none() && !out.values.is_empty(), "{src}: {:?} {}", out.error, out.result);
    }
}
