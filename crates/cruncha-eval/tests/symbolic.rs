// SPDX-License-Identifier: GPL-3.0-or-later
//! The calc side of symbolic results (ADR-0046 §2, ADR-0047 §1): the tree a `symbolic(…)`
//! asks the worker for, the calc source an answer is written back as, and the numeric check.
//! No Python here: answers are written as SymPy would give them.

use cruncha_eval::symbolic::{request, source, span, verify};
use cruncha_eval::{Options, UnitAware, Vars, calculate};
use serde_json::json;

fn opts() -> Options {
    Options { unit_aware: UnitAware::Always, ..Options::default() }
}

fn doc(lines: &[&str]) -> Vars {
    let mut vars = Vars::new();
    for l in lines {
        calculate(l, &mut vars, &opts());
    }
    vars
}

#[test]
fn the_call_is_found_in_the_source() {
    let s = "V(x, w) = symbolic(derivative(M(x, w), x))";
    let (call, inner) = span(s).unwrap();
    assert_eq!(&s[call], "symbolic(derivative(M(x, w), x))");
    assert_eq!(&s[inner], "derivative(M(x, w), x)");
    // A quoted ')' doesn't end it; a name that merely ends in "symbolic" isn't it.
    let s = "A = symbolic(simplify(a + 0 'm)')) = ?";
    assert_eq!(&s[span(s).unwrap().1], "simplify(a + 0 'm)')");
    assert!(span("x = nonsymbolic(2)").is_none());
}

#[test]
fn the_request_is_a_tree_with_functions_inlined_and_quantities_as_symbols() {
    let vars = doc(&["M(x, w) = w × x^2 / 2"]);
    let r = request("derivative(M(x, w), x)", &vars, &opts()).unwrap();
    let x = json!({"s": "x"});
    let w = json!({"s": "w"});
    assert_eq!(
        r.tree,
        json!({"f": "derivative", "a": [{"f": "/", "a": [{"f": "*", "a": [w, {"f": "^", "a": [x, {"n": "2"}]}]}, {"n": "2"}]}, x]})
    );
    // A function called with other arguments: its parameters take them.
    let r = request("derivative(M(t, 3), t)", &vars, &opts()).unwrap();
    assert_eq!(r.tree["a"][0]["a"][0]["a"][0], json!({"n": "3"}));
    // A quantity travels as a symbol and comes back as written.
    let r = request("integral(2 'kN/m' × x, x, 0, L)", &Vars::new(), &opts()).unwrap();
    assert_eq!(r.quantities.len(), 1);
    assert_eq!(r.quantities[0].1, "(2 'kN/m')");
    let q = r.quantities[0].0.clone();
    let answer = json!({"f": "*", "a": [{"n": "1/2"}, {"s": q}, {"f": "^", "a": [{"s": "L"}, {"n": "2"}]}]});
    assert_eq!(source(&answer, &r).unwrap(), "(2 'kN/m') × L^2 / 2");
    // π, e, sin and a sum.
    let r = request("simplify(sin(π × x) + e)", &Vars::new(), &opts()).unwrap();
    assert_eq!(r.tree["a"][0]["f"], "+");
    assert_eq!(r.tree["a"][0]["a"][1], json!({"c": "e"}));
}

#[test]
fn what_symbolic_cannot_take_says_why() {
    let vars = doc(&["function g(x)\n  y = 2 × x\n  return y\nend"]);
    let e = |s: &str| request(s, &vars, &opts()).unwrap_err();
    assert!(e("derivative(g(x), x)").contains("more than one return"), "{}", e("derivative(g(x), x)"));
    assert!(e("derivative(h(x), x)").contains("isn't a function the document defines"));
    assert!(e("w × 2").contains("symbolic(…) takes an operation"));
    assert!(e("derivative(max(x, 2), x)").contains("max can't be used"));
}

