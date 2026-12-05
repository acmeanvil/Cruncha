// SPDX-License-Identifier: GPL-3.0-or-later

//! Symbolic results (ADR-0046 §2, ADR-0047 §1): the calc side of `symbolic(…)`.
//!
//! - [`request`]: the expression inside `symbolic(…)`, from the parser's RPN, as the tree the
//!   Python worker builds SymPy's expression from (allowlisted nodes; SymPy never parses text).
//!   User functions defined by one `return` are inlined, so `derivative(M(x, w), x)` sees
//!   `M`'s body. A quantity written with a unit (`2 'kN'`) travels as a symbol and comes back
//!   as it was written: units never go into SymPy.
//! - [`source`]: SymPy's answer, a tree, as calc source the engine evaluates like any calc.
//! - [`span`]: where `symbolic(…)` is in a calc's source.
//!
//! The engine (the app) asks the worker, stores the answer with the document's results, and
//! checks it numerically ([`checks`]).

use std::collections::HashMap;

use serde_json::{Value as Json, json};

use crate::value::{V, Value};

/// What a symbolic answer may be asked for. The names a calc writes inside `symbolic(…)`.
pub const OPERATIONS: &[&str] = &["derivative", "integral", "simplify", "expand", "factor", "limit", "series", "substitute", "solve"];

/// The prefix of the symbols that stand for quantities (a private-use character, so no
/// document name can be one).
const QUANTITY: char = '\u{E100}';

/// The expression inside `symbolic(…)` as a tree, with the source text of each quantity it
/// stands in for.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub tree: Json,
    /// Quantity symbols' names, and the source each one is written back as (`(2 'kN')`).
    pub quantities: Vec<(String, String)>,
}

/// Where `symbolic(…)` is in `source`: the byte range of the whole call and of its argument.
/// Quotes are skipped; one call per calc.
pub fn span(source: &str) -> Option<(std::ops::Range<usize>, std::ops::Range<usize>)> {
    let mut quote: Option<char> = None;
    let bytes: Vec<(usize, char)> = source.char_indices().collect();
    let mut i = 0;
    while i < bytes.len() {
        let (at, c) = bytes[i];
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if matches!(c, '\'' | '"' | '`') {
            quote = Some(c);
            i += 1;
            continue;
        }
        let rest = &source[at..];
        let before = source[..at].chars().next_back();
        if rest.starts_with("symbolic(") && !before.is_some_and(|b| b.is_alphanumeric() || b == '_') {
            let open = at + "symbolic(".len();
            let mut depth = 1;
            let mut q: Option<char> = None;
            for (j, ch) in source[open..].char_indices() {
                if let Some(qq) = q {
                    if ch == qq {
                        q = None;
                    }
                    continue;
                }
                match ch {
                    '\'' | '"' | '`' => q = Some(ch),
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some((at..open + j + 1, open..open + j));
                        }
                    }
                    _ => {}
                }
            }
            return None;
        }
        i += 1;
    }
    None
}

enum Item {
    Tree(Json),
    /// A calculus call's quoted body (RPN).
    Body(String),
    /// A quoted name: a calculus call's variable.
    Name(String),
}

fn binary(op: &str) -> Option<&'static str> {
    Some(match op {
        "+" => "+",
        "-" => "-",
        "×" | "·" | "*" | "∗" | "⌧" => "*",
        "/" | "÷" => "/",
        "^" => "^",
        "==" | "=" => "==",
        _ => return None,
    })
}

fn unary(f: &str) -> Option<&'static str> {
    Some(match f {
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "sec" => "sec",
        "csc" => "csc",
        "cot" => "cot",
        "asin" => "asin",
        "acos" => "acos",
        "atan" => "atan",
        "sinh" => "sinh",
        "cosh" => "cosh",
        "tanh" => "tanh",
        "asinh" => "asinh",
        "acosh" => "acosh",
        "atanh" => "atanh",
        "exp" => "exp",
        "ln" | "log" => "ln",
        "log10" => "log10",
        "log2" => "log2",
        "sqrt" | "√" => "sqrt",
        "abs" => "abs",
        _ => return None,
    })
}

struct Builder<'v> {
    vars: &'v crate::Vars,
    quantities: Vec<(String, String)>,
    /// User functions being inlined, to refuse a cycle.
    inlining: Vec<String>,
}

