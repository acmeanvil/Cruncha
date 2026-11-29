// SPDX-License-Identifier: GPL-3.0-or-later
//! How number literals are read (ADR-0035): a sign, a name, a second number, a power after a
//! unit and a comma next to a number. Every expected value is worked by hand; an error is
//! checked by the advice its message gives.

use cruncha_eval::{Options, UnitAware, Vars, calculate};

/// Run `lines` in one document; the result text of the last line (after its last " = ").
fn last(lines: &[&str]) -> String {
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    let mut vars = Vars::new();
    let mut out = String::new();
    for l in lines {
        out = calculate(l, &mut vars, &opts);
    }
    out
}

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

/// §2: a number written against a name multiplies it, exactly as with a space.
#[test]
fn number_against_a_name() {
    let doc = ["h = 3 m", "d = 0.5 m", "m = 5 kg", "a = 4"];
    check(
        &doc,
        &[
            ("2h", "6 m"),
            ("2 h", "6 m"),
            ("2m", "10 kg"),
            ("2 m", "10 kg"),
            ("3d", "1.5 m"),
            ("0.5h", "1.5 m"),
            // Implicit multiplication has the precedence of × and /, left to right: 2·(h/3)·d.
            ("2h/3d", "1 m²"),
            ("2h/(3d)", "4"),
            ("2a", "8"),
            ("2a^2", "32"),
            ("1/2a", "2"),
            ("2 'h'", "7,200 s"),
            ("2π", "6.28318530717959"),
            ("2sin(0)", "0"),
            ("30°", "0.523598775598299"),
        ],
    );
    // The name is a read: a calc that writes `2h` depends on h.
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    let stmt = cruncha_eval::prepare("x = 2h/3d = ?", &opts).unwrap();
    assert_eq!(stmt.reads, ["h", "d"]);
    // Not defined: an error saying to quote the unit, never two hours.
    errors(
        &[],
        &[
            ("x = 2h = ?", "quote it: 'h'"),
            ("x = 2m = ?", "quote it: 'm'"),
            ("x = 3d = ?", "quote it: 'd'"),
            ("x = 2 h = ?", "quote it: 'h'"),
            ("x = 2in = ?", "quote the unit (2 'in')"),
        ],
    );
    // A name that isn't a unit gets the plain message.
    let q = last(&["x = 3q = ?"]);
    assert!(q.contains("not found") && !q.contains("quote"), "{q}");
    // A literal assignment keeps its unit, whatever the document defines.
    assert_eq!(result(&["h = 3 m", "t = 2 h", "y = t = ?? min"]), "120 min");
    assert_eq!(result(&["m = 5 kg", "L = 2m", "y = L = ?? cm"]), "200 cm");
}

/// §3: two numbers in a row are an error, never a product; a mixed fraction is one number.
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
            ("x = 12 500/2 = ?", "write 12500/2"),
            ("x = 3 000/7 = ?", "write 3000/7"),
            ("x = 1 3/2 = ?", "write 13/2"),
            // Literal assignments say the same.
            ("F = 12 500 N", "write 12500"),
            ("F = 12 500/2 N", "write 12500/2"),
            ("F = 1’234 N", "write 1234"),
        ],
    );
    check(
        &["a = 4"],
        &[
            ("3 1/2", "3.5"),
            ("5 15/16", "5.9375"),
            ("2 (3)", "6"),
            ("2 a", "8"),
            ("∑_(i=1)^3 2 i", "12"),
        ],
    );
    assert_eq!(result(&["L = 3 1/2 in", "y = L = ?? in"]), "3.5 in");
    assert_eq!(result(&["α = 12e-6 1/°C", "y = α = ?? 1/K"]), "0.000012 1/K");
}

/// §4: a power after a quoted unit is an error; what is typeset is what is computed.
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
    // A multiple assignment, with a space after the comma, is unchanged.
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
    // 2.54 cm rounds to 3 cm in its own unit (1.18110236220472 in).
    assert_eq!(result(&[f, "y = f(2.54 'cm') = ?? cm"]), "3 cm");
    // A product of quantities has no single unit, inside a function as outside.
    let p = "function p(a, b)\n  return round(a b)\nend";
    let got = last(&[p, "y = p(2 'm', 3 'm') = ?? m^2"]);
    assert!(got.contains("no single unit"), "{got}");
}
