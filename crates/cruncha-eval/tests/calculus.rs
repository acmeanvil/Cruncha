// SPDX-License-Identifier: GPL-3.0-or-later
//! Numeric integrals and derivatives (ADR-0046 §1). Every expected value is worked by hand
//! (the arithmetic is in the comments). A result is shown to the digits its error estimate
//! supports (at most 15), so the cases compare a prefix of the shown value.

use cruncha_eval::{Options, UnitAware, Vars, calculate, evaluate, prepare};

fn opts() -> Options {
    Options { unit_aware: UnitAware::Always, ..Options::default() }
}

/// The result of the last line, after its last " = ".
fn result(lines: &[&str]) -> String {
    let opts = opts();
    let mut vars = Vars::new();
    let mut out = String::new();
    for l in lines {
        out = calculate(l, &mut vars, &opts);
    }
    out.rsplit(" = ").next().unwrap_or_default().to_string()
}

fn check(setup: &[&str], cases: &[(&str, &str)]) {
    let mut failures = Vec::new();
    for (stmt, want) in cases {
        let mut lines = setup.to_vec();
        lines.push(stmt);
        let got = result(&lines);
        if !got.starts_with(want) {
            failures.push(format!("{stmt}: got `{got}`, expected `{want}`"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn integrals_of_plain_numbers() {
    check(&[], &[
        // ∫₀³ 2x dx = 3² = 9 (Gauss–Kronrod is exact for polynomials this low).
        ("z = integral(2 × x, x, 0, 3) = ?", "9"),
        // ∫₀^π sin x dx = 2.
        ("z = integral(sin(x), x, 0, π) = ?", "2"),
        // ∫₀¹ e^(−x²) dx = (√π/2) erf(1) = 0.746824132812427…
        ("z = integral(exp(-x^2), x, 0, 1) = ?", "0.74682413281"),
        // Limits the other way round change the sign; equal limits give 0.
        ("z = integral(2 × x, x, 3, 0) = ?", "-9"),
        ("z = integral(2 × x, x, 1, 1) = ?", "0"),
        // ∫₁^e 1/x dx = 1.
        ("z = integral(1 / t, t, 1, e) = ?", "1"),
    ]);
}

#[test]
fn integrals_carry_units() {
    let beam = ["w = 2 'kN/m'", "L = 3 'm'"];
    check(&beam, &[
        // ∫₀^L w x dx = w L²/2 = 2 × 9 / 2 = 9 kN·m.
        ("z = integral(w × x, x, 0 'm', L) = ?? kN·m", "9 kN·m"),
        // The same in other units: 9 kN·m = 6.63805 kip·ft (9000 / 4448.2216152605 / 0.3048).
        ("z = integral(w × x, x, 0 'ft', L) = ?? kip·ft", "6.6380"),
        // ∫₀^L w dx = w L = 6 kN.
        ("z = integral(w, x, 0 'm', L) = ?? kN", "6 kN"),
    ]);
}

#[test]
fn derivatives() {
    check(&["w = 2 'kN/m'"], &[
        // d/dx x³ at 2 = 3 × 4 = 12.
        ("z = derivative(x^3, x, 2) = ?", "12"),
        // d/dx sin x at 0 = 1.
        ("z = derivative(sin(x), x, 0) = ?", "1"),
        // d/dx (w x²/2) = w x = 2 kN/m × 3 m = 6 kN.
        ("z = derivative(w × x^2 / 2, x, 3 'm') = ?? kN", "6 kN"),
        // d/dt e^t at 1 = e.
        ("z = derivative(exp(t), t, 1) = ?", "2.71828182845"),
    ]);
}

#[test]
fn the_variable_is_the_calls_own() {
    // A document x is shadowed inside the expression, and read where the call isn't binding it.
    check(&["x = 100"], &[
        // ∫₀² x dx = 2, whatever the document's x is.
        ("z = integral(x, x, 0, 2) = ?", "2"),
        // The upper limit is the document's x: ∫₀^100 1 dt = 100.
        ("z = integral(1, t, 0, x) = ?", "100"),
        // After the call, x is the document's again: 2 + 100.
        ("z = integral(x, x, 0, 2) + x = ?", "102"),
    ]);
    // The variable isn't something the calc reads; the rest is.
    let st = prepare("z = integral(w × x, x, 0 'm', L) = ?", &opts()).unwrap();
    let mut reads = st.reads.clone();
    reads.sort();
    reads.dedup();
    assert_eq!(reads, ["L", "w"]);
    let st = prepare("z = integral(t, t, 0, x) + derivative(t^2, t, x) = ?", &opts()).unwrap();
    let mut reads = st.reads.clone();
    reads.dedup();
    assert_eq!(reads, ["x"]);
}

#[test]
fn calls_nest() {
    check(&[], &[
        // ∫₀² ∫₀¹ x y dy dx = ∫₀² x/2 dx = 1.
        ("z = integral(integral(x × y, y, 0, 1), x, 0, 2) = ?", "1"),
        // d/dx ∫₀^x t² dt = x², at 3: 9.
        ("z = derivative(integral(t^2, t, 0, x), x, 3) = ?", "9"),
    ]);
    let st = prepare("z = integral(integral(x × y, y, 0, 1), x, 0, 2) = ?", &opts()).unwrap();
    assert!(st.reads.is_empty(), "{:?}", st.reads);
}

#[test]
fn the_echo_leaves_the_variable_as_a_name() {
    let opts = opts();
    let mut vars = Vars::new();
    for l in ["w = 2 'kN/m'", "L = 3 'm'"] {
        calculate(l, &mut vars, &opts);
    }
    let st = prepare("z = integral(w × x, x, 0 'm', L) = ?? kN·m", &opts).unwrap();
    let o = evaluate(&st, &vars, &opts);
    assert_eq!(o.error, None);
    assert!(o.result.ends_with("9 kN·m"), "{}", o.result);
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
}

#[test]
fn what_is_refused_says_why() {
    check(&["L = 3 'm'", "T = 20 '°C'"], &[
        ("z = integral(x, x, 0 's', L) = ?", "Error. The two limits of an integral must have the same kind of unit"),
        ("z = integral(x, x, 0 '°C', T) = ?", "Error. The lower limit is on an offset scale"),
        ("z = integral(x, 2 × x, 0, 1) = ?", "Error. the second argument of integral is its variable"),
        ("z = integral(x) = ?", "Error. integral takes an expression, then its variable"),
        ("z = integral(x, x, 0) = ?", "Error. integral takes an expression, its variable and the two limits"),
        ("z = derivative(x^2, x) = ?", "Error. derivative needs the point where it is taken"),
        // The engine's own error, with where it happened.
        ("z = integral(1 / x, x, -1, 1) = ?", "Error. Divide by zero. (where x is 0)"),
        ("z = integral(x, x, 0, 1, 2) = ?", "Error. The tolerance is a relative one"),
        // An expression whose unit changes with the variable can't be integrated.
        ("z = integral({1 if x < 0.5; 1 'm'}, x, 0, 1) = ?", "Error"),
    ]);
}

#[test]
fn a_result_short_of_its_tolerance_is_kept_with_a_warning() {
    let opts = opts();
    // A step has no derivative: the differences grow as the step shrinks, and the estimate
    // never settles. The result is kept, with the warning.
    let st = prepare("z = derivative(floor(10 × x), x, 0.5) = ?", &opts).unwrap();
    let o = evaluate(&st, &Vars::new(), &opts);
    assert_eq!(o.error, None, "{}", o.result);
    assert!(o.warnings.iter().any(|w| w.contains("didn't reach its tolerance")), "{:?}", o.warnings);
    // ∫₀¹ 1/√x dx = 2, with a singularity at 0, still meets the default 1e-10.
    let st = prepare("z = integral(1 / sqrt(x), x, 0, 1) = ?", &opts).unwrap();
    let o = evaluate(&st, &Vars::new(), &opts);
    assert!(o.result.starts_with("z = integral") && o.result.ends_with("= 2"), "{} {:?}", o.result, o.warnings);
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
}