impl Builder<'_> {
    fn tree(&mut self, rpn: &str, env: &HashMap<String, Json>) -> Result<Json, String> {
        let tokens: Vec<&str> = rpn.split('\u{a0}').filter(|t| !t.is_empty()).collect();
        let mut stack: Vec<Item> = Vec::new();
        let pop = |stack: &mut Vec<Item>| stack.pop().ok_or_else(|| "a malformed expression".to_string());
        let tree_of = |item: Item| match item {
            Item::Tree(t) => Ok(t),
            Item::Name(n) => Ok(json!({"s": n})),
            Item::Body(_) => Err("a malformed expression".to_string()),
        };
        let mut i = 0;
        while i < tokens.len() {
            let t = tokens[i];
            let first = t.chars().next().unwrap_or(' ');
            if let Some(r) = t.strip_prefix('®') {
                let (p, q) = r.split_once('/').unwrap_or((r, "1"));
                stack.push(Item::Tree(json!({"n": if q == "1" { p.to_string() } else { format!("{p}/{q}") }})));
            } else if let Some(name) = t.strip_prefix('¿') {
                let node = if let Some(bound) = env.get(name) {
                    bound.clone()
                } else if name == "e" && self.vars.get("e").is_none() {
                    json!({"c": "e"})
                } else if name == "j" && self.vars.get("j").is_none() {
                    json!({"c": "j"})
                } else {
                    json!({"s": name})
                };
                stack.push(Item::Tree(node));
            } else if t == "π" || t == "pi" {
                stack.push(Item::Tree(json!({"c": "pi"})));
            } else if first == '"' {
                let inner = t.trim_matches('"');
                match inner.strip_prefix(cruncha_lang::hurmet::BODY_MARK) {
                    Some(body) => stack.push(Item::Body(cruncha_lang::hurmet::unquote_body(body))),
                    None => stack.push(Item::Name(inner.to_string())),
                }
            } else if t == "applyUnit" {
                let unit = tokens.get(i + 1).copied().ok_or("a malformed expression")?;
                i += 1;
                let n = match pop(&mut stack)? {
                    Item::Tree(t) if t.get("n").is_some() => t["n"].as_str().unwrap_or("0").to_string(),
                    _ => return Err("a unit goes on a number in symbolic(…): write 2 'kN'".into()),
                };
                // Zero in any unit is zero: SymPy can then drop the term (`− b × 0²/2`).
                if n == "0" {
                    stack.push(Item::Tree(json!({"n": "0"})));
                    i += 1;
                    continue;
                }
                let name = format!("{QUANTITY}q{}", self.quantities.len());
                let shown = n.replace('/', " / ");
                self.quantities.push((name.clone(), format!("({shown} '{unit}')")));
                stack.push(Item::Tree(json!({"s": name})));
            } else if t == "~" {
                let a = tree_of(pop(&mut stack)?)?;
                stack.push(Item::Tree(json!({"f": "neg", "a": [a]})));
            } else if let Some(op) = binary(t) {
                let b = tree_of(pop(&mut stack)?)?;
                let a = tree_of(pop(&mut stack)?)?;
                stack.push(Item::Tree(json!({"f": op, "a": [a, b]})));
            } else if let Some(f) = unary(t) {
                let a = tree_of(pop(&mut stack)?)?;
                stack.push(Item::Tree(json!({"f": f, "a": [a]})));
            } else if OPERATIONS.contains(&t) {
                let n: usize = tokens.get(i + 1).and_then(|n| n.parse().ok()).ok_or("a malformed expression")?;
                i += 1;
                if stack.len() < n {
                    return Err("a malformed expression".into());
                }
                let items = stack.split_off(stack.len() - n);
                let mut args = Vec::with_capacity(n);
                for item in items {
                    args.push(match item {
                        Item::Body(body) => self.tree(&body, env)?,
                        other => tree_of(other)?,
                    });
                }
                stack.push(Item::Tree(json!({"f": t, "a": args})));
            } else if t == "function" {
                let name = tokens.get(i + 1).copied().ok_or("a malformed expression")?;
                let n: usize = tokens.get(i + 2).and_then(|n| n.parse().ok()).ok_or("a malformed expression")?;
                i += 2;
                if stack.len() < n {
                    return Err("a malformed expression".into());
                }
                let items = stack.split_off(stack.len() - n);
                let args: Vec<Json> = items.into_iter().map(tree_of).collect::<Result<_, _>>()?;
                stack.push(Item::Tree(self.inline(name, args)?));
            } else if t == "symbolic" {
                return Err("symbolic(…) can't be inside another symbolic(…)".into());
            } else {
                return Err(format!("{} can't be used in symbolic(…)", t.trim_start_matches('¿')));
            }
            i += 1;
        }
        match (stack.pop(), stack.is_empty()) {
            (Some(item), true) => tree_of(item),
            _ => Err("a malformed expression".into()),
        }
    }

    /// A user function's body with its parameters replaced by `args`: only a function that is
    /// one `return` (a one-line definition, or a block of one statement).
    fn inline(&mut self, name: &str, args: Vec<Json>) -> Result<Json, String> {
        let Some(Value { value: V::Udf(u), .. }) = self.vars.get(name) else {
            return Err(format!("{name} isn't a function the document defines"));
        };
        if self.inlining.iter().any(|n| n == name) {
            return Err(format!("{name} calls itself"));
        }
        let body: Vec<_> = u.statements.iter().filter(|s| s.stype != "end").collect();
        if body.len() != 1 || body[0].stype != "return" {
            return Err(format!("{name} is more than one return, so symbolic(…) can't see into it: define it on one line"));
        }
        if args.len() != u.parameters.len() {
            return Err(format!("{name} takes {} arguments", u.parameters.len()));
        }
        let env: HashMap<String, Json> = u.parameters.iter().map(|p| p.name.clone()).zip(args).collect();
        let rpn = body[0].rpn.clone();
        self.inlining.push(name.to_string());
        let out = self.tree(&rpn, &env);
        self.inlining.pop();
        out
    }
}

