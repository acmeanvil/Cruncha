// SPDX-License-Identifier: GPL-3.0-or-later
//! Ordinary differential equations (ADR-0048 stage 1). Every expected value is a closed form
//! worked by hand; results are shown to the digits the solver's error estimate supports, so the
//! cases compare a prefix.

use cruncha_eval::{Options, UnitAware, Vars, calculate, evaluate, prepare};

fn opts() -> Options {
    Options { unit_aware: UnitAware::Always, ..Options::default() }
}

fn result(lines: &[&str]) -> String {
    let opts = opts();
    let mut vars = Vars::new();
    let mut out = String::new();
    for l in lines {
        out = calculate(l, &mut vars, &opts);
    }
    out.rsplit(" = ").next().unwrap_or_default().to_string()
}

fn starts(lines: &[&str], want: &str) {
    let got = result(lines);
    assert!(got.starts_with(want), "{}: got `{got}`, expected `{want}…`", lines.last().unwrap());
}

#[test]
fn a_first_order_equation() {
    // y′ = y, y(0) = 1: y(1) = e = 2.71828182845905.
    starts(&["y = ode(y, t, y, 0, 1, 1)", "z = y(1) = ?"], "2.7182818");
    // In between, from the solver's own interpolation: y(0.5) = √e = 1.64872127070013.
    starts(&["y = ode(y, t, y, 0, 1, 1)", "z = y(0.5) = ?"], "1.648721");
    // Solved backwards: y′ = y from t = 1, y(1) = e, to t = 0: y(0) = 1.
    starts(&["y = ode(y, t, y, 1, e, 0)", "z = y(0) = ?"], "1");
}

#[test]
fn newton_cooling_with_units() {
    // T′ = −k (T − T_a), T(0) = 90 °C, T_a = 20 °C, k = 0.01 /s:
    // T(300 s) = 20 + 70 e^(−3) = 23.4850947893 °C.
    let doc = ["k = 0.01 '1/s'", "T_a = 20 '°C'", "T = ode(-k × (T - T_a), t, T, 0 's', 90 '°C', 600 's')"];
    let mut lines = doc.to_vec();
    lines.push("T_5 = T(300 's') = ?? °C");
    starts(&lines, "23.48509");
    // The same time in minutes.
    let mut lines = doc.to_vec();
    lines.push("T_5 = T(5 'min') = ?? °C");
    starts(&lines, "23.48509");
    // The variable and the unknown are the call's own: not something the calc reads.
    let mut reads = prepare("T = ode(-k × (T - T_a), t, T, 0 's', 90 '°C', 600 's')", &opts()).unwrap().reads;
    reads.sort();
    assert_eq!(reads, ["T_a", "k"]);
}

#[test]
fn a_system() {
    // x″ = −(k/m) x as x′ = v, v′ = −(k/m) x; k/m = 4 /s² (ω = 2 /s), x(0) = 0.1 m, v(0) = 0:
    // x(t) = 0.1 cos 2t, v(t) = −0.2 sin 2t. At t = 1 s: x = 0.1 cos 2 = −0.0416146836547 m,
    // v = −0.2 sin 2 = −0.181859485365 m/s.
    let doc = ["k = 4 'N/m'", "m = 1 'kg'", "x, v = ode([v; -k / m × x], t, [x; v], 0 's', [0.1 'm'; 0 'm/s'], 5 's')"];
    let mut lines = doc.to_vec();
    lines.push("x_1 = x(1 's') = ?? m");
    starts(&lines, "-0.041614");
    let mut lines = doc.to_vec();
    lines.push("v_1 = v(1 's') = ?? m/s");
    starts(&lines, "-0.181859");
}

#[test]
fn what_is_refused_says_why() {
    let check = |lines: &[&str], want: &str| {
        let got = result(lines);
        assert!(got.contains(want), "{}: got `{got}`, expected it to say `{want}`", lines.last().unwrap());
    };
    // The rate must have the unknown's unit per the variable's.
    check(&["T = ode(T, t, T, 0 's', 90 '°C', 600 's') = ?"], "must have T's unit per t's unit");
    check(&["x, v = ode([v], t, [x; v], 0, [1; 0], 1) = ?"], "2 unknowns and 1 rates");
    check(&["y = ode(y, t, y, 0, [1; 2], 1) = ?"], "1 unknowns and 2 start values");
    check(&["y = ode(y, 2 × t, y, 0, 1, 1) = ?"], "its variable, a name such as t");
    check(&["y = ode(y, t, y, 0 's', 1, 1 'm') = ?"], "same kind of unit");
    // A solution is defined over the range solved.
    check(&["y = ode(y, t, y, 0, 1, 1)", "z = y(2) = ?"], "outside the range");
    // y′ = y² from y(0) = 1 blows up at t = 1.
    check(&["y = ode(y^2, t, y, 0, 1, 2) = ?"], "isn't a number");
}

#[test]
fn a_value_read_from_a_solution_is_shown_to_its_digits() {
    let opts = opts();
    let mut vars = Vars::new();
    calculate("y = ode(y, t, y, 0, 1, 1)", &mut vars, &opts);
    let st = prepare("z = y(1) = ?", &opts).unwrap();
    let o = evaluate(&st, &vars, &opts);
    assert_eq!(o.error, None);
    // Not 15 digits: e = 2.71828182845905, the estimate supports about 8 to 10.
    let shown = o.result.rsplit(" = ").next().unwrap();
    assert!(shown.len() < "2.71828182845905".len() && shown.starts_with("2.718281"), "{shown}");
}
