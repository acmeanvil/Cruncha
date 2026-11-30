// SPDX-License-Identifier: GPL-3.0-or-later

//! Making products explicit (ADR-0035 §2, §8). Cruncha has no implied multiplication: two
//! factors side by side (`w L`, `2 (a + 1)`, `(a)(b)`) are an error. [`explicit_products`]
//! rewrites a calc written for Hurmet's reading, where they multiplied left to right at the
//! precedence of `×` and `/`, so that it keeps the value it had: an operator goes between the
//! factors (`a/b c` → `a/b × c`, still (a/b)·c) and a mixed fraction gets its sum written out
//! (`3 1/2` → `(3 + 1/2)`). A function called without parentheses (ADR-0042 §1) gets them,
//! around what Hurmet took as its argument (`sin x y` → `sin(x) × y`, `sin (x)` → `sin(x)`).
//! Nothing else in the text changes.
//!
//! Where Hurmet's reading was itself wrong (`2h` read as two hours with `h` defined, `12 500`
//! as 12 × 500, `12 500/2` as 262), the rewriter leaves the text alone, so the error stays and
//! says what to write: it never carries a wrong value over silently.

use crate::{Options, Vars, prepare};
use cruncha_lang::hurmet::{ImpliedKind, mixed_fraction_is_proper, mixed_fraction_parts, with_implied};

/// The result of [`explicit_products`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Explicit {
    /// The calc with its products made explicit (the input when nothing changed).
    pub source: String,
    /// How many operators or mixed fractions were written out.
    pub changes: usize,
    /// What was left for the author, one line each (`2h`, a place that couldn't be found).
    pub left: Vec<String>,
}

impl Explicit {
    pub fn changed(&self) -> bool {
        self.changes > 0
    }
}

/// The operator written between two factors: `×`, what an engineer writes. (Between two
/// vectors `×` is the cross product, which Hurmet's implied product was not; the template
/// library's conversion check, `crates/cruncha-templates/tests/explicit.rs`, compares every
/// value before and after.)
const TIMES: &str = "×";

/// Rewrite `source` (one calc cell: a statement, an `@test`, a function or module) so that
/// every implied product is explicit and its value is what Hurmet's reading gave. A statement
/// gets `×`; a function's body, which isn't typeset and whose operands' kinds aren't known
/// here, gets `*`, Hurmet's plain product (between two vectors `×` would be the cross
/// product). Use [`explicit_products_checked`] where the document's values are at hand.
pub fn explicit_products(source: &str, opts: &Options) -> Explicit {
    let function = source.trim_start().starts_with("function ") || source.trim_start().starts_with("module ");
    rewrite(source, opts, if function { "*" } else { TIMES })
}

/// [`explicit_products`], checked against the values the calc reads (`vars`): the calc is
/// evaluated in Hurmet's reading and rewritten, and if the two differ (a product of two
/// vectors or matrices, where `×` is the cross product) the rewrite uses `*` instead. A
/// rewrite that still differs is left, with a line in `left`.
pub fn explicit_products_checked(source: &str, vars: &Vars, opts: &Options) -> Explicit {
    let first = explicit_products(source, opts);
    if !first.changed() {
        return first;
    }
    let old = crate::hurmet_outcome(source, vars, opts, true);
    if crate::hurmet_outcome(&first.source, vars, opts, false) == old {
        return first;
    }
    let star = rewrite(source, opts, "*");
    if crate::hurmet_outcome(&star.source, vars, opts, false) == old {
        return star;
    }
    let mut left = first;
    left.source = source.to_string();
    left.changes = 0;
    left.left.push("the rewritten calc gives a different value; write its operators by hand".into());
    left
}

