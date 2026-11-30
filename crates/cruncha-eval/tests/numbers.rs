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
            // Hurmet read sin(a)·b; the call needs its parentheses too (ADR-0042 §1).
            ("x = sin a b = ?", "x = sin(a) × b = ?"),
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
            ("sqrt(4)", "2"),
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

/// ADR-0042 §1: a function call needs parentheses, straight after the function's name. One
/// case per row of the ADR's table; values worked by hand.
#[test]
fn function_calls_need_parentheses() {
    let doc = [
        "t = 0.5",
        "a = 6",
        "b = 2",
        "function f(x)\n  return 2 × x\nend",
        "function g()\n  return 7\nend",
    ];
    // Built-in calls without parentheses: an error that names the call to write, with the
    // calc written out around what Hurmet took as the argument.
    errors(
        &doc,
        &[
            ("x = sin t = ?", "A function call needs parentheses: write sin(t). The calc with its operators: x = sin(t) = ?"),
            ("x = cos θ = ?", "write cos(θ)"),
            ("x = sin 2 t = ?", "x = sin(2) × t = ?"),
            ("x = sin t b = ?", "x = sin(t) × b = ?"),
            ("x = sin t^2 = ?", "write sin(t^2)"),
            ("x = sin a + b = ?", "x = sin(a) + b = ?"),
            ("x = sqrt 2 = ?", "write sqrt(2)"),
            ("x = log10 a = ?", "write log10(a)"),
            ("x = ln b = ?", "write ln(b)"),
            ("x = sin^2 t = ?", "write sin^2(t)"),
            ("x = sin²t = ?", "write sin²(t)"),
            ("x = sin^-1 t = ?", "write sin^-1(t)"),
            ("x = sin sin t = ?", "x = sin(sin(t)) = ?"),
            ("x = 2 × sin t = ?", "x = 2 × sin(t) = ?"),
            ("x = sin t/2 = ?", "x = sin(t)/2 = ?"),
            ("x = sin 30° = ?", "x = sin(30°) = ?"),
            ("x = sin |t| = ?", "x = sin(|t|) = ?"),
            ("@test sin t < 1", "@test sin(t) < 1"),
            // A space before the parenthesis: the parenthesis goes straight after the name.
            ("x = sin (t) = ?", "its parenthesis right after the name: write sin(t)"),
            ("x = sqrt (4) = ?", "write sqrt(4)"),
            // Built-ins Hurmet never called without parentheses (it read a value named exp).
            ("x = exp t = ?", "write exp(t) to call exp, or exp × t to multiply a value named exp"),
            ("x = abs a = ?", "write abs(a)"),
            ("x = max (a, b) = ?", "write max(…)"),
            // A function's name alone is not a value.
            ("x = sin = ?", "sin is a function: call it with its argument in parentheses, sin(…)"),
            // A user function: the parser can't tell it from a value, and Hurmet multiplied.
            ("x = f b = ?", "no implied multiplication: write f × b"),
            ("x = f (b) = ?", "no implied multiplication"),
        ],
    );
    // In a function's body as well.
    let body = last(&["function q(x)\n  return sin x\nend"]);
    assert!(body.contains("A function call needs parentheses: write sin(x)"), "{body}");
    check(
        &doc,
        &[
            // sin 0.5 = 0.479425538604203…
            ("sin(t)", "0.479425538604203"),
            ("-sin(t)", "-0.479425538604203"),
            // sin² 0.5 = (1 − cos 1)/2 = 0.22984884706593…, written either way.
            ("sin^2(t)", "0.22984884706593"),
            ("sin²(t)", "0.22984884706593"),
            ("sin(t)^2", "0.22984884706593"),
            // sin⁻¹ 0.5 = π/6.
            ("sin^-1(t)", "0.523598775598299"),
            ("asin(t)", "0.523598775598299"),
            ("sqrt(4)", "2"),
            // The radical sign is an operator, as − is: its bar shows what it covers.
            ("√4", "2"),
            ("√(a + b)", "2.82842712474619"),
            ("log10(100)", "2"),
            ("ln(b)", "0.693147180559945"),
            ("abs(-3)", "3"),
            ("|a - 8|", "2"),
            ("-a", "-6"),
            ("5!", "120"),
            ("∑_(i=1)^3 i", "6"),
            ("f(b)", "4"),
            ("g()", "7"),
            ("max(a, b)", "6"),
            ("sin(t) × 2", "0.958851077208406"),
        ],
    );
    // A built-in's name not followed by `(` is a name, as before: `max = 3` is a value.
    assert_eq!(result(&["max = 3", "y = max × 2 = ?"]), "6");
    // `log_10` is a name, not log₁₀: write log10(x).
    let got = last(&["y = log_10(100) = ?"]);
    assert!(got.contains("Error."), "{got}");
    // TeX: sin(x) typesets as it did.
    let lo = cruncha_lang::Options::default();
    let tex = cruncha_lang::parse_calc("x = sin(t) = ?", &lo).unwrap().tex;
    assert_eq!(tex, "〖x〗 = \\sin\\left(〖t〗 \\right)= 〖?〗");
    // ... and as Hurmet typeset its `sin t`, apart from the parentheses it now shows.
    let old = cruncha_lang::hurmet::with_implied(|| cruncha_lang::parse_calc("x = sin t = ?", &lo)).0.unwrap().tex;
    assert_eq!(old, "〖x〗 = \\sin{〖t〗}= 〖?〗");
}

/// ADR-0042 §1: the rewriter adds the parentheses Hurmet's reading implied, exactly around
/// what it took as the argument, and the value stays (worked by hand with t = 0.5, b = 2).
#[test]
fn rewriter_adds_call_parentheses() {
    for (src, written, want) in [
        ("x = sin t = ?", "x = sin(t) = ?", "0.479425538604203"),
        ("x = sin t b = ?", "x = sin(t) × b = ?", "0.958851077208406"),
        // sin(2)·b = 0.909297426825682 × 2.
        ("x = sin 2 b = ?", "x = sin(2) × b = ?", "1.81859485365136"),
        // sin(0.25) = 0.247403959254523.
        ("x = sin t^2 = ?", "x = sin(t^2) = ?", "0.247403959254523"),
        ("x = sin^2 t = ?", "x = sin^2(t) = ?", "0.22984884706593"),
        ("x = sin (t) = ?", "x = sin(t) = ?", "0.479425538604203"),
        ("x = sqrt 4 = ?", "x = sqrt(4) = ?", "2"),
        // sin(sin 0.5) = sin(0.479425538604203) = 0.461269555033181 (checked in Python).
        ("x = sin sin t = ?", "x = sin(sin(t)) = ?", "0.461269555033181"),
        ("x = ln b/ln 2 = ?", "x = ln(b)/ln(2) = ?", "1"),
    ] {
        let e = cruncha_eval::explicit_products(src, &opts());
        assert_eq!(e.source, written, "{src}");
        assert!(e.left.is_empty(), "{src}: {:?}", e.left);
        assert_eq!(result(&["t = 0.5", "b = 2", &e.source]), want, "{src} → {}", e.source);
    }
    let f = cruncha_eval::explicit_products("function q(x)\n  return sin x\nend", &opts());
    assert_eq!(f.source, "function q(x)\n  return sin(x)\nend");
}
