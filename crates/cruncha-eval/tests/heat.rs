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
    check(&["u = heat(0.01 'm²/s', x, 0 'm', 1 'm', t, 1 's', 0, fixed(0), fixed(0))", "v = u(2 'm', 0.5 's') = ?"], "outside the range solved");
}

// The wave equation (ADR-0048 stage 2; the owner's form, 2026-12-04).

#[test]
fn a_plucked_string_vibrates_in_its_first_mode() {
    // u = A sin(πx/L) cos(πct/L), A = 10 mm, L = 1 m, c = 100 m/s. At t = 2.5 ms, x = L/2:
    // 10 cos(π/4) = 7.0710678 mm; at t = 10 ms (half a period): −10 mm.
    let doc = ["L = 1 'm'", "u = wave(100 'm/s', x, 0 'm', L, t, 0.02 's', 10 'mm' × sin(π × x / L), 0 'm/s', fixed(0 'm'), fixed(0 'm'))"];
    let mut lines = doc.to_vec();
    lines.push("u_1 = u(L / 2, 2.5 'ms') = ?? mm");
    starts(&lines, "7.07");
    let mut lines = doc.to_vec();
    lines.push("u_2 = u(L / 2, 10 'ms') = ?? mm");
    starts(&lines, "-10");
}

#[test]
fn a_string_started_by_a_velocity() {
    // u(x, 0) = 0, u_t(x, 0) = V sin(πx/L): u = (V L / (πc)) sin(πx/L) sin(πct/L). V = 1 m/s,
    // L = 1 m, c = 100 m/s: at t = 5 ms, x = L/2: 1 / (100π) m = 3.18310 mm.
    starts(
        &[
            "L = 1 'm'",
            "u = wave(100 'm/s', x, 0 'm', L, t, 0.01 's', 0 'm', 1 'm/s' × sin(π × x / L), fixed(0 'm'), fixed(0 'm'))",
            "u_m = u(L / 2, 5 'ms') = ?? mm",
        ],
        "3.18",
    );
}

#[test]
fn a_bar_fixed_at_one_end_and_free_at_the_other() {
    // The first mode of a fixed-free bar: u = A sin(πx/(2L)) cos(πct/(2L)). A = 1 mm, L = 1 m,
    // c = 5000 m/s: a period is 4L/c = 0.8 ms; at half of it the free end is at −1 mm.
    starts(
        &[
            "L = 1 'm'",
            "u = wave(5000 'm/s', x, 0 'm', L, t, 0.8 'ms', 1 'mm' × sin(π × x / (2 × L)), 0 'm/s', fixed(0 'm'), free())",
            "u_L = u(L, 0.4 'ms') = ?? mm",
        ],
        "-1",
    );
}

#[test]
fn what_wave_refuses_says_why() {
    let got = result(&["u = wave(100 'm²/s', x, 0 'm', 1 'm', t, 0.01 's', 0 'm', 0 'm/s', fixed(0 'm'), free()) = ?"]);
    assert!(got.contains("c has the wrong kind of unit"), "{got}");
    let got = result(&["u = wave(100 'm/s', x, 0 'm', 1 'm', t, 0.01 's', 0 'm', 0 'm', fixed(0 'm'), free()) = ?"]);
    assert!(got.contains("start velocity has the wrong kind of unit"), "{got}");
}

// Laplace and Poisson in 2-D (ADR-0048 stage 3; the owner's form, 2026-12-04).

#[test]
fn laplace_on_a_square_with_one_hot_edge() {
    // 100 °C along the top, 0 °C on the other three: at the centre, by symmetry (the four
    // edges' cases sum to 100 everywhere), 25 °C.
    starts(
        &[
            "T = poisson(0, x, 0 'm', 1 'm', y, 0 'm', 1 'm', fixed(0 '°C'), fixed(0 '°C'), fixed(0 '°C'), fixed(100 '°C'))",
            "T_c = T(0.5 'm', 0.5 'm') = ?? °C",
        ],
        "25",
    );
}

#[test]
fn poisson_with_a_source_that_varies() {
    // u = x(1 − x) y(1 − y) has ∇²u = −2y(1 − y) − 2x(1 − x) and is 0 on the unit square's
    // edges; the five-point Laplacian is exact for it: u(0.5, 0.5) = 0.0625.
    starts(
        &[
            "u = poisson(-2 × y × (1 - y) - 2 × x × (1 - x), x, 0, 1, y, 0, 1, fixed(0), fixed(0), fixed(0), fixed(0))",
            "u_c = u(0.5, 0.5) = ?",
        ],
        "0.0625",
    );
}

#[test]
fn insulated_edges_leave_a_linear_profile() {
    // 0 at x = 0, 100 at x = 1, top and bottom insulated: u = 100 x; at x = 0.3, 30.
    starts(
        &["u = poisson(0, x, 0, 1, y, 0, 2, fixed(0), fixed(100), insulated(), insulated())", "u_q = u(0.3, 1.7) = ?"],
        "30",
    );
}

#[test]
fn what_poisson_refuses_says_why() {
    let got = result(&["u = poisson(0, x, 0, 1, y, 0, 1, insulated(), insulated(), insulated(), insulated()) = ?"]);
    assert!(got.contains("isn't unique"), "{got}");
    let got = result(&["u = poisson(5 'K', x, 0 'm', 1 'm', y, 0 'm', 1 'm', fixed(0 '°C'), fixed(10 '°C'), fixed(0 '°C'), fixed(0 '°C')) = ?"]);
    assert!(got.contains("f has the wrong kind of unit"), "{got}");
    let got = result(&["u = poisson(0, x, 0 'm', 1 'm', y, 0 's', 1 's', fixed(0), fixed(0), fixed(0), fixed(1)) = ?"]);
    assert!(got.contains("same kind of unit"), "{got}");
}
