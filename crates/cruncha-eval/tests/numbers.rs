// SPDX-License-Identifier: GPL-3.0-or-later
//! How a calc is read (ADR-0035): a sign before a number, no implied multiplication, two
//! numbers in a row, a power after a unit and a comma next to a number, and the rewriter that
//! makes old calcs explicit. Every expected value is worked by hand; an error is checked by
//! the advice its message gives.

use cruncha_eval::{Options, UnitAware, Vars, calculate};

fn opts() -> Options {
    Options { unit_aware: UnitAware::Always, ..Options::default() }
}

/// Run `lines` in one document; the result text of the last line.
fn last(lines: &[&str]) -> String {
    let opts = opts();
    let mut vars = Vars::new();
    let mut out = String::new();
    for l in lines {
        out = calculate(l, &mut vars, &opts);
    }
    out
}

/// The result of the last line (after its last " = ").
fn result(lines: &[&str]) -> String {
    last(lines).rsplit(" = ").next().unwrap_or_default().to_string()
}

/// Each `(expression, expected)` as `x = expression = ?` after `setup`.
fn check(setup: &[&str], cases: &[(&str, &str)]) {
    let mut failures = Vec::new();
    for (expr, want) in cases {
        let stmt = format!("x = {expr} = ?");
        let mut lines = setup.to_vec();
        lines.push(&stmt);
        let got = result(&lines);
        if got != *want {
            failures.push(format!("{expr}: got `{got}`, expected `{want}`"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Each `(statement, text the error must contain)` after `setup`.
fn errors(setup: &[&str], cases: &[(&str, &str)]) {
    let mut failures = Vec::new();
    for (stmt, advice) in cases {
        let mut lines = setup.to_vec();
        lines.push(stmt);
        let got = last(&lines);
        if !got.contains("Error.") || !got.contains(advice) {
            failures.push(format!("{stmt}: got `{got}`, expected an error saying `{advice}`"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// §1: a minus sign before a number binds less tightly than a power, as before a name.
#[test]
fn minus_before_a_power() {
    check(
        &["a = 2"],
        &[
            ("-2^2", "-4"),
            ("-a^2", "-4"),
            ("2 × -3^2", "-18"),
            ("10^-2^2", "0.0001"),
            ("10^-a^2", "0.0001"),
            ("2^-a", "0.25"),
            ("-2.5^2", "-6.25"),
            ("-2²", "-4"),
            ("-3!", "-6"),
            ("(-2)^2", "4"),
            ("0 - 2^2", "-4"),
            ("2^-1", "0.5"),
            ("10^-2", "0.01"),
            ("-2 + 3", "1"),
            ("-7 mod 3", "2"),
            ("-6 / 2", "-3"),
        ],
    );
    // A literal assignment's sign is unchanged.
    assert_eq!(result(&["L = -5 m", "y = L = ?? m"]), "-5 m");
}

/// §2: no implied multiplication. Two factors side by side are an error that shows the calc
/// with its operators; with the operator, the value is the hand-worked one.
#[test]
fn no_implied_multiplication() {
    let doc = ["h = 3 m", "d = 0.5 m", "w = 2 'kN/m'", "L = 3 'm'", "a = 6", "b = 2", "c = 3"];
    errors(
        &doc,
        &[
            ("x = w L^2/8 = ?? kN·m", "The calc with its operators: x = w × L^2/8 = ?? kN·m"),
            ("x = 2 h = ?", "write 2 × h"),
            ("x = 2h = ?", "write 2 × h"),
            ("x = 2h/3d = ?", "write 2 × h"),
            ("x = 2 (a + 1) = ?", "x = 2 × (a + 1) = ?"),
            ("x = 2(a + 1) = ?", "x = 2 × (a + 1) = ?"),
            ("x = (a)(b) = ?", "x = (a) × (b) = ?"),
            ("x = (a + b) c = ?", "x = (a + b) × c = ?"),
            // The suggestion keeps Hurmet's left-to-right reading: (a/b)·c.
            ("x = a/b c = ?", "x = a/b × c = ?"),
            ("x = 3 a b = ?", "x = 3 × a × b = ?"),
            ("x = 2π = ?", "write 2 × π"),
            ("x = 2sin(0) = ?", "no implied multiplication"),
            ("x = sin a b = ?", "x = sin a × b = ?"),
            ("x = sqrt 4 a = ?", "Error."),
            ("x = [a b] = ?", "no implied multiplication"),
            ("x = L 'mm' = ?", "write L × 1 'mm'"),
            ("@test a b > 1", "@test a × b > 1"),
        ],
    );
    // In a function, the function is the error.
    let f = last(&["function f(x)\n  return 2 x\nend"]);
    assert!(f.contains("no implied multiplication"), "{f}");
    // A number against a unit name that isn't defined: the unit hint too.
    errors(&[], &[("x = 2h = ?", "quote the unit: 2 'h'"), ("x = 2 kN = ?", "quote the unit: 2 'kN'")]);
    // A keyword after a number.
    errors(&[], &[("x = 2in = ?", "quote the unit (2 'in')")]);
    check(
        &doc,
        &[
            ("2 × h", "6 m"),
            ("2 × h/(3 × d)", "4"),
            ("2 × h/3 × d", "1 m²"),
            ("a/b × c", "9"),
            ("a/(b × c)", "1"),
            ("2 · h", "6 m"),
            ("2 * h", "6 m"),
            ("2 × π", "6.28318530717959"),
            ("2 'h'", "7,200 s"),
            ("(a + b) 'mm'", "0.008 m"),
            ("30°", "0.523598775598299"),
            ("sin(0)", "0"),
            ("sin 0", "0"),
            ("sqrt 4", "2"),
            ("5!", "120"),
            ("∑_(i=1)^3 2 × i", "12"),
            ("∑_(i=1)^(3) 2 × i", "12"),
        ],
    );
    assert_eq!(result(&doc.iter().copied().chain(["x = w × L^2/8 = ?? kN·m"]).collect::<Vec<_>>()), "2.25 kN·m");
    assert_eq!(result(&["x = 3 'kN'/2 'm' = ?? kN/m"]), "1.5 kN/m");
    // A literal assignment is a quantity, whatever the document defines.
    assert_eq!(result(&["h = 3 m", "t = 2 h", "y = t = ?? min"]), "120 min");
    assert_eq!(result(&["m = 5 kg", "L = 2m", "y = L = ?? cm"]), "200 cm");
    // A calc with an operator reads the name: the graph sees it.
    let stmt = cruncha_eval::prepare("x = 2 × h/(3 × d) = ?", &opts()).unwrap();
    assert_eq!(stmt.reads, ["h", "d"]);
}

/// §8: the rewriter keeps Hurmet's value: `a/b c` was (a/b)·c = 9 with a = 6, b = 2, c = 3.
#[test]
fn rewriter_keeps_the_old_value() {
    for (src, want) in [
        ("x = a/b c = ?", "9"),
        ("x = 8/2(2 + 2) = ?", "16"),
        ("x = 1/2 a = ?", "3"),
        ("x = 2 × 3 1/2 = ?", "7"),
        ("x = c (a + b) = ?", "24"),
    ] {
        let e = cruncha_eval::explicit_products(src, &opts());
        assert!(e.changed() && e.left.is_empty(), "{src}: {e:?}");
        let got = result(&["a = 6", "b = 2", "c = 3", &e.source]);
        assert_eq!(got, want, "{src} → {}", e.source);
    }
    // What Hurmet read wrongly is left for the error.
    for src in ["x = 2h = ?", "x = 12 500 = ?", "x = 12 500/2 = ?"] {
        assert!(!cruncha_eval::explicit_products(src, &opts()).changed(), "{src}");
    }
    // Between two vectors × is the cross product; with the values at hand the rewriter
    // writes * (Hurmet's product: here the outer product), so the value stays.
    let mut vars = Vars::new();
    for l in ["u = [1; 2; 3]", "v = [1, 1, 1]"] {
        calculate(l, &mut vars, &opts());
    }
    let e = cruncha_eval::explicit_products_checked("x = u v = ?", &vars, &opts());
    assert_eq!(e.source, "x = u * v = ?");
    assert_eq!(result(&["u = [1; 2; 3]", "v = [1, 1, 1]", &e.source]), "(1, 1, 1; 2, 2, 2; 3, 3, 3)");
}

/// §3: two numbers in a row are an error, never a product or a sum; mixed fractions too.
#[test]
fn two_numbers_in_a_row() {
    errors(
        &[],
        &[
            ("x = 12 500 × 2 = ?", "write 12500"),
            ("x = 3 000 = ?", "write 3000"),
            ("x = 1 000 000 = ?", "write 1000"),
            ("x = 1 234.5 = ?", "write 1234.5"),
            ("x = 2 5 = ?", "write 25"),
            ("x = 1’234.56 = ?", "write 1234.56"),
            ("x = 2 × 1’000 = ?", "write 1000"),
            ("x = 3 1/2 = ?", "write 3 + 1/2 for 3.5, or 3 × 1/2 for the product 1.5"),
            ("x = 5 15/16 = ?", "write 5 + 15/16 for 5.9375"),
            ("x = -3 1/2 = ?", "write -(3 + 1/2) for -3.5"),
            ("x = 12 500/2 = ?", "12500/2"),
            ("x = 3 000/7 = ?", "3000/7"),
            // Literal assignments say the same.
            ("F = 12 500 N", "write 12500"),
            ("d = 5 15/16 in", "write 5 + 15/16 for 5.9375"),
            ("F = 1’234 N", "write 1234"),
            ("x = [1 2] = ?", "Two numbers in a row"),
        ],
    );
    check(
        &["a = 4"],
        &[("3 + 1/2", "3.5"), ("3 × 1/2", "1.5"), ("5 + 15/16", "5.9375"), ("2 × (3)", "6"), ("2 × a", "8")],
    );
    assert_eq!(result(&["L = 3.5 in", "y = L = ?? in"]), "3.5 in");
    assert_eq!(result(&["α = 12e-6 1/°C", "y = α = ?? 1/K"]), "0.000012 1/K");
}

/// §4: a power after a quoted unit is an error.
#[test]
fn power_after_a_unit() {
    errors(
        &[],
        &[
            ("x = 3 'm'^2 = ?", "write (3 'm')^2"),
            ("x = 3 'm'² = ?", "or 3 'm^2'"),
            ("x = 10 'm'/2 's'^2 = ?", "write (2 's')^2"),
        ],
    );
    check(
        &[],
        &[
            ("(3 'm')^2", "9 m²"),
            ("3 'm^2'", "3 m²"),
            ("3 'm²' × 2", "6 m²"),
            ("10 'm'/(2 's')^2", "2.5 m·s⁻²"),
        ],
    );
}

/// §5: a comma between digits outside brackets is an error; a list keeps its comma.
#[test]
fn comma_between_digits() {
    errors(
        &[],
        &[
            ("x = 1,5 = ?", "with a dot for the decimal point"),
            ("x = 1.234,5 = ?", "with a dot for the decimal point"),
            ("x = 12,34,567.89 = ?", "with a dot for the decimal point"),
            ("z = 1,5", "with a dot for the decimal point"),
        ],
    );
    check(&[], &[("sum([1, 5])", "6"), ("max(1,5)", "5")]);
    assert_eq!(result(&["q, r = 1, 2 = ?", "y = r = ?"]), "2");
}

/// §6: `atan2` takes x first.
#[test]
fn atan2_is_x_first() {
    check(&[], &[("atan2(1, 0)", "0"), ("atan2(0, 1)", "1.5707963267949")]);
}

/// §7: a parameter or local keeps the unit it was stated in, so rounding inside a function
/// works in that unit as at the top level (left by ADR-0032 package 3).
#[test]
fn stated_unit_in_functions() {
    let r = "function r(x)\n  return round(x)\nend";
    let c = "function c(x)\n  y = x / 2\n  return ceil(y)\nend";
    let f = "function f(x)\n  return roundn(x, \"f0\")\nend";
    assert_eq!(result(&[r, "y = r(5.3 'in') = ?? in"]), "5 in");
    assert_eq!(result(&[r, "L = 250 cm", "y = r(L) = ?? cm"]), "250 cm");
    // 4.2 ft / 2 = 2.1 ft; ceil in feet is 3 ft.
    assert_eq!(result(&[c, "y = c(4.2 'ft') = ?? ft"]), "3 ft");
    // 2.54 cm rounds to 3 cm in its own unit.
    assert_eq!(result(&[f, "y = f(2.54 'cm') = ?? cm"]), "3 cm");
    // A product of quantities has no single unit, inside a function as outside.
    let p = "function p(a, b)\n  return round(a × b)\nend";
    let got = last(&[p, "y = p(2 'm', 3 'm') = ?? m^2"]);
    assert!(got.contains("no single unit"), "{got}");
}