fn rewrite(source: &str, opts: &Options, times: &str) -> Explicit {
    let mut out = Explicit { source: source.to_string(), changes: 0, left: Vec::new() };
    if let Some(lit) = literal_mixed_fraction(source) {
        return lit;
    }
    let (_, parses) = with_implied(|| prepare(source, opts));
    // Each parse's input is a piece of the source (an expression, a function's statement), in
    // order. Find each, and collect the edits at absolute offsets.
    // (start, length replaced, text, order): at one place a call's `)` comes first, then an
    // operator, then a call's `(`.
    let mut edits: Vec<(usize, usize, String, u8)> = Vec::new();
    let mut cursor = 0;
    for p in &parses {
        if p.products.is_empty() {
            if let Some(at) = source[cursor..].find(p.input.as_str()) {
                cursor += at + p.input.len();
            }
            continue;
        }
        if !p.exact {
            out.left.push(format!("{}: a product or call inside an exponent; write it by hand", p.input.trim()));
            continue;
        }
        let Some(at) = source[cursor..].find(p.input.as_str()) else {
            out.left.push(format!("{}: not found in the cell; write it by hand", p.input.trim()));
            continue;
        };
        let base = cursor + at;
        cursor = base + p.input.len();
        for im in &p.products {
            let o = base + im.offset;
            match im.kind {
                ImpliedKind::Space => edits.push((o, 0, format!("{times} "), 1)),
                ImpliedKind::Adjacent => {
                    let spaced = source[..o].ends_with(' ');
                    edits.push((o, 0, if spaced { format!("{times} ") } else { format!(" {times} ") }, 1));
                }
                ImpliedKind::UnitAfterName => {
                    let spaced = source[..o].ends_with(' ');
                    edits.push((o, 0, if spaced { format!("{times} 1 ") } else { format!(" {times} 1 ") }, 1));
                }
                // ADR-0042 §1: `sin x` → `sin(x)`, around what Hurmet took as the argument;
                // `sin (x)` → `sin(x)`.
                ImpliedKind::CallOpen | ImpliedKind::CallSpace => {
                    let space = source[..o].len() - source[..o].trim_end().len();
                    let text = if im.kind == ImpliedKind::CallOpen { "(" } else { "" };
                    if space > 0 || !text.is_empty() {
                        edits.push((o - space, space, text.to_string(), 2));
                    }
                }
                ImpliedKind::CallClose => {
                    let open = base + im.open;
                    let mut end = o.min(source.len());
                    while end > open && source[..end].ends_with(char::is_whitespace) {
                        end = source[..end].trim_end_matches(char::is_whitespace).len().max(open);
                    }
                    if end <= open {
                        out.left.push(format!("{}: a function without an argument; write it by hand", p.input.trim()));
                        // Its `(` would have nothing to hold.
                        edits.retain(|e| !(e.3 == 2 && e.0 + e.1 == open));
                        continue;
                    }
                    edits.push((end, 0, ")".to_string(), 0));
                }
                ImpliedKind::NumberName => {
                    let word: String =
                        source[o..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                    out.left.push(format!(
                        "a number against a name ({word} after a number): write × for a product, or quote the unit"
                    ));
                }
                ImpliedKind::MixedFraction => {
                    let text = &source[o..o + im.len];
                    match mixed_fraction_parts(text) {
                        Some((sign, w, n, d)) => {
                            let sum = if sign.is_empty() {
                                format!("({w} + {n}/{d})")
                            } else {
                                format!("-({w} + {n}/{d})")
                            };
                            edits.push((o, im.len, sum, 1));
                        }
                        None => out.left.push(format!("{text}: write it by hand")),
                    }
                }
            }
        }
    }
    // Applied from the end, so earlier offsets stay right; at one place the edit that comes
    // last in the text is applied first. Operators are written once per place; a call's
    // parentheses once per call (`sin sin x` → `sin(sin(x))`).
    edits.sort_by_key(|e| (std::cmp::Reverse(e.0), std::cmp::Reverse(e.3)));
    edits.dedup_by(|a, b| a.3 == 1 && b.3 == 1 && a.0 == b.0);
    let mut s = source.to_string();
    for (at, len, text, _) in &edits {
        s.replace_range(*at..*at + *len, text);
    }
    out.changes = edits.len();
    out.source = s;
    out
}

/// A literal assignment with a mixed fraction (`d = 5 15/16 in`): a literal holds no
/// expression, so the exact decimal is written when there is one (5.9375 in); otherwise it is
/// left for the author.
fn literal_mixed_fraction(source: &str) -> Option<Explicit> {
    use regex::Regex;
    use std::sync::LazyLock;
    static LIT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^([^=?@%!]+=\s*)(-?[0-9]+ [0-9]+/[0-9]+)(\s.*|_?)$").unwrap()
    });
    let c = LIT.captures(source)?;
    let text = c.get(2)?.as_str();
    let (sign, w, n, d) = mixed_fraction_parts(text)?;
    let mut out = Explicit { source: source.to_string(), changes: 0, left: Vec::new() };
    if !mixed_fraction_is_proper(text) {
        out.left.push(format!("{text}: not a mixed fraction; write the number"));
        return Some(out);
    }
    match exact_decimal(&w, &n, &d) {
        Some(dec) => {
            let r = c.get(2)?.range();
            out.source.replace_range(r, &format!("{sign}{dec}"));
            out.changes = 1;
        }
        None => out.left.push(format!(
            "{text}: has no exact decimal; write the value as a calc, ({w} + {n}/{d}) 'unit'"
        )),
    }
    Some(out)
}

