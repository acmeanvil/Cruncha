// SPDX-License-Identifier: GPL-3.0-or-later
//! One-line function definitions and a sum's own index (ADR-0047 §2, §3). Every expected
//! value is worked by hand.

use cruncha_eval::{Options, UnitAware, Vars, calculate, prepare};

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

fn reads(src: &str) -> Vec<String> {
    let mut r = prepare(src, &opts()).unwrap().reads;
    r.sort();
    r.dedup();
    r
}

#[test]
fn a_one_line_definition_is_a_function() {
    // f(x) = 3x² at 2: 12.
    assert_eq!(result(&["f(x) = 3 × x^2", "y = f(2) = ?"]), "12");
    // Two parameters, with units: M(w, L) = w L²/8 = 2 kN/m × 9 m² / 8 = 2.25 kN·m.
    assert_eq!(result(&["M(w, L) = w × L^2 / 8", "y = M(2 'kN/m', 3 'm') = ?? kN·m"]), "2.25 kN·m");
    // It defines the function's name and reads nothing; it is shown as written.
    let st = prepare("f(x) = 3 × x^2", &opts()).unwrap();
    assert_eq!((st.defines.clone(), st.reads.clone()), (vec!["f".to_string()], vec![]));
    let o = cruncha_eval::evaluate(&st, &Vars::new(), &opts());
    assert_eq!(o.error, None);
    assert!(o.tex.contains("f") && o.tex.contains("x^{2}"), "{}", o.tex);
    // A one-line definition calls another function, as a block does.
    assert_eq!(result(&["f(x) = 3 × x^2", "g(x) = f(x) + 1", "y = g(2) = ?"]), "13");
    // Integrals and derivatives work on it: ∫₀² 3x² dx = 8, d/dx 3x² at 2 = 12.
    assert_eq!(result(&["f(x) = 3 × x^2", "y = integral(f(x), x, 0, 2) = ?"]), "8");
    assert_eq!(result(&["f(x) = 3 × x^2", "y = derivative(f(x), x, 2) = ?"]), "12");
}

#[test]
fn what_is_not_a_one_line_definition_reads_as_before() {
    // A subscript in parentheses is a name, not parameters.
    assert_eq!(result(&["S_(u,r) = 106 'kpsi'", "y = S_(u,r) = ?? kpsi"]), "106 kpsi");
    let st = prepare("S_(u,r) = 106 'kpsi'", &opts()).unwrap();
    assert_eq!(st.defines, ["S_(u,r)"]);
    // A call whose result is shown is not a definition.
    assert_eq!(result(&["f(x) = 3 × x^2", "f(2) = ?"]), "12");
    // Nor is one whose selector comes straight after the `=`, in any form.
    for shown in ["f(2) = @", "f(2) = ??", "f(2) = !!", "f(2) = %", "f(2) = $??"] {
        assert!(prepare(shown, &opts()).unwrap().defines.is_empty(), "{shown}");
    }
    // A comparison is not a definition.
    assert!(prepare("f(x) == 2", &opts()).unwrap().defines.is_empty());
}

#[test]
fn a_sums_index_is_its_own() {
    // ∑ᵢ₌₁³ i = 6, and the index is not something the calc reads.
    assert!(reads("y = ∑_(i=1)^3 i = ?").is_empty());
    assert_eq!(reads("y = ∑_(i=1)^3 w × i = ?"), ["w"]);
    // A document i doesn't change the sum, and isn't a dependency of it.
    assert_eq!(result(&["i = 10", "y = ∑_(i=1)^3 i = ?"]), "6");
    // A name read before the sum still is: here the document's i.
    assert_eq!(reads("y = i + ∑_(j=1)^3 j = ?"), ["i"]);
    // Two sums.
    assert!(reads("y = ∑_(i=1)^3 i + ∑_(k=1)^2 k = ?").is_empty());
    assert_eq!(result(&["y = ∑_(i=1)^3 i + ∑_(k=1)^2 k = ?"]), "9");
}

/// ADR-0047 item 5: a sum adds its terms as `+` does, with units. Hurmet evaluated the body
/// without them: `∑_(i=1)^3 w × i` with w = 2 kN/m gave a bare 12.
#[test]
fn a_sum_keeps_units() {
    // ∑ᵢ₌₁³ 2 kN/m × i = 2 × 6 = 12 kN/m.
    assert_eq!(result(&["w = 2 'kN/m'", "y = ∑_(i=1)^3 w × i = ?? kN/m"]), "12 kN/m");
    // ∑ᵢ₌₁³ 2 kN × i = 12 kN, and in other units 12 kN = 2.69774 kip (12000 / 4448.2216152605).
    assert_eq!(result(&["y = ∑_(i=1)^3 2 'kN' × i = ?? kN"]), "12 kN");
    assert!(result(&["y = ∑_(i=1)^3 2 'kN' × i = ?? kip"]).starts_with("2.6977"));
    // Plain numbers as before, an empty sum is 0, and a mixed sum is refused.
    assert_eq!(result(&["y = ∑_(i=1)^4 i^2 = ?"]), "30");
    assert_eq!(result(&["y = ∑_(i=3)^2 i = ?"]), "0");
    assert!(result(&["y = ∑_(i=1)^2 {1 'm' if i == 1; 1 's'} = ?"]).starts_with("Error"));
    // Temperatures on an offset scale can't be summed, as they can't be added.
    assert!(result(&["T = 20 '°C'", "y = ∑_(i=1)^2 T = ?? °C"]).starts_with("Error"));
}