#[test]
fn answers_are_written_as_calcs() {
    let r = request("simplify(x)", &Vars::new(), &opts()).unwrap();
    let w = |t: serde_json::Value| source(&t, &r).unwrap();
    let (x, y) = (json!({"s": "x"}), json!({"s": "y"}));
    assert_eq!(w(json!({"f": "+", "a": [x, {"n": "1"}]})), "x + 1");
    assert_eq!(w(json!({"f": "+", "a": [x, {"n": "-1"}]})), "x - 1");
    assert_eq!(w(json!({"f": "+", "a": [{"f": "^", "a": [x, {"n": "2"}]}, {"f": "*", "a": [{"n": "-3"}, x]}, {"n": "2"}]})), "x^2 - 3 × x + 2");
    assert_eq!(w(json!({"f": "*", "a": [{"n": "3"}, {"f": "^", "a": [x, {"n": "2"}]}]})), "3 × x^2");
    assert_eq!(w(json!({"f": "*", "a": [x, {"f": "^", "a": [y, {"n": "-1"}]}]})), "x / y");
    assert_eq!(w(json!({"f": "*", "a": [{"n": "-1"}, x]})), "-x");
    assert_eq!(w(json!({"f": "*", "a": [{"f": "+", "a": [x, {"n": "1"}]}, {"f": "+", "a": [x, {"n": "-1"}]}]})), "(x + 1) × (x - 1)");
    assert_eq!(w(json!({"f": "^", "a": [{"f": "+", "a": [x, {"n": "1"}]}, {"n": "1/3"}]})), "(x + 1)^(1 / 3)");
    assert_eq!(w(json!({"f": "sqrt", "a": [x]})), "sqrt(x)");
    assert_eq!(w(json!({"f": "list", "a": [{"n": "-2"}, {"n": "2"}]})), "[-2; 2]");
    assert_eq!(w(json!({"c": "pi"})), "π");
}

#[test]
fn an_answer_is_checked_numerically() {
    let vars = doc(&["M(x, w) = w × x^2 / 2", "b = 2 'm'", "h = 3 'm'"]);
    let check = |inner: &str, answer: &str| {
        let r = request(inner, &vars, &opts()).unwrap();
        verify(&r, inner, answer, &vars)
    };
    // Right answers agree at every sample.
    assert_eq!(check("derivative(M(x, w), x)", "w × x"), None);
    assert_eq!(check("integral(cos(x), x)", "sin(x)"), None);
    assert_eq!(check("integral(b × y, y, 0, h)", "b × h^2 / 2"), None);
    // A limit with a unit (the owner's case, 2026-12-04): checked with units, not given up on.
    assert_eq!(check("integral(b × y, y, 0 'm', h)", "b × h^2 / 2"), None);
    assert!(check("integral(b × y, y, 0 'm', h)", "b × h^2").unwrap().contains("doesn't match"));
    assert_eq!(check("factor(x^2 - 1)", "(x + 1) × (x - 1)"), None);
    assert_eq!(check("solve(x^2 - 4 == 0, x)", "[-2; 2]"), None);
    // A wrong one is caught, and says where.
    let w = check("derivative(M(x, w), x)", "2 × w × x").unwrap();
    assert!(w.contains("doesn't match a numeric check"), "{w}");
    let w = check("solve(x^2 - 4 == 0, x)", "[-2; 3]").unwrap();
    assert!(w.contains("doesn't satisfy"), "{w}");
    // A limit isn't checked, and says so.
    assert!(check("limit(sin(x) / x, x, 0)", "1").unwrap().contains("isn't checked"));
}

#[test]
fn outside_symbolic_the_operations_say_where_they_belong() {
    let o = opts();
    let mut vars = Vars::new();
    assert!(calculate("y = simplify(2) = ?", &mut vars, &o).contains("works only inside symbolic(…)"));
    assert!(calculate("y = symbolic(simplify(2)) = ?", &mut vars, &o).contains("needs Python set up"));
    assert!(calculate("y = derivative(x^2, x) = ?", &mut vars, &o).contains("symbolic(derivative"));
    // The bound variable of a symbolic derivative isn't something the calc reads.
    let st = cruncha_eval::prepare("V(x, w) = symbolic(derivative(M(x, w), x))", &o).unwrap();
    assert_eq!(st.defines, ["V"]);
}
