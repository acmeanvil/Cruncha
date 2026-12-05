// SPDX-License-Identifier: GPL-3.0-or-later
//! The 1-D heat equation (ADR-0048 stage 2), against closed forms and an energy balance, each
//! worked by hand. Values are shown to the digits the error estimate supports: the cases
//! compare a prefix.

use cruncha_eval::{Options, UnitAware, Vars, calculate, prepare};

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
fn a_sine_decays_between_fixed_ends() {
    // u = sin(πx/L) e^(−απ²t/L²), L = 1 m, α = 0.01 m²/s: at x = L/2, t = 10 s,
    // e^(−0.0986960440 × 10) = 0.372708.
    let doc = ["α = 0.01 'm²/s'", "L = 1 'm'", "u = heat(α, x, 0 'm', L, t, 20 's', sin(π × x / L), fixed(0), fixed(0))"];
    let mut lines = doc.to_vec();
    lines.push("u_m = u(L / 2, 10 's') = ?");
    starts(&lines, "0.372");
    // Between grid points and at the end time: x = 0.3 m, t = 20 s: sin(0.3π) e^(−1.97392) =
    // 0.809017 × 0.138911 = 0.112382.
    let mut lines = doc.to_vec();
    lines.push("u_q = u(0.3 'm', 20 's') = ?");
    starts(&lines, "0.112");
    // x and t are the call's own.
    let mut reads = prepare("u = heat(α, x, 0 'm', L, t, 20 's', sin(π × x / L), fixed(0), fixed(0))", &opts()).unwrap().reads;
    reads.sort();
    reads.dedup();
    assert_eq!(reads, ["L", "α"]);
}

#[test]
fn a_cosine_decays_between_insulated_ends() {
    // u = cos(πx/L) e^(−απ²t/L²): at x = 0, t = 10 s, 0.372708.
    starts(
        &["u = heat(0.01 'm²/s', x, 0 'm', 1 'm', t, 10 's', cos(π × x / 1 'm'), insulated(), insulated())", "u_0 = u(0 'm', 10 's') = ?"],
        "0.372",
    );
}

#[test]
fn a_heat_flux_raises_the_mean_temperature_by_the_energy_put_in() {
    // q = 1 kW/m² into a bar insulated at its other end, k = 50 W/(m·K), α = 1e-5 m²/s,
    // L = 0.1 m: the mean rises q α t / (k L) = 1000 × 1e-5 × 100 / (50 × 0.1) = 0.2 K in
    // 100 s, from 20 °C to 20.2 °C.
    starts(
        &[
            "L = 0.1 'm'",
            "T = heat(1e-5 'm²/s', x, 0 'm', L, t, 100 's', 20 '°C', flux(1 'kW/m²', 50 'W/(m·K)'), insulated())",
            "T_mean = integral(T(x, 100 's'), x, 0 'm', L) / L = ?? °C",
        ],
        "20.19",
    );
}

#[test]
fn convection_settles_to_the_steady_profile() {
    // 100 °C at x = 0, convection to 20 °C at x = L with Bi = hL/k = 100 × 0.1 / 10 = 1:
    // steady T(L) = 100 − 80 × Bi/(1 + Bi) = 60 °C. Settled after 20 L²/α = 20000 s.
    starts(
        &[
            "L = 0.1 'm'",
            "T = heat(1e-5 'm²/s', x, 0 'm', L, t, 20000 's', 20 '°C', fixed(100 '°C'), convection(100 'W/(m²·K)', 20 '°C', 10 'W/(m·K)'))",
            "T_L = T(L, 20000 's') = ?? °C",
        ],
        "60",
    );
}

#[test]
fn what_is_refused_says_why() {
    let check = |lines: &[&str], want: &str| {
        let got = result(lines);
        assert!(got.contains(want), "{}: got `{got}`, expected it to say `{want}`", lines.last().unwrap());
    };
    check(&["u = heat(0.01 'm/s', x, 0 'm', 1 'm', t, 1 's', 0, fixed(0), fixed(0)) = ?"], "α has the wrong kind of unit");
    check(&["u = heat(0.01 'm²/s', x, 0 'm', 1 'm', t, 1 's', 20 '°C', fixed(1 'm'), insulated()) = ?"], "wrong kind of unit");
    check(&["u = heat(0.01 'm²/s', x, 0 'm', 1 'm', t, 1 's', 0, 5, insulated()) = ?"], "An end of heat is fixed");
    check(&["u = heat(0.01 'm²/s', x, 0 'm', 1 'm', t, 1 's', 0, flux(5), insulated()) = ?"], "flux(q, k)");
    check(&["u = heat(0.01 'm²/s', x, 0 'm', 1 'm', t, 1 's', 0, fixed(0), fixed(0))", "v = u(2 'm', 0.5 's') = ?"], "outside the bar");
}