/// The tree for the expression inside `symbolic(…)` (its source), with the document's user
/// functions inlined from `vars`.
pub fn request(inner: &str, vars: &crate::Vars, opts: &crate::Options) -> Result<Request, String> {
    let ctx = crate::ctx_for(opts, "h15");
    let lang = crate::literal::lang_opts(&ctx);
    let calc = cruncha_lang::parse_calc(inner.trim(), &lang).map_err(|e| e.to_string())?;
    let mut b = Builder { vars, quantities: Vec::new(), inlining: Vec::new() };
    let tree = b.tree(&calc.rpn, &HashMap::new())?;
    let is_operation = tree.get("f").and_then(Json::as_str).is_some_and(|f| OPERATIONS.contains(&f));
    if !is_operation {
        return Err(format!("symbolic(…) takes an operation: {}", OPERATIONS.join(", ")));
    }
    Ok(Request { tree, quantities: b.quantities })
}

// --- the answer as calc source ----------------------------------------------------------------

/// How tightly an expression binds, for parentheses.
const SUM: u8 = 1;
const PRODUCT: u8 = 2;
const NEGATION: u8 = 3;
const POWER: u8 = 4;
const ATOM: u8 = 5;

/// The calc source for an answer tree, and how tightly it binds.
fn write(t: &Json, q: &HashMap<&str, &str>) -> Result<(String, u8), String> {
    if let Some(n) = t.get("n").and_then(Json::as_str) {
        let (p, d) = n.split_once('/').unwrap_or((n, "1"));
        let neg = p.starts_with('-');
        return Ok(match (d, neg) {
            ("1", false) => (p.to_string(), ATOM),
            ("1", true) => (p.to_string(), NEGATION),
            (_, false) => (format!("{p} / {d}"), PRODUCT),
            (_, true) => (format!("-{} / {d}", &p[1..]), NEGATION),
        });
    }
    if let Some(s) = t.get("s").and_then(Json::as_str) {
        return Ok(match q.get(s) {
            Some(text) => (text.to_string(), ATOM),
            None => (s.to_string(), ATOM),
        });
    }
    if let Some(c) = t.get("c").and_then(Json::as_str) {
        return Ok((
            match c {
                "pi" => "π",
                "e" => "e",
                "j" => "j",
                other => return Err(format!("the constant {other}")),
            }
            .to_string(),
            ATOM,
        ));
    }
    let f = t.get("f").and_then(Json::as_str).ok_or("a malformed answer")?;
    let args: Vec<&Json> = t.get("a").and_then(Json::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    let wrap = |(s, p): (String, u8), need: u8| if p < need { format!("({s})") } else { s };
    match f {
        "+" => {
            let mut out = String::new();
            for (k, a) in args.iter().enumerate() {
                let (neg, positive) = split_sign(a);
                let term = wrap(write(&positive, q)?, if neg { PRODUCT } else { SUM + 1 });
                out.push_str(match (k, neg) {
                    (0, false) => "",
                    (0, true) => "-",
                    (_, false) => " + ",
                    (_, true) => " - ",
                });
                out.push_str(&term);
            }
            Ok((out, SUM))
        }
        "*" => {
            let (neg, positive) = split_sign(t);
            if neg {
                let (s, _) = write(&positive, q)?;
                return Ok((format!("-{}", wrap((s, write(&positive, q)?.1), POWER)), NEGATION));
            }
            let factors: Vec<&Json> = args;
            let mut top: Vec<String> = Vec::new();
            let mut bottom: Vec<String> = Vec::new();
            for a in factors {
                if let Some(n) = a.get("n").and_then(Json::as_str) {
                    let (p, d) = n.split_once('/').unwrap_or((n, "1"));
                    if p != "1" {
                        top.push(p.to_string());
                    }
                    if d != "1" {
                        bottom.push(d.to_string());
                    }
                    continue;
                }
                if let Some(inv) = reciprocal(a) {
                    bottom.push(wrap(write(&inv, q)?, POWER));
                    continue;
                }
                top.push(wrap(write(a, q)?, PRODUCT));
            }
            let num = if top.is_empty() { "1".to_string() } else { top.join(" × ") };
            Ok(match bottom.len() {
                0 => (num, PRODUCT),
                1 => (format!("{num} / {}", bottom[0]), PRODUCT),
                _ => (format!("{num} / ({})", bottom.join(" × ")), PRODUCT),
            })
        }
        "^" => {
            let [base, exp] = args.as_slice() else { return Err("a malformed answer".into()) };
            if let Some(inv) = reciprocal(t) {
                return Ok((format!("1 / {}", wrap(write(&inv, q)?, POWER)), PRODUCT));
            }
            let b = wrap(write(base, q)?, ATOM);
            let e = write(exp, q)?;
            Ok((format!("{b}^{}", wrap(e, ATOM)), POWER))
        }
        "neg" => {
            let [a] = args.as_slice() else { return Err("a malformed answer".into()) };
            Ok((format!("-{}", wrap(write(a, q)?, POWER)), NEGATION))
        }
        "==" => {
            let [a, b] = args.as_slice() else { return Err("a malformed answer".into()) };
            Ok((format!("{} == {}", write(a, q)?.0, write(b, q)?.0), 0))
        }
        "list" => {
            let items: Vec<String> = args.iter().map(|a| write(a, q).map(|w| w.0)).collect::<Result<_, _>>()?;
            if items.len() == 1 {
                return Ok((items[0].clone(), SUM));
            }
            Ok((format!("[{}]", items.join("; ")), ATOM))
        }
        name if unary(name).is_some() => {
            let items: Vec<String> = args.iter().map(|a| write(a, q).map(|w| w.0)).collect::<Result<_, _>>()?;
            Ok((format!("{name}({})", items.join(", ")), ATOM))
        }
        other => Err(format!("the answer has {other}, which a calc can't write")),
    }
}

/// A term's sign and its positive form: -3 → (true, 3); -1 × a → (true, a); -2 × a → (true,
/// 2 × a); neg(a) → (true, a).
fn split_sign(t: &Json) -> (bool, Json) {
    if let Some(n) = t.get("n").and_then(Json::as_str)
        && let Some(p) = n.strip_prefix('-')
    {
        return (true, json!({"n": p}));
    }
    match t.get("f").and_then(Json::as_str) {
        Some("neg") => (true, t["a"][0].clone()),
        Some("*") => {
            let args = t["a"].as_array().cloned().unwrap_or_default();
            if let Some(n) = args.first().and_then(|a| a.get("n")).and_then(Json::as_str)
                && let Some(p) = n.strip_prefix('-')
            {
                let mut rest: Vec<Json> = args[1..].to_vec();
                if p != "1" {
                    rest.insert(0, json!({"n": p}));
                }
                let positive = if rest.len() == 1 { rest.remove(0) } else { json!({"f": "*", "a": rest}) };
                return (true, positive);
            }
            (false, t.clone())
        }
        _ => (false, t.clone()),
    }
}

/// `x^-k` as `x^k` (`x^-1` as `x`), for a denominator; else none.
fn reciprocal(t: &Json) -> Option<Json> {
    if t.get("f").and_then(Json::as_str) != Some("^") {
        return None;
    }
    let base = &t["a"][0];
    let n = t["a"][1].get("n").and_then(Json::as_str)?;
    let p = n.strip_prefix('-')?;
    Some(if p == "1" { base.clone() } else { json!({"f": "^", "a": [base, {"n": p}]}) })
}

/// An answer tree as calc source, its quantity symbols written back as they were.
pub fn source(answer: &Json, req: &Request) -> Result<String, String> {
    let q: HashMap<&str, &str> = req.quantities.iter().map(|(n, s)| (n.as_str(), s.as_str())).collect();
    write(answer, &q).map(|(s, _)| s)
}

/// The variables an answer keeps that the document doesn't define: bound variables and
/// function parameters, which the numeric check gives values.
pub fn free_symbols(t: &Json, out: &mut Vec<String>) {
    if let Some(s) = t.get("s").and_then(Json::as_str) {
        if !s.starts_with(QUANTITY) && !out.iter().any(|o| o == s) {
            out.push(s.to_string());
        }
        return;
    }
    if let Some(a) = t.get("a").and_then(Json::as_array) {
        for x in a {
            free_symbols(x, out);
        }
    }
}

/// The sample values a check gives the variables the document doesn't define (bound
/// variables, function parameters): away from 0, 1 and each other.
const SAMPLES: [f64; 3] = [0.7, 1.3, 2.2];
/// How far apart the two sides of a check may be, relatively.
const AGREE: f64 = 1e-6;

/// Check a symbolic answer numerically (ADR-0046 §2): the operation done numerically by the
/// engine against the answer, at three sets of sample values for the variables the document
/// doesn't define. `Ok(None)`: they agree. `Ok(Some(why))`: a warning for the cell (they
/// differ, or it couldn't be checked: a limit, a series, an expression that doesn't evaluate
/// at the samples). Evaluated with units where both sides can be, else as plain numbers.
pub fn verify(req: &Request, inner: &str, answer: &str, vars: &crate::Vars) -> Option<String> {
    let op = req.tree.get("f").and_then(Json::as_str)?;
    let args = req.tree.get("a").and_then(Json::as_array)?;
    let parts = {
        let open = inner.find('(')?;
        let close = inner.rfind(')')?;
        split_top(&inner[open + 1..close])
    };
    let var = |k: usize| args.get(k).and_then(|a| a.get("s")).and_then(Json::as_str).map(str::to_string);
    // The two sides, as calc expressions.
    let (left, right): (String, String) = match op {
        "derivative" => {
            let x = var(1)?;
            (format!("derivative({}, {x}, {x})", parts.first()?), answer.to_string())
        }
        "integral" if parts.len() == 2 => {
            let x = var(1)?;
            (parts.first()?.clone(), format!("derivative({answer}, {x}, {x})"))
        }
        "integral" => (format!("integral({})", parts.join(", ")), answer.to_string()),
        "simplify" | "expand" | "factor" => (parts.first()?.clone(), answer.to_string()),
        "solve" => return verify_solve(req, &parts, answer, vars),
        "substitute" | "limit" | "series" => return Some(format!("A symbolic {op} isn't checked numerically.")),
        _ => return None,
    };
    let mut free = Vec::new();
    free_symbols(&req.tree, &mut free);
    free.retain(|n| vars.get(n).is_none());
    for k in 0..SAMPLES.len() {
        let mut v = vars.clone();
        let mut at = Vec::new();
        for (j, name) in free.iter().enumerate() {
            let x = SAMPLES[(k + j) % SAMPLES.len()] + 0.1 * j as f64;
            if !assign(&mut v, name, x) {
                return Some("The symbolic result couldn't be checked numerically.".into());
            }
            at.push(format!("{name} = {x}"));
        }
        let Some((a, b)) = both(&left, &right, &v) else {
            return Some(format!("The symbolic result couldn't be checked numerically at {}.", at.join(", ")));
        };
        if (a - b).abs() > AGREE * a.abs().max(b.abs()).max(1e-12) {
            return Some(format!(
                "The symbolic result doesn't match a numeric check at {}: {} numerically, {} from the result.",
                at.join(", "),
                cruncha_units::jsnum::to_string(a),
                cruncha_units::jsnum::to_string(b)
            ));
        }
    }
    None
}

/// `solve(L == R, x)`: L − R is 0 at each solution.
fn verify_solve(req: &Request, parts: &[String], answer: &str, vars: &crate::Vars) -> Option<String> {
    let x = req.tree["a"][1].get("s").and_then(Json::as_str)?.to_string();
    let eq = parts.first()?;
    let (l, r) = eq.split_once("==").map(|(l, r)| (l.trim().to_string(), r.trim().to_string()))?;
    let solutions: Vec<String> = match answer.strip_prefix('[').and_then(|a| a.strip_suffix(']')) {
        Some(list) => list.split(';').map(|s| s.trim().to_string()).collect(),
        None => vec![answer.to_string()],
    };
    let mut free = Vec::new();
    free_symbols(&req.tree, &mut free);
    free.retain(|n| vars.get(n).is_none() && *n != x);
    let mut v = vars.clone();
    for (j, name) in free.iter().enumerate() {
        if !assign(&mut v, name, SAMPLES[j % SAMPLES.len()] + 0.1 * j as f64) {
            return Some("The symbolic result couldn't be checked numerically.".into());
        }
    }
    for s in &solutions {
        let at = number(s, &v, &check_opts(true)).or_else(|| number(s, &v, &check_opts(false)))?;
        let mut w = v.clone();
        if !assign(&mut w, &x, at) {
            return Some("The symbolic result couldn't be checked numerically.".into());
        }
        let Some((a, b)) = both(&l, &r, &w) else {
            return Some(format!("The solution {x} = {s} couldn't be checked numerically."));
        };
        if (a - b).abs() > AGREE * a.abs().max(b.abs()).max(1.0) {
            return Some(format!("The solution {x} = {s} doesn't satisfy the equation numerically ({} against {}).", a, b));
        }
    }
    None
}

/// Unit-aware (values in SI), as a calc evaluates; or Hurmet's `= ?` rule (plain numbers as
/// written), for a check whose sample values, being plain, don't fit an expression's units.
fn check_opts(units: bool) -> crate::Options {
    if units { crate::Options { unit_aware: crate::UnitAware::Always, ..crate::Options::default() } } else { crate::Options::default() }
}

/// Both sides of a check, evaluated the same way: with units if both can be (a literal unit
/// needs them: the owner's `integral(b × y, y, 0 'm', h)`), else as plain numbers.
fn both(left: &str, right: &str, vars: &crate::Vars) -> Option<(f64, f64)> {
    [true, false].into_iter().find_map(|units| {
        let o = check_opts(units);
        Some((number(left, vars, &o)?, number(right, vars, &o)?))
    })
}

fn assign(vars: &mut crate::Vars, name: &str, x: f64) -> bool {
    let src = format!("{name} = {}", cruncha_units::jsnum::to_string(x));
    let Ok(st) = crate::prepare(&src, &check_opts(false)) else { return false };
    let o = crate::evaluate(&st, vars, &check_opts(false));
    if o.error.is_some() {
        return false;
    }
    for (n, v) in o.values {
        vars.insert(n, v);
    }
    true
}

/// `expr` evaluated as a plain number, or none.
fn number(expr: &str, vars: &crate::Vars, opts: &crate::Options) -> Option<f64> {
    let st = crate::prepare(&format!("chk = ({expr}) = ?"), opts).ok()?;
    let o = crate::evaluate(&st, vars, opts);
    if o.error.is_some() {
        return None;
    }
    let (_, v) = o.values.into_iter().next()?;
    let x = match &v.value {
        V::R(r) => r.to_f64(),
        V::Q(q) => q.0.r().to_f64(),
        _ => return None,
    };
    x.is_finite().then_some(x)
}

/// The top-level comma-separated parts of an argument list.
pub fn split_top(s: &str) -> Vec<String> {
    let (mut depth, mut start, mut out) = (0i32, 0usize, Vec::new());
    let mut quote: Option<char> = None;
    for (i, c) in s.char_indices() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(s[start..i].trim().to_string());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(s[start..].trim().to_string());
    out
}