/// `w + n/d` as an exact decimal, when the denominator has only the factors 2 and 5.
fn exact_decimal(w: &str, n: &str, d: &str) -> Option<String> {
    let (w, n, d): (u128, u128, u128) = (w.parse().ok()?, n.parse().ok()?, d.parse().ok()?);
    if d == 0 {
        return None;
    }
    let mut k = d;
    let mut places = 0u32;
    while k % 10 == 0 { k /= 10; places += 1; }
    let (mut twos, mut fives) = (0u32, 0u32);
    while k % 2 == 0 { k /= 2; twos += 1; }
    while k % 5 == 0 { k /= 5; fives += 1; }
    if k != 1 {
        return None;
    }
    places += twos.max(fives);
    let scale = 10u128.checked_pow(places)?;
    let total = w.checked_mul(d)?.checked_add(n)?.checked_mul(scale)? / d;
    let int = total / scale;
    let frac = total % scale;
    if places == 0 {
        return Some(int.to_string());
    }
    let f = format!("{frac:0width$}", width = places as usize);
    Some(format!("{int}.{}", f.trim_end_matches('0')).trim_end_matches('.').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rw(s: &str) -> String {
        explicit_products(s, &Options::default()).source
    }

    #[test]
    fn operators_go_where_hurmet_multiplied() {
        assert_eq!(rw("M = w L^2 / 8 = ?? kip·ft"), "M = w × L^2 / 8 = ?? kip·ft");
        assert_eq!(rw("x = a/b c = ?"), "x = a/b × c = ?");
        assert_eq!(rw("x = 2 (a + 1) = ?"), "x = 2 × (a + 1) = ?");
        assert_eq!(rw("x = 2(a + 1) = ?"), "x = 2 × (a + 1) = ?");
        assert_eq!(rw("x = (a)(b) = ?"), "x = (a) × (b) = ?");
        assert_eq!(rw("x = 3 x y = ?"), "x = 3 × x × y = ?");
        assert_eq!(rw("x = 2 × 3 1/2 = ?"), "x = 2 × (3 + 1/2) = ?");
        assert_eq!(rw("@test a b < 3"), "@test a × b < 3");
        assert_eq!(rw("x = a + b = ?"), "x = a + b = ?");
        assert_eq!(rw("x = L 'mm' = ?"), "x = L × 1 'mm' = ?");
        assert_eq!(rw("x = (a + b) 'mm' = ?"), "x = (a + b) 'mm' = ?");
    }

    #[test]
    fn what_was_wrong_is_left() {
        let e = explicit_products("x = 2h = ?", &Options::default());
        assert_eq!(e.source, "x = 2h = ?");
        assert_eq!(e.left.len(), 1);
        let e = explicit_products("x = 12 500 = ?", &Options::default());
        assert_eq!(e.source, "x = 12 500 = ?");
    }

    #[test]
    fn literal_mixed_fractions() {
        assert_eq!(rw("d = 5 15/16 in"), "d = 5.9375 in");
        assert_eq!(rw("d = 1 1/2 in_"), "d = 1.5 in_");
        let e = explicit_products("d = 1 1/3 in", &Options::default());
        assert!(!e.changed() && e.left.len() == 1);
        assert_eq!(exact_decimal("3", "1", "2").as_deref(), Some("3.5"));
        assert_eq!(exact_decimal("0", "3", "8").as_deref(), Some("0.375"));
    }
}
