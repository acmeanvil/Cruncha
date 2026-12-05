// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from Hurmet (https://hurmet.org), Copyright (c) 2026 Ronald Kok, MIT License; see LICENSE-HURMET.

//! The parser (Hurmet's `parser.js`): a single pass over the token stream that writes TeX and,
//! for calculations, RPN, using two operator-precedence stacks (one per output).
//!
//! The structure follows Hurmet closely so that the output matches exactly, including its
//! quirks. Positions in the TeX and RPN strings are byte offsets; wherever Hurmet steps by
//! UTF-16 code units, the port steps by chars.

use crate::lexer::{Token, Tt, lex, lex_unit_name, name_start, unit_start};
use crate::number::rational_rpn;
use crate::utils::{
    add_text_escapes, check_for_numeric_subscript, drop_last_char, first_char, is_js_space,
    is_leading_space, js_trim, next_char_boundary, numeral_from_superscript, skip_utf16,
    trim_leading_space, utf16_len, verbatim_arg,
};
use crate::{Error, Formats};
use regex::Regex;
use std::sync::LazyLock;

pub const BUILT_IN_FUNCTIONS: &[&str] = &[
    "Char",
    "Int",
    "abs",
    "acos",
    "acosd",
    "acosh",
    "acot",
    "acotd",
    "acoth",
    "acsc",
    "acscd",
    "acsch",
    "angle",
    "asec",
    "asecd",
    "asech",
    "asin",
    "asind",
    "asinh",
    "atan",
    "atan2",
    "atand",
    "atanh",
    "binomial",
    "ceil",
    "conj",
    "cos",
    "cosd",
    "cosh",
    "cot",
    "cotd",
    "coth",
    "count",
    "csc",
    "cscd",
    "csch",
    "exp",
    "factorial",
    "fetch",
    "findmax",
    "floor",
    "gamma",
    "gcd",
    "hcat",
    "imag",
    "isnan",
    "length",
    "lerp",
    "ln",
    "log",
    "log10",
    "log2",
    "lfact",
    "lgamma",
    "logn",
    "mod",
    "number",
    "ones",
    "real",
    "rem",
    "round",
    "roundSig",
    "roundn",
    "savedate",
    "sec",
    "secd",
    "sech",
    "sign",
    "sin",
    "sind",
    "sinh",
    "startSvg",
    "string",
    "tan",
    "tand",
    "tanh",
    "today",
    "trace",
    "transpose",
    "vcat",
    "zeros",
    "Γ",
];

pub const BUILT_IN_REDUCER_FUNCTIONS: &[&str] = &[
    "accumulate",
    "convection",
    "derivative",
    "expand",
    "factor",
    "fixed",
    "flux",
    "free",
    "heat",
    "insulated",
    "integral",
    "limit",
    "beamDiagram",
    "dataframe",
    "findfirst",
    "hypot",
    "matrix2table",
    "max",
    "mean",
    "median",
    "min",
    "ode",
    "poisson",
    "product",
    "rand",
    "range",
    "rms",
    "series",
    "simplify",
    "solve",
    "stddev",
    "substitute",
    "sum",
    "symbolic",
    "variance",
    "wave",
];

const TRIG_FUNCTIONS: &[&str] = &[
    "cos", "cosd", "cot", "cotd", "csc", "cscd", "sec", "secd", "sin", "sind", "tand", "tan",
];

/// TeX functions whose argument is copied verbatim.
const VERBATIMS: &[&str] = &[
    "\\alignat",
    "\\alignedat",
    "\\array",
    "\\darray",
    "\\ce",
    "\\color",
    "\\colorbox",
    "\\hskip",
    "\\hspace",
    "\\label",
    "\\kern",
    "\\mathrm",
    "\\mkern",
    "\\mskin",
    "\\pu",
    "\\subarray",
    "\\tag",
    "\\text",
    "\\textcolor",
];

/// An RPN token that marks the start of the argument of `isnan()`.
const ISNAN_MARKER: &str = "⁅isnan";
const NBSP: &str = "\u{a0}";

#[rustfmt::skip]
const RPN_PREC_FROM_TYPE: [i32; 45] = [
    13, 13, 16, 14, 17, 10,
     8, 10, 13, -1, -1,
    -1,  1, -1,  0,  0,
     7,  0, -1, 15,  0,
     6,  8,  5,  4,  1,
    13, 17, 16, -1, 15,
    14, 10,  3,  2, 11,
    -1, -1,  4,  3, -1,
    -1, -1, -1, -1,
];

#[rustfmt::skip]
const TEX_PREC_FROM_TYPE: [i32; 45] = [
    12, 12, 15, 13, 16, 10,
     2, 10, 12,  2,  2,
     2,  1,  2,  2,  0,
     2,  1,  2, 14,  1,
     2,  2,  1,  1,  1,
     2, -1, 15,  2, 14,
    13,  9, -1,  1, -1,
    15, -1,  1, -1,  2,
     2,  2,  2,  2,
];

/// `rpnPrecFromType[t]`; an undefined entry behaves like -1 (no pop).
fn rpn_prec(t: Tt) -> i32 {
    RPN_PREC_FROM_TYPE.get(t as usize).copied().unwrap_or(-1)
}

fn tex_prec(t: Tt) -> i32 {
    TEX_PREC_FROM_TYPE
        .get(t as usize)
        .copied()
        .unwrap_or(i32::MAX)
}

/* Operator precedence
TeX  RPN
  0    0    ( [ {        delimiters
  1    1    , ;  :       separators for arguments, elements, rows, and ranges
  1    2    for in while loop keywords
  1    3    :            range separator
  1    4    if ∧ ∨       logical operators, return
  1    5    < > ≤ ≥      comparisons
  2    6    + -          addition and subtraction
  2    7    ∑            big operators
  2    8    * (x)(y) /   multiplication, division
  9   10    ∠            separator for complex numbers in polar notation
 10   11    -            unary minus
 12   13    sqrt sin     unary functions, math functions, and binary functions (e.g. root 3 x)
 13   14    ^            superscript, i.e. exponent
 14   15    ! % ‰ °      factorial, percent, permil, degree
 15   16    _ ' .        subscript, prime, dot notation property accessor
 16   17    hat bb       accent and font
*/

// Hurmet declares but never assigns dVECTORFROMRANGE and dDICTIONARY; kept for parity.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DelimType {
    Nothing,
    Paren,
    Function,
    Accessor,
    Matrix,
    VectorFromRange,
    Dictionary,
    Cases,
    Binomial,
    Subscript,
    Distrib,
    Environment,
}

#[derive(Clone, Debug)]
struct Delim {
    name: String,
    delim_type: DelimType,
    is_tall: bool,
    open: String,
    close: String,
    num_args: i64,
    num_rows: i64,
    rpn_pos: usize,
    is_preceded_by_div: bool,
    is_control_word_paren: bool,
    /// Where each argument after the first starts in the RPN, and how many dependencies
    /// there were then: a calculus call (ADR-0046) binds its variable over the first two.
    arg_starts: Vec<(usize, usize)>,
    /// How many dependencies there were when the delimiter opened.
    dep_start: usize,
}

impl Delim {
    fn base() -> Delim {
        Delim {
            name: String::new(),
            delim_type: DelimType::Nothing,
            is_tall: false,
            open: String::new(),
            close: String::new(),
            num_args: 0,
            num_rows: 0,
            rpn_pos: 0,
            is_preceded_by_div: false,
            is_control_word_paren: false,
            arg_starts: Vec::new(),
            dep_start: 0,
        }
    }
}

/// An entry of the TeX operator stack, and Hurmet's `op` (the last popped or noted operator).
#[derive(Clone, Debug)]
struct Op {
    prec: i32,
    pos: usize,
    ttype: Tt,
    close_delim: String,
}

#[derive(Clone, Debug)]
struct RpnOp {
    prec: i32,
    symbol: String,
}

fn start_token() -> Token {
    Token::new("", "", Tt::Start)
}

static SUM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("\\\\∑_¿([^\u{a0}]+)([^=]+)\u{a0}=(\u{a0}[^\\^]+)\u{a0}\\^\u{a0}([^∑]+)\u{a0}∑")
        .unwrap()
});
static VAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"〖[^ ().\\,;]+").unwrap());
static SPREADSHEET_CELL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Z](\d+|_end)$").unwrap());

/// parser.js `accentRegEx`: one char (or one astral char), a combining accent, then `_`.
fn accent_then_underscore(s: &str) -> bool {
    let mut it = s.chars();
    let first = it.next();
    let second = it.next();
    let third = it.next();
    first.is_some_and(|c| c != '\n' && c != '\r' && c != '\u{2028}' && c != '\u{2029}')
        && second.is_some_and(is_combining)
        && third == Some('_')
}

fn is_combining(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'
            ..='\u{0308}'
                | '\u{030A}'
                | '\u{030C}'
                | '\u{0332}'
                | '\u{20d0}'
                | '\u{20d1}'
                | '\u{20d6}'
                | '\u{20d7}'
                | '\u{20e1}'
    )
}

fn factors_after_space(c: char) -> bool {
    c.is_ascii_alphabetic()
        || matches!(c, 'ı' | 'ȷ' | '\u{0391}'..='\u{03C9}' | '\u{03D5}' | '\u{210B}' | '\u{210F}' | '\u{2110}' | '\u{2112}' | '\u{2113}' | '\u{211B}' | '\u{212C}' | '\u{2130}' | '\u{2131}' | '\u{2133}' | '\u{1D400}'..='\u{1D7FF}')
}

/// `st` starts with the word `w`, not followed by more of a name.
fn starts_with_word(st: &str, w: &str) -> bool {
    st.strip_prefix(w)
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
}

/// `/^(?:(?:if|and|atop|or|else|elseif|modulo|otherwise|not|for|in|while|end)\b|mod )/`
fn starts_with_word_op(st: &str) -> bool {
    const WORDS: [&str; 13] = [
        "if",
        "and",
        "atop",
        "or",
        "else",
        "elseif",
        "modulo",
        "otherwise",
        "not",
        "for",
        "in",
        "while",
        "end",
    ];
    let boundary = |rest: &str| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
    WORDS
        .iter()
        .any(|w| st.strip_prefix(w).is_some_and(boundary))
        || st.starts_with("mod ")
}

fn strip_latex_space(s: &str) -> &str {
    let mut s = s;
    loop {
        if let Some(r) = s.strip_prefix('˽') {
            s = r;
        } else if let Some(r) = s.strip_prefix("\\quad") {
            s = r;
        } else if let Some(r) = s.strip_prefix("\\qquad") {
            s = r;
        } else {
            return s;
        }
    }
}

fn is_multiplicand(t: Tt) -> bool {
    matches!(
        t,
        Tt::Ord
            | Tt::Var
            | Tt::Num
            | Tt::LongVar
            | Tt::RightBracket
            | Tt::Currency
            | Tt::SupChar
            | Tt::BigOperator
    )
}

fn next_char_is_factor(s: &str, token_type: Tt, is_followed_by_space: bool) -> bool {
    let st = strip_latex_space(s);
    let Some(fc) = first_char(st) else {
        return false;
    };
    if fc == '|' || fc == '‖' {
        return false; // TODO in Hurmet: work out left/right
    }
    if matches!(fc, '(' | '{' | '[' | '√' | '∛' | '∜' | '∑' | '0'..='9')
        && is_multiplicand(token_type)
    {
        return true;
    }
    if matches!(fc, '[' | '(' | '{' | '√' | '∛' | '∜')
        || (is_followed_by_space && factors_after_space(fc))
    {
        return !starts_with_word_op(st);
    }
    false
}

fn ends_of_ord(t: Tt) -> bool {
    matches!(
        t,
        Tt::Ord | Tt::Var | Tt::Num | Tt::Date | Tt::LongVar | Tt::RightBracket | Tt::SupChar
    )
}

fn check_for_unary_minus(token: Token, prev: &Token) -> Token {
    if matches!(
        prev.ttype,
        Tt::Num
            | Tt::Ord
            | Tt::Var
            | Tt::Date
            | Tt::RightBracket
            | Tt::LongVar
            | Tt::Property
            | Tt::Unit
            | Tt::SupChar
            | Tt::Prime
            | Tt::Factorial
    ) {
        return token;
    }
    if token.output == "-" {
        Token::new("~", "\\text{-}", Tt::UnaryMinus)
    } else {
        Token::new("+", "~+", Tt::UnaryMinus)
    }
}

fn num_from_sup_chars(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '⁻' => "-".to_string(),
            '²' => "2".to_string(),
            '³' => "3".to_string(),
            '¹' => "1".to_string(),
            '⁰' => "0".to_string(),
            '⁴'..='⁹' => ((c as u32 - 0x2074 + '4' as u32) as u8 as char).to_string(),
            _ => "undefined".to_string(),
        })
        .collect()
}

/// JS: `rpn.replace(/^.*\xa0/, "").replace(/§$/, "\xa0")`
fn last_expression(rpn: &str) -> String {
    // `.` does not match line terminators, so the greedy match stays on the first line.
    let line_end = rpn
        .find(['\n', '\r', '\u{2028}', '\u{2029}'])
        .unwrap_or(rpn.len());
    let mut expr = match rpn[..line_end].rfind(NBSP) {
        Some(p) => rpn[p + NBSP.len()..].to_string(),
        None => rpn.to_string(),
    };
    if expr.ends_with('§') {
        expr.pop();
        expr.push_str(NBSP);
    }
    expr
}

/// The Hurmet CASES expression acts lazily: move each sub-expression onto a stack; at the
/// closing brace they are placed after the conditions.
fn set_up_if(
    rpn: String,
    token_input: &str,
    expr_stack: &mut Vec<String>,
    delim: &mut Delim,
) -> String {
    let expression = last_expression(&rpn);
    let mut rpn = if rpn.len() == expression.len() && utf16_len(&rpn) == utf16_len(&expression) {
        String::new()
    } else {
        // JS slices by length; the expression is a suffix whose last char may differ (§ → nbsp).
        let n = utf16_len(&rpn) - utf16_len(&expression);
        let mut units = 0;
        let mut end = rpn.len();
        for (i, c) in rpn.char_indices() {
            if units >= n {
                end = i;
                break;
            }
            units += c.len_utf16();
        }
        rpn[..end].to_string()
    };
    expr_stack.push(expression);
    delim.num_args += 1;
    if token_input == "otherwise" {
        rpn.push_str("true");
    }
    rpn
}

fn js_number(n: f64) -> String {
    if n.is_nan() {
        "NaN".to_string()
    } else if n.is_infinite() {
        if n > 0.0 { "Infinity" } else { "-Infinity" }.to_string()
    } else if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// The output of one parse.
pub(crate) struct Output {
    pub tex: String,
    pub rpn: String,
    pub dependencies: Vec<String>,
}

const MAX_DEPTH: usize = 32;

/// The start of the error for a function called without parentheses (ADR-0042 §1).
pub const CALL_NEEDS_PARENS: &str = "A function call needs parentheses";

/// The bracketed group at the start of `s` (`(x + 1)` in `(x + 1) × 2`), or all of `s`.
fn paren_group(s: &str) -> &str {
    let mut level = 0i32;
    for (i, c) in s.char_indices() {
        match c {
            '(' | '[' | '{' => level += 1,
            ')' | ']' | '}' => {
                level -= 1;
                if level == 0 {
                    return &s[..i + c.len_utf8()];
                }
            }
            _ => {}
        }
    }
    s
}

/// ADR-0035 §2: Cruncha has no implied multiplication. Hurmet's reading (two factors side by
/// side multiply, at the precedence of `×` and `/`) is kept only inside [`with_implied`], for
/// the rewriter that makes products explicit and for Hurmet's own golden tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImpliedKind {
    /// A space between two factors, `w L`: an `× ` goes after the space.
    Space,
    /// Two factors written against each other, `2(a)`, `(a)(b)`: ` × ` goes between them.
    Adjacent,
    /// A number written against a name, `2h`. Hurmet read a unit there (two hours with `h`
    /// defined), so the rewriter leaves it for the error rather than keep either value.
    NumberName,
    /// A quoted unit after a name, `L 'mm'`: Hurmet multiplied by the unit, `L × 1 'mm'`.
    UnitAfterName,
    /// A mixed fraction, `3 1/2` (`len` bytes): Hurmet's 3 + 1/2, written `(3 + 1/2)`.
    MixedFraction,
    /// A function called without parentheses, `sin x` (ADR-0042 §1): where its argument
    /// starts. `(` goes there, in place of the space before it.
    CallOpen,
    /// Where the argument of a call without parentheses ends (before any space): `)` goes
    /// there. `open` is its [`ImpliedKind::CallOpen`]'s offset.
    CallClose,
    /// A space between a function's name and its parenthesis, `sin (x)`: the `(`'s offset;
    /// the space goes.
    CallSpace,
}

/// Where Hurmet's reading multiplied without an operator: a byte offset into the parsed text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Implied {
    pub offset: usize,
    pub kind: ImpliedKind,
    /// The length of the text replaced (a mixed fraction); 0 for an inserted operator.
    pub len: usize,
    /// For [`ImpliedKind::CallClose`]: the offset of the call's argument (its `CallOpen`).
    pub open: usize,
}

/// One parse made inside [`with_implied`]: its input and where it multiplied. `exact` is
/// false when an inner parse (a function's exponent) multiplied and can't be placed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImpliedParse {
    pub input: String,
    pub products: Vec<Implied>,
    pub exact: bool,
}

thread_local! {
    static IMPLIED: std::cell::RefCell<Option<Vec<ImpliedParse>>> =
        const { std::cell::RefCell::new(None) };
}

/// Run `f` with Hurmet's implied multiplication, and return every top-level calc parse it
/// made, with the places it multiplied. Not a stable API (ADR-0035 §8).
pub fn with_implied<R>(f: impl FnOnce() -> R) -> (R, Vec<ImpliedParse>) {
    let outer = IMPLIED.with(|c| c.borrow_mut().replace(Vec::new()));
    let r = f();
    let got = IMPLIED.with(|c| std::mem::replace(&mut *c.borrow_mut(), outer));
    (r, got.unwrap_or_default())
}

fn implied_mode() -> bool {
    IMPLIED.with(|c| c.borrow().is_some())
}

struct Parser<'a> {
    /// Hurmet's implied multiplication (inside [`with_implied`]) instead of an error.
    implied: bool,
    products: Vec<Implied>,
    /// The parsed text, untrimmed (offsets are into it).
    input: &'a str,
    /// Calls without parentheses still open (ADR-0042 §1): the index of the function's
    /// operator on the TeX stack, and the offset of its argument.
    calls: Vec<(usize, usize)>,
    /// Where the token being processed starts, so a call it closes ends there.
    pop_at: usize,
    exact: bool,
    num_against_name: bool,
    /// Where the current token starts in the parsed text.
    token_start: usize,
    origin: usize,
    origin_len: usize,
    depth: usize,
    formats: &'a Formats,
    is_calc: bool,
    in_real_time: bool,
    sheet_name: &'a str,
    s: &'a str,
    tex: String,
    rpn: String,
    token: Token,
    prev_token: Token,
    dependencies: Vec<String>,
    /// How many dependencies there were at the first `∑`: its index (and any later sum's)
    /// is the sum's own, not a dependency, from there on.
    sum_dep_start: Option<usize>,
    must_align: bool,
    pos_of_prev_run: usize,
    is_preceded_by_space: bool,
    is_followed_by_space: bool,
    is_followed_by_space_or_newline: bool,
    followed_by_factor: bool,
    op: Op,
    tex_stack: Vec<Op>,
    rpn_stack: Vec<RpnOp>,
    delims: Vec<Delim>,
    ok_to_append: bool,
    pending_function_name: String,
    token_sep: &'static str,
    expr_stack: Vec<String>,
    num_free_commas: usize,
    pos_arrow: usize,
    /// The number a quoted unit was applied to (`3` in `3 'm'`), for ADR-0035 §4's message.
    unit_number: String,
}

fn err(what: &str) -> Error {
    Error::Malformed(what.to_string())
}

/// The calculus built-ins (ADR-0046 §1): the first argument is an expression in a variable
/// the call binds, the second that variable's name. `integral(w × x, x, 0, L)`.
pub const CALCULUS_FUNCTIONS: &[&str] = &["integral", "derivative", "limit", "series", "substitute", "solve"];

/// What only `symbolic(…)` does (ADR-0047 §1): the wrapper itself and the operations that
/// have no numeric form. Outside it they are errors that say so.
pub const SYMBOLIC_FUNCTIONS: &[&str] = &["symbolic", "simplify", "expand", "factor", "limit", "series", "substitute", "solve"];

/// What a quoted calculus body starts with, so the evaluator and the echo know it.
pub const BODY_MARK: char = '⦃';

/// A calc's TeX with each calculus call shown as mathematics (ADR-0046 §1): `integral(w × x,
/// x, 0, L)` as ∫₀ᴸ w × x dx, `derivative(M(x), x, a)` as d/dx (M(x)) at x = a. Calls nest.
/// The arguments' TeX is kept as the parser made it, so the echo still plugs values into it;
/// a tolerance argument isn't shown.
fn calculus_tex(tex: &str) -> String {
    let mut out = String::with_capacity(tex.len());
    let mut rest = tex;
    loop {
        let found = CALCULUS_FUNCTIONS
            .iter()
            .chain(&["symbolic"])
            .filter_map(|f| rest.find(&format!("\\operatorname{{{f}}}\\left(")).map(|p| (p, *f)))
            .min();
        let Some((p, name)) = found else {
            out.push_str(rest);
            return out;
        };
        let open = p + format!("\\operatorname{{{name}}}\\left(").len();
        let Some((args, close)) = split_args(&rest[open..]) else {
            out.push_str(rest);
            return out;
        };
        let args: Vec<String> = args.iter().map(|a| calculus_tex(a.trim())).collect();
        let paren = |b: &str| if b.contains(['+', '-', '−']) { format!("\\left({b}\\right)") } else { b.to_string() };
        let shown = match (name, args.as_slice()) {
            ("integral", [body, var, from, to, ..]) => {
                Some(format!("\\displaystyle\\int_{{{from}}}^{{{to}}} {} \\,\\mathrm{{d}}{var}", paren(body)))
            }
            ("integral", [body, var]) => Some(format!("\\displaystyle\\int {} \\,\\mathrm{{d}}{var}", paren(body))),
            ("derivative", [body, var, at, ..]) => Some(format!(
                "\\left.\\dfrac{{\\mathrm{{d}}}}{{\\mathrm{{d}}{var}}}\\left({body}\\right)\\right|_{{{var} = {at}}}"
            )),
            ("derivative", [body, var]) => Some(format!("\\dfrac{{\\mathrm{{d}}}}{{\\mathrm{{d}}{var}}}\\left({body}\\right)")),
            ("limit", [body, var, at]) => Some(format!("\\lim_{{{var} \\to {at}}} {}", paren(body))),
            ("substitute", [body, var, value]) => Some(format!("\\left.{}\\right|_{{{var} = {value}}}", paren(body))),
            ("symbolic", [inner]) => Some(inner.clone()),
            _ => None,
        };
        out.push_str(&rest[..p]);
        match shown {
            Some(s) => out.push_str(&s),
            None => out.push_str(&rest[p..open + close]),
        }
        rest = &rest[open + close..];
    }
}

/// The top-level arguments of a call whose `\left(` has been read, and the length up to
/// and including its `\right)`: arguments are split at `,\:` outside braces and inner
/// `\left`…`\right` pairs.
fn split_args(s: &str) -> Option<(Vec<String>, usize)> {
    let (mut depth, mut start, mut args) = (0i32, 0usize, Vec::new());
    let mut i = 0;
    while i < s.len() {
        let r = &s[i..];
        if r.starts_with("\\left") {
            depth += 1;
            i += "\\left".len();
            continue;
        }
        if let Some(after) = r.strip_prefix("\\right") {
            if depth == 0 {
                args.push(s[start..i].to_string());
                let end = i + "\\right".len() + after.chars().next().map_or(0, char::len_utf8);
                return Some((args, end));
            }
            depth -= 1;
            i += "\\right".len();
            continue;
        }
        let c = r.chars().next()?;
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 && r.starts_with(",\\:") => {
                args.push(s[start..i].to_string());
                i += ",\\:".len();
                start = i;
                continue;
            }
            _ => {}
        }
        i += c.len_utf8();
    }
    None
}

/// The first private-use character: a calculus body's token separator while it is quoted.
const BODY_SEP: char = '\u{E000}';

/// A body quoted as one RPN token: its separators become [`BODY_SEP`], and any body quoted
/// inside it moves one character up, so bodies nest (`integral(integral(…), …)`).
fn quote_body(body: &str, sep: char) -> String {
    body.chars()
        .map(|c| match c {
            '\u{E000}'..='\u{E0FE}' => char::from_u32(c as u32 + 1).unwrap_or(c),
            c if c == sep => BODY_SEP,
            c => c,
        })
        .collect()
}

/// A quoted body back to RPN the evaluator runs: [`quote_body`] undone one level.
pub fn unquote_body(body: &str) -> String {
    body.chars()
        .map(|c| match c {
            BODY_SEP => '\u{a0}',
            '\u{E001}'..='\u{E0FF}' => char::from_u32(c as u32 - 1).unwrap_or(c),
            c => c,
        })
        .collect()
}

impl<'a> Parser<'a> {
    /// A calculus call (ADR-0046 §1), as its closing parenthesis is read: the first
    /// argument's RPN becomes one quoted token (a body evaluated later, as `∑`'s is), the
    /// second (a bare name) becomes the name as a string, and that name leaves the
    /// dependencies the two arguments added: it is the call's own, not the document's.
    fn bind_variable(&mut self, top: &Delim, name: &str) -> Result<(), Error> {
        let example = match name {
            "integral" => "integral(w × x, x, 0 'ft', L)",
            "derivative" => "derivative(M(x), x, L / 2)",
            "limit" => "symbolic(limit(sin(x) / x, x, 0))",
            "series" => "symbolic(series(exp(x), x, 0, 4))",
            "substitute" => "symbolic(substitute(a × x^2, x, b + 1))",
            _ => "symbolic(solve(a × x^2 + b × x + c == 0, x))",
        };
        let sep = self.token_sep.chars().next().unwrap_or('\u{a0}');
        let trim = |s: &str| s.trim_matches(|c| c == sep || c == '\u{a0}').to_string();
        let Some(&(b, _)) = top.arg_starts.first() else {
            return Err(Error::Syntax(format!("{name} takes an expression, then its variable: {example}")));
        };
        let (c, deps_end) = top.arg_starts.get(1).map_or((self.rpn.len(), self.dependencies.len()), |a| (a.0, a.1));
        let a = top.rpn_pos.min(b);
        let body = trim(&self.rpn[a..b]);
        let var = trim(&self.rpn[b..c]);
        let bound = var
            .strip_prefix('¿')
            .filter(|v| !v.is_empty() && !v.contains(sep) && !v.contains('\u{a0}'))
            .map(str::to_string)
            .ok_or_else(|| Error::Syntax(format!("the second argument of {name} is its variable, a name such as x: {example}")))?;
        if body.is_empty() {
            return Err(Error::Syntax(format!("{name} takes an expression, then its variable: {example}")));
        }
        let head = self.rpn[..a].trim_end_matches([sep, '\u{a0}']).to_string();
        // The separator after the variable was part of its slice: the next argument starts
        // after one.
        let rest = match self.rpn[c..].to_string() {
            r if r.is_empty() || r.starts_with(sep) || r.starts_with('\u{a0}') => r,
            r => format!("{sep}{r}"),
        };
        let lead = if head.is_empty() { String::new() } else { sep.to_string() };
        self.rpn = format!("{head}{lead}\"{BODY_MARK}{}\"{sep}\"{bound}\"{rest}", quote_body(&body, sep));
        let start = top.dep_start.min(deps_end);
        let mut i = start;
        let mut end = deps_end.min(self.dependencies.len());
        while i < end {
            if self.dependencies[i] == bound {
                self.dependencies.remove(i);
                end -= 1;
            } else {
                i += 1;
            }
        }
        Ok(())
    }

    /// `ode(rate, t, y, t0, y0, t1[, tolerance])` (ADR-0048): the rate and the start value are
    /// quoted as bodies (a vector of them, `[v; -k / m × x]`, is read element by element, each
    /// with its own unit, which a calc vector can't hold), `t` becomes its name and `y` its
    /// name or names (`[x; v]` as "x,v"); those names leave the dependencies the first three
    /// arguments added.
    fn bind_ode(&mut self, top: &Delim) -> Result<(), Error> {
        const EXAMPLE: &str = "ode(-k × (T - T_a), t, T, 0 's', 90 '°C', 600 's')";
        let sep = self.token_sep.chars().next().unwrap_or('\u{a0}');
        let trim = |s: &str| s.trim_matches(|c| c == sep || c == '\u{a0}').to_string();
        if top.arg_starts.len() < 5 {
            return Err(Error::Syntax(format!("ode takes the rate, its variable, the unknown, the start, the start value and the end: {EXAMPLE}")));
        }
        let a = top.rpn_pos.min(top.arg_starts[0].0);
        let mut bounds: Vec<usize> = vec![a];
        bounds.extend(top.arg_starts.iter().map(|s| s.0));
        bounds.push(self.rpn.len());
        let args: Vec<String> = bounds.windows(2).map(|w| trim(&self.rpn[w[0]..w[1]])).collect();
        let name = |s: &str| s.strip_prefix('¿').filter(|v| !v.is_empty() && !v.contains(sep) && !v.contains('\u{a0}')).map(str::to_string);
        let t = name(&args[1]).ok_or_else(|| Error::Syntax(format!("the second argument of ode is its variable, a name such as t: {EXAMPLE}")))?;
        // The unknown: a name, or a column of names (`[x; v]`).
        let toks: Vec<&str> = args[2].split(['\u{a0}', sep]).filter(|t| !t.is_empty()).collect();
        let unknowns: Vec<String> = match toks.as_slice() {
            [one] => name(one).into_iter().collect(),
            [names @ .., "matrix", n, "1"] if names.len().to_string() == *n => names.iter().filter_map(|t| name(t)).collect(),
            _ => Vec::new(),
        };
        if unknowns.is_empty() || (toks.len() > 1 && unknowns.len() + 3 != toks.len()) {
            return Err(Error::Syntax(format!("the third argument of ode is the unknown, a name such as y, or names such as [x; v]: {EXAMPLE}")));
        }
        let quoted = |body: &str| format!("\"{BODY_MARK}{}\"", quote_body(body, sep));
        let mut parts = vec![quoted(&args[0]), format!("\"{t}\""), format!("\"{}\"", unknowns.join(","))];
        parts.push(args[3].clone());
        parts.push(quoted(&args[4]));
        parts.extend(args[5..].iter().cloned());
        let head = self.rpn[..a].trim_end_matches([sep, '\u{a0}']).to_string();
        let lead = if head.is_empty() { String::new() } else { sep.to_string() };
        self.rpn = format!("{head}{lead}{}", parts.join(&sep.to_string()));
        // The bound names leave what the rate, the variable and the unknown added.
        let end = top.arg_starts[2].1.min(self.dependencies.len());
        let start = top.dep_start.min(end);
        let bound: Vec<&String> = std::iter::once(&t).chain(&unknowns).collect();
        let kept: Vec<String> = self.dependencies[start..end].iter().filter(|d| !bound.contains(d)).cloned().collect();
        self.dependencies.splice(start..end, kept);
        Ok(())
    }

    /// A call whose arguments at `bodies` are quoted (evaluated later, with the names bound)
    /// and at `names` are the names it binds (ADR-0048): the names leave the dependencies the
    /// bodies and the name arguments added.
    fn bind_spec(&mut self, top: &Delim, func: &str, bodies: &[usize], names: &[usize], min_args: usize, example: &str) -> Result<(), Error> {
        let sep = self.token_sep.chars().next().unwrap_or('\u{a0}');
        let trim = |s: &str| s.trim_matches(|c| c == sep || c == '\u{a0}').to_string();
        if top.arg_starts.len() + 1 < min_args {
            return Err(Error::Syntax(format!("{func} takes {min_args} arguments: {example}")));
        }
        let a = top.rpn_pos.min(top.arg_starts[0].0);
        let mut bounds: Vec<(usize, usize)> = vec![(a, top.dep_start)];
        bounds.extend(top.arg_starts.iter().copied());
        bounds.push((self.rpn.len(), self.dependencies.len()));
        let args: Vec<String> = bounds.windows(2).map(|w| trim(&self.rpn[w[0].0..w[1].0])).collect();
        let mut bound: Vec<String> = Vec::new();
        for &k in names {
            let v = args[k]
                .strip_prefix('¿')
                .filter(|v| !v.is_empty() && !v.contains(sep) && !v.contains('\u{a0}'))
                .ok_or_else(|| Error::Syntax(format!("argument {} of {func} is a variable's name: {example}", k + 1)))?;
            bound.push(v.to_string());
        }
        let parts: Vec<String> = args
            .iter()
            .enumerate()
            .map(|(k, arg)| {
                if bodies.contains(&k) {
                    format!("\"{BODY_MARK}{}\"", quote_body(arg, sep))
                } else if names.contains(&k) {
                    format!("\"{}\"", bound[names.iter().position(|n| *n == k).unwrap_or(0)])
                } else {
                    arg.clone()
                }
            })
            .collect();
        let head = self.rpn[..a].trim_end_matches([sep, '\u{a0}']).to_string();
        let lead = if head.is_empty() { String::new() } else { sep.to_string() };
        self.rpn = format!("{head}{lead}{}", parts.join(&sep.to_string()));
        // From the last argument back, so earlier ranges stay true.
        for k in (0..args.len()).rev() {
            if !bodies.contains(&k) && !names.contains(&k) {
                continue;
            }
            let (start, end) = (bounds[k].1.min(self.dependencies.len()), bounds[k + 1].1.min(self.dependencies.len()));
            let kept: Vec<String> = self.dependencies[start..end.max(start)].iter().filter(|d| !bound.contains(d)).cloned().collect();
            self.dependencies.splice(start..end.max(start), kept);
        }
        Ok(())
    }

    /// `symbolic(…)` (ADR-0047 §1): its one argument is quoted, never evaluated: the app puts
    /// SymPy's answer in its place. Its names stay dependencies (the answer reads them).
    fn quote_argument(&mut self, top: &Delim) -> Result<(), Error> {
        if !top.arg_starts.is_empty() {
            return Err(Error::Syntax("symbolic takes one operation: symbolic(derivative(M(x), x))".into()));
        }
        let sep = self.token_sep.chars().next().unwrap_or('\u{a0}');
        let a = top.rpn_pos.min(self.rpn.len());
        let body = self.rpn[a..].trim_matches(|c| c == sep || c == '\u{a0}').to_string();
        if body.is_empty() {
            return Err(Error::Syntax("symbolic takes one operation: symbolic(derivative(M(x), x))".into()));
        }
        let head = self.rpn[..a].trim_end_matches([sep, '\u{a0}']).to_string();
        let lead = if head.is_empty() { String::new() } else { sep.to_string() };
        self.rpn = format!("{head}{lead}\"{BODY_MARK}{}\"", quote_body(&body, sep));
        Ok(())
    }

    fn top_delim(&mut self) -> Result<&mut Delim, Error> {
        self.delims
            .last_mut()
            .ok_or_else(|| err("unbalanced delimiters"))
    }

    fn pop_rpn(&mut self) -> Result<RpnOp, Error> {
        self.rpn_stack
            .pop()
            .ok_or_else(|| err("RPN operator stack underflow"))
    }

    fn push_rpn(&mut self, prec: i32, symbol: impl Into<String>) {
        self.rpn_stack.push(RpnOp {
            prec,
            symbol: symbol.into(),
        });
    }

    fn pop_rpn_tokens(&mut self, rpn_prec: i32) {
        if !(self.is_calc && rpn_prec >= 0) {
            return;
        }
        let exponent_prec = rpn_prec_of_sup();
        while let Some(top) = self.rpn_stack.last() {
            let top_prec = top.prec;
            // Exponents associate from right to left.
            if top_prec < rpn_prec || (top_prec == exponent_prec && rpn_prec == exponent_prec) {
                break;
            }
            let symbol = self.rpn_stack.pop().map(|o| o.symbol).unwrap_or_default();
            if symbol == "→" {
                let a = next_char_boundary(&self.rpn, self.pos_arrow);
                let mut body = self.rpn[a.min(self.rpn.len())..].to_string();
                drop_last_char(&mut body);
                self.rpn = format!(
                    "{}\"{}\"{}",
                    &self.rpn[..a.min(self.rpn.len())],
                    body.replace(NBSP, "§"),
                    self.token_sep
                );
                self.pos_arrow = 0;
            }
            self.rpn.push_str(&symbol);
            self.rpn.push_str(self.token_sep);
        }
    }

    fn note_op_at_prev_run(&mut self) {
        self.op = Op {
            prec: i32::MIN,
            pos: self.pos_of_prev_run,
            ttype: self.prev_token.ttype,
            close_delim: String::new(),
        };
    }

    /// Pop operators off the TeX stack and append their closing delimiters. When necessary,
    /// insert an opening brace before a fraction numerator.
    fn pop_tex_tokens(&mut self, tex_prec: i32, ok_to_append: bool) -> Result<(), Error> {
        if !ok_to_append {
            return Ok(());
        }
        let prev_is_right = matches!(self.prev_token.ttype, Tt::RightBracket | Tt::LeftRight);
        let Some(top) = self.tex_stack.last() else {
            if !prev_is_right {
                // Let an upcoming division know where to insert "\frac{".
                self.note_op_at_prev_run();
            }
            return Ok(());
        };
        if matches!(tex_prec, 2 | 12 | 14 | 15) && !prev_is_right && top.prec < tex_prec {
            self.note_op_at_prev_run();
            return Ok(());
        }

        let mut delim_idx: Option<usize> = None;
        loop {
            let Some(top) = self.tex_stack.last() else {
                return Ok(());
            };
            if !(top.prec >= tex_prec && !(top.prec == 13 && tex_prec == 13)) {
                return Ok(());
            }
            self.op = self
                .tex_stack
                .pop()
                .ok_or_else(|| err("TeX stack underflow"))?;
            self.close_calls();

            // Before we append braces, check if we must hide a pair of parens.
            if self.op.prec == 0 {
                delim_idx = Some(
                    self.delims
                        .len()
                        .checked_sub(1)
                        .ok_or_else(|| err("unbalanced delimiters"))?,
                );
                if matches!(self.op.ttype, Tt::LeftBracket | Tt::LeftRight)
                    && !self.op.close_delim.is_empty()
                {
                    if let Some(next) = self.tex_stack.last()
                        && self.op.ttype == Tt::LeftRight
                        && self.token.output == ")"
                        && next.close_delim == ")"
                    {
                        // op is a middle |, as in P(A|B). Check if it's tall.
                        let di = delim_idx.unwrap_or(0);
                        if self.delims[di].is_tall {
                            self.tex.insert_str(self.op.pos, "\\middle");
                            self.delims[di].is_tall = true;
                        }
                        self.op = self
                            .tex_stack
                            .pop()
                            .ok_or_else(|| err("TeX stack underflow"))?;
                        self.close_calls();
                        self.delims.pop();
                        delim_idx = Some(
                            self.delims
                                .len()
                                .checked_sub(1)
                                .ok_or_else(|| err("unbalanced delimiters"))?,
                        );
                    }
                    let delim = self.delims[delim_idx.unwrap_or(0)].clone();
                    let pos = self.op.pos.min(self.tex.len());
                    let inc = if self.tex[pos..].starts_with('\\') {
                        2
                    } else {
                        crate::utils::first_char_len(&self.tex[pos..])
                    };
                    if delim.delim_type == DelimType::Dictionary && utf16_len(&delim.open) > 3 {
                        let end = (pos + 2).min(self.tex.len());
                        self.tex =
                            format!("{}{}{}", &self.tex[..pos], delim.open, &self.tex[end..]);
                        self.op.close_delim = delim.close.clone();
                    } else if delim.delim_type == DelimType::Matrix && utf16_len(&delim.open) > 1 {
                        let end = (pos + inc).min(self.tex.len());
                        self.tex =
                            format!("{}{}{}", &self.tex[..pos], delim.open, &self.tex[end..]);
                        self.op.close_delim = delim.close.clone();
                    } else if delim.delim_type == DelimType::Accessor {
                        let add_tall = delim.is_tall && !delim.open.contains("\\begin");
                        let end = (pos + inc).min(self.tex.len());
                        self.tex = format!(
                            "{}{}{}{}",
                            &self.tex[..pos],
                            if add_tall { "\\left" } else { "" },
                            delim.open,
                            &self.tex[end..]
                        );
                        self.op.close_delim =
                            format!("{}{}", if add_tall { "\\right" } else { "" }, delim.close);
                    } else if delim.delim_type == DelimType::Cases {
                        let end = (pos + 2).min(self.tex.len());
                        self.tex =
                            format!("{}{}{}", &self.tex[..pos], delim.open, &self.tex[end..]);
                        self.op.close_delim = delim.close.clone();
                    } else if delim.delim_type == DelimType::Paren
                        && delim.name == "("
                        && (self.s.starts_with('/') || starts_with_atop_space(self.s))
                    {
                        // The parens surround a numerator. Delete them.
                        self.tex
                            .replace_range(pos..next_char_boundary(&self.tex, pos), "");
                        self.op.close_delim = String::new();
                    } else if delim.is_preceded_by_div
                        && delim.delim_type == DelimType::Paren
                        && delim.name == "("
                        && (self.s.is_empty()
                            || !self.s.starts_with([
                                '^', '_', '!', '%', '°', '⁻', '²', '³', '¹', '⁰', '⁴', '⁵', '⁶',
                                '⁷', '⁸', '⁹',
                            ]))
                    {
                        // The parens surround a denominator. Delete them.
                        self.tex
                            .replace_range(pos..next_char_boundary(&self.tex, pos), "");
                        self.op.close_delim = String::new();
                    } else if delim.is_tall {
                        // Make the delims tall.
                        if !self.tex[pos..].starts_with("\\left") {
                            self.tex.insert_str(pos, "\\left");
                        }
                        if !self.op.close_delim.contains("\\right") {
                            self.op.close_delim = format!("\\right{}", self.token.output);
                        }
                    }
                }
            }
            let _ = delim_idx;

            // Remove an implicit multiplication space.
            let trimmed = self.tex.trim_end_matches(' ');
            if trimmed.ends_with("\\,") {
                let n = trimmed.len() - 2;
                self.tex.truncate(n);
            }
            self.tex.push_str(&self.op.close_delim);

            if self.op.close_delim.ends_with('{') {
                // We just closed the first part of a binary function, root()(),
                // or a function exponent (sin^2 θ) or function subscript (log_10).
                if self.op.ttype == Tt::Binary {
                    self.tex_stack.push(Op {
                        prec: 12,
                        pos: self.op.pos,
                        ttype: Tt::Unary,
                        close_delim: "}".into(),
                    });
                    if self.is_calc {
                        self.rpn.push_str(self.token_sep);
                        if let Some(top) = self.rpn_stack.last_mut()
                            && top.symbol == "\\sqrt"
                        {
                            top.symbol = "root".into();
                        }
                    }
                }
                self.op.ttype = Tt::Unary;
                self.prev_token = Token::new("", "", Tt::Unary);
                return Ok(());
            }

            if self.tex_stack.is_empty() || self.op.prec == 0 {
                return Ok(());
            }
        }
    }

    /// ADR-0035: what may follow a number literal in a calculation. `self.s` is the text after
    /// it, before any space is skipped.
    fn check_number_neighbours(&mut self, against_name: bool) -> Result<(), Error> {
        let num = self.token.input.as_str();
        if let Some(m) = crate::number::mixed_fraction_message(num) {
            // `3 1/2` is two numbers side by side (ADR-0035 §3). Inside `with_implied` a
            // proper one is Hurmet's 3 + 1/2, recorded for the rewriter.
            if self.implied && crate::number::mixed_fraction_is_proper(num) {
                let at = self.token_start;
                if at + num.len() <= self.origin_len {
                    self.products.push(Implied {
                        offset: at,
                        kind: ImpliedKind::MixedFraction,
                        len: num.len(),
                        open: 0,
                    });
                } else {
                    self.exact = false;
                }
            } else {
                return Err(Error::Syntax(m));
            }
        }
        if against_name && (starts_with_word_op(self.s) || starts_with_word(self.s, "to")) {
            let word: String = self.s.chars().take_while(|c| c.is_alphanumeric()).collect();
            return Err(Error::Syntax(format!(
                "A number against a word ({num}{word}): for a quantity in a unit, quote the unit ({num} '{word}'); otherwise put a space before {word}."
            )));
        }
        if let Some(rest) = self.s.strip_prefix('’')
            && let Some(m) = crate::number::NUMBER_RE.find(rest)
            && rest.starts_with(|c: char| c.is_ascii_digit())
        {
            return Err(Error::Syntax(crate::number::two_numbers_message(
                num,
                "’",
                m.as_str(),
            )));
        }
        if self.delims.len() == 1
            && let Some(rest) = self.s.strip_prefix(',')
            && rest.starts_with(|c: char| c.is_ascii_digit())
            && num.ends_with(|c: char| c.is_ascii_digit())
        {
            let next = crate::number::NUMBER_RE.find(rest).map_or("", |m| m.as_str());
            return Err(Error::Syntax(crate::number::comma_between_digits_message(
                num, next,
            )));
        }
        Ok(())
    }

    /// Where `self.s` starts in the parsed text (`self.s` is always a slice of it, except an
    /// empty rest, which is its end).
    fn offset(&self) -> usize {
        if self.s.is_empty() {
            self.origin_len
        } else {
            (self.s.as_ptr() as usize).wrapping_sub(self.origin)
        }
    }

    /// Two factors side by side at `self.s`: an error that says to write the operator, or,
    /// inside [`with_implied`], Hurmet's product, recorded (ADR-0035 §2).
    fn implied_product(&mut self, kind: ImpliedKind) -> Result<(), Error> {
        if self.implied {
            let at = if kind == ImpliedKind::UnitAfterName { self.token_start } else { self.offset() };
            if at <= self.origin_len {
                self.products.push(Implied { offset: at, kind, len: 0, open: 0 });
            } else {
                self.exact = false;
            }
            return Ok(());
        }
        let left = if matches!(self.token.input.as_str(), ")" | "]") {
            "(…)".to_string()
        } else if kind == ImpliedKind::Adjacent && self.token.ttype == Tt::Num {
            self.token.input.clone()
        } else if matches!(self.prev_token.ttype, Tt::RightBracket) {
            "(…)".to_string()
        } else {
            self.prev_token.input.clone()
        };
        let right = lex(self.s, self.formats, &self.prev_token, false).input;
        let right = match right.as_str() {
            "(" => "(…)".to_string(),
            "[" => "[…]".to_string(),
            _ => right,
        };
        if kind == ImpliedKind::UnitAfterName {
            let unit = self.token.input.clone();
            return Err(Error::Implied {
                message: format!(
                    "A unit after a name multiplies by the unit: write {left} × 1 {unit} for that product. To show {left} in another unit, put it after the selector (= ?? {})." ,
                    unit.trim_matches('\'')
                ),
                number_against: None,
            });
        }
        if matches!(kind, ImpliedKind::Space | ImpliedKind::Adjacent)
            && matches!(self.prev_token.ttype, Tt::Var | Tt::LongVar)
            && (BUILT_IN_FUNCTIONS.contains(&left.as_str())
                || BUILT_IN_REDUCER_FUNCTIONS.contains(&left.as_str()))
        {
            // `exp x`, `max (a, b)`: a built-in function's name without its parenthesis
            // (ADR-0042 §1). Hurmet read a value named `exp` times x.
            let call = if right == "(…)" { format!("{left}(…)") } else { format!("{left}({right})") };
            return Err(Error::Syntax(format!(
                "{CALL_NEEDS_PARENS} straight after the name: write {call} to call {left}, or {left} × {right} to multiply a value named {left}."
            )));
        }
        let after_number = kind == ImpliedKind::NumberName || self.prev_token.ttype == Tt::Num;
        let name = (after_number && name_start(&right)).then(|| right.clone());
        Err(Error::Implied {
            message: format!(
                "Cruncha has no implied multiplication: write {left} × {right}."
            ),
            number_against: name.map(|n| (left.clone(), n)),
        })
    }

    /// A function name not followed directly by `(` (ADR-0042 §1), at `self.s` (the
    /// argument or the parenthesis, spaces skipped). Called before the function's operator
    /// is pushed. An error that says what to write, or, inside [`with_implied`], Hurmet's
    /// reading (the function of the one factor after it), recorded for the rewriter.
    fn check_call(&mut self, spaced: bool) -> Result<(), Error> {
        let paren = self.s.starts_with('(');
        if paren && !spaced {
            return Ok(());
        }
        let at = self.offset();
        let kind = if paren { ImpliedKind::CallSpace } else { ImpliedKind::CallOpen };
        if !self.implied {
            return Err(self.call_error(kind, at));
        }
        if at > self.origin_len {
            self.exact = false;
            return Ok(());
        }
        self.products.push(Implied { offset: at, kind, len: 0, open: 0 });
        if kind == ImpliedKind::CallOpen {
            self.calls.push((self.tex_stack.len(), at));
        }
        Ok(())
    }

    /// A call without parentheses ends where the operator its function pushed is popped.
    fn close_calls(&mut self) {
        while self.calls.last().is_some_and(|c| c.0 >= self.tex_stack.len()) {
            let Some((_, open)) = self.calls.pop() else { break };
            if self.pop_at <= self.origin_len {
                self.products.push(Implied {
                    offset: self.pop_at,
                    kind: ImpliedKind::CallClose,
                    len: 0,
                    open,
                });
            } else {
                self.exact = false;
            }
        }
    }

    /// The error for a call without parentheses at `at`: what to write, with the argument
    /// Hurmet's reading gave the function (found by parsing the text in that reading).
    fn call_error(&self, kind: ImpliedKind, at: usize) -> Error {
        let start = self.token_start.min(at);
        let name = self.input.get(start..at).unwrap_or("").trim_end();
        let name = if name.is_empty() { self.token.input.as_str() } else { name };
        if kind == ImpliedKind::CallSpace {
            let group = self.input.get(at..).map(paren_group).unwrap_or("(…)");
            return Error::Syntax(format!(
                "A function call needs its parenthesis right after the name: write {name}{group}."
            ));
        }
        let (_, parses) = with_implied(|| {
            parse_at_depth(self.input, self.formats, self.is_calc, self.in_real_time, self.sheet_name, 0)
        });
        let close = parses
            .iter()
            .rev()
            .find(|p| p.input == self.input)
            .and_then(|p| {
                p.products
                    .iter()
                    .find(|i| i.kind == ImpliedKind::CallClose && i.open == at)
                    .map(|i| i.offset)
            });
        let arg = close
            .and_then(|c| self.input.get(at..c.max(at)))
            .map(str::trim_end)
            .unwrap_or("");
        if arg.is_empty() || arg.starts_with(['=', ')', ',', ';', ']', '}']) {
            return Error::Syntax(format!(
                "{name} is a function: call it with its argument in parentheses, {name}(…). A function's name can't stand alone as a value or a name."
            ));
        }
        Error::Syntax(format!("{CALL_NEEDS_PARENS}: write {name}({arg})."))
    }

    /// The previous token is the upper bound of a `∑_(…)^n`.
    fn after_sum_bound(&self) -> bool {
        let n = self.rpn_stack.len();
        n > 1 && self.rpn_stack[n - 1].symbol == "^" && self.rpn_stack[n - 2].symbol == "∑"
    }

    fn test_for_implicit_mult(&self) -> bool {
        if let Some(top) = self.tex_stack.last()
            && matches!(top.ttype, Tt::Unary | Tt::Binary)
        {
            return false;
        }
        let prev = &self.prev_token;
        let mut preceded_by_factor = false;
        if !prev.output.is_empty() {
            // Hurmet reads `prevToken.output.charAt(prevToken.length - 1)`. A token has no
            // `length`, so that is charAt(NaN), the first character.
            let pc = first_char(&prev.output).unwrap_or(' ');
            if matches!(pc, ')' | ']' | '}') {
                if (pc == ')' || pc == ']') && self.s.starts_with(['(', '[']) {
                    return false; // handled by the RIGHTBRACKET case
                }
                preceded_by_factor = true;
            } else {
                preceded_by_factor = matches!(
                    prev.ttype,
                    Tt::Ord
                        | Tt::Num
                        | Tt::Var
                        | Tt::LongVar
                        | Tt::Prime
                        | Tt::Sup
                        | Tt::SupChar
                        | Tt::Sub
                        | Tt::Property
                        | Tt::Unit
                        | Tt::RightBracket
                        | Tt::Factorial
                );
            }
        }
        preceded_by_factor && next_char_is_factor(self.s, prev.ttype, self.is_followed_by_space)
    }

    fn sub_parse(&self, s: &str, formats: &Formats, is_calc: bool) -> Result<Output, Error> {
        if self.depth >= MAX_DEPTH {
            // Hurmet recurses without bound here, e.g. on an unclosed rich-text backtick,
            // and fails with a JavaScript stack overflow.
            return Err(err("recursion too deep"));
        }
        parse_at_depth(s, formats, is_calc, false, "", self.depth + 1)
    }

    /// As in sin²(), sin^2 x, sin^(-1) x.
    fn exponent_of_function(&self) -> Result<(String, String, String), Error> {
        let s = self.s;
        let sub_formats = Formats {
            decimal_format: self.formats.decimal_format.clone(),
            date_format: None,
        };
        let expo_input: String = if !s.starts_with('^') {
            let mut out = String::new();
            let mut it = s.chars().peekable();
            if it.peek() == Some(&'⁻') {
                out.push('⁻');
                it.next();
            }
            for c in it {
                if matches!(c, '⁰' | '¹' | '²' | '³' | '\u{2074}'..='\u{2079}' | '⁻') {
                    out.push(c);
                } else {
                    break;
                }
            }
            out.chars().map(numeral_from_superscript).collect()
        } else if !s[1..].trim_start_matches(' ').starts_with('(') {
            lex(&s[1..], &sub_formats, &start_token(), false).input
        } else {
            // The exponent is in parens. Find its extent.
            let chars: Vec<char> = s.chars().collect();
            let mut expo = String::from("(");
            let mut level = 1;
            let mut i = 2;
            while i < chars.len() {
                let ch = chars[i];
                expo.push(ch);
                if matches!(ch, '"' | '\'' | '`') {
                    match chars[i + 1..].iter().position(|&c| c == ch) {
                        Some(off) => {
                            let pos = i + 1 + off;
                            expo.extend(&chars[i + 1..=pos]);
                            i = pos;
                        }
                        None => break,
                    }
                } else if "([{⟨\u{2308}\u{23BF}\u{23BE}\u{3016}".contains(ch) {
                    level += 1;
                } else if ")]}⟩\u{2309}\u{230B}\u{23CC}\u{3017}".contains(ch) {
                    level -= 1;
                }
                if level == 0 {
                    break;
                }
                i += 1;
            }
            expo
        };

        let parse_input = if let Some(inner) = expo_input.strip_prefix('(') {
            let mut inner = inner.to_string();
            drop_last_char(&mut inner);
            js_trim(&inner).to_string()
        } else {
            expo_input.clone()
        };
        let out = self.sub_parse(&parse_input, &sub_formats, self.is_calc)?;
        let rpn = if self.is_calc { out.rpn } else { String::new() };
        Ok((expo_input, format!("{{{}}}", out.tex), rpn))
    }

    fn run(&mut self) -> Result<(), Error> {
        while !self.s.is_empty() {
            if let Some(rest) = self.s.strip_prefix('\n') {
                self.pop_at = self.offset();
                self.s = rest;
                let prev_input = &self.prev_token.input;
                let prev_char_ok = match prev_input.chars().last() {
                    None => false, // "".indexOf("") is 0, i.e. found
                    Some(c) => !"{[(,;+-".contains(c),
                };
                let next_closes = self.s.trim_start_matches(' ').starts_with([')', '}', ']']);
                if self.prev_token.ttype == Tt::Comment || (prev_char_ok && !next_closes) {
                    self.pop_tex_tokens(0, true)?;
                    self.tex.push_str("\\\\ ");
                    let spaces = self.s.len() - self.s.trim_start_matches(' ').len();
                    self.s = self.s.trim_start_matches(' ');
                    if self.s.starts_with('=') && self.tex.contains('=') {
                        self.must_align = true; // Use {aligned} to align = signs.
                        self.tex.push('&');
                    } else if spaces > 0 {
                        self.tex.push_str(&"\\quad ".repeat(spaces - 1));
                    }
                }
                self.s = js_trim(self.s);
            }

            let mut must_lex = true;

            let is_implicit_mult =
                self.is_preceded_by_space && self.ok_to_append && self.test_for_implicit_mult();
            if self.is_calc
                && self.prev_token.input == "⌧"
                && self.rpn_stack.len() > 1
                && self.rpn_stack[self.rpn_stack.len() - 2].symbol == "∑"
                && self.rpn.chars().rev().nth(1) == Some('^')
            {
                // The space after a ∑_(i=0)^n symbol is not an implicit multiplication.
                self.rpn_stack.pop();
            }

            if is_implicit_mult
                && self.is_calc
                && self.prev_token.ttype == Tt::Num
                && self.s.starts_with(|c: char| c.is_ascii_digit())
                && !self.after_sum_bound()
            {
                // `12 500` is not 12 × 500 (ADR-0035 §3). (`∑_(i=0)^5 3 i`: the space after
                // a sum's upper bound is not a product of two numbers.)
                let next = crate::number::NUMBER_RE
                    .find(self.s)
                    .map_or("", |m| m.as_str());
                return Err(Error::Syntax(crate::number::two_numbers_message(
                    &self.prev_token.input,
                    " ",
                    next,
                )));
            }

            if is_implicit_mult && self.is_calc && !self.after_sum_bound() {
                let kind = if std::mem::take(&mut self.num_against_name) {
                    ImpliedKind::NumberName
                } else {
                    ImpliedKind::Space
                };
                self.implied_product(kind)?;
            }

            if is_implicit_mult {
                let out = if matches!(self.prev_token.ttype, Tt::LongVar | Tt::Num | Tt::Unit) {
                    "\\,"
                } else {
                    ""
                };
                self.token = Token::new("⌧", out, Tt::Mult);
                self.is_followed_by_space = false;
                self.is_followed_by_space_or_newline = false;
                must_lex = false;
            }

            if must_lex {
                self.token_start = self.offset();
                self.token = if self.prev_token.ttype == Tt::Num
                    && !self.is_followed_by_space
                    && unit_start(self.s)
                {
                    lex_unit_name(self.s) // something like the "m" in "5m"
                } else {
                    lex(self.s, self.formats, &self.prev_token, self.in_real_time)
                };
                self.s = skip_utf16(self.s, utf16_len(&self.token.input));
                // A name written against a number multiplies it, as with a space: `2h` is
                // 2·h, never two hours (ADR-0035 §2).
                let against_name = self.token.ttype == Tt::Num && name_start(self.s);
                self.num_against_name = against_name;
                if self.is_calc && self.token.ttype == Tt::Num {
                    self.check_number_neighbours(against_name)?;
                }
                self.is_followed_by_space = against_name
                    || self.s.starts_with(is_leading_space)
                    || self.s.starts_with('˽')
                    || self.s.starts_with("\\quad")
                    || self.s.starts_with("\\qquad");
                self.is_followed_by_space_or_newline = self.s.starts_with([' ', '\n']);
                self.s = trim_leading_space(self.s);
                self.followed_by_factor =
                    next_char_is_factor(self.s, self.token.ttype, self.is_followed_by_space);
            }

            if self.token.input == "!"
                && (self.is_preceded_by_space || !ends_of_ord(self.prev_token.ttype))
            {
                // "!" is logical not in some contexts, to match Julia syntax.
                self.token.ttype = Tt::Unary;
                self.token.input = "¬".into();
            }

            self.pop_at = if must_lex { self.token_start } else { self.offset() };
            self.step()?;

            self.prev_token = self.token.clone();
            self.is_preceded_by_space = self.is_followed_by_space || self.token.input == "⌧";
        }
        Ok(())
    }

    fn step(&mut self) -> Result<(), Error> {
        let is_calc = self.is_calc;
        match self.token.ttype {
            Tt::Space | Tt::Bin | Tt::Add | Tt::Mult | Tt::Rel | Tt::BigOperator => {
                if !self.token.output.is_empty() && "- +".contains(self.token.output.as_str()) {
                    self.token = check_for_unary_minus(self.token.clone(), &self.prev_token);
                }
                if self.token.ttype == Tt::UnaryMinus && self.prev_token.ttype == Tt::Sup {
                    // A sign at the start of an exponent, `10^-2^2` = 10^(−(2²)) (ADR-0035 §1):
                    // a prefix operator pops nothing, and the exponent goes on after it. (Hurmet
                    // popped the `^` and failed; it read `10^-2` with -2 as one number.)
                    if is_calc {
                        self.push_rpn(rpn_prec(Tt::UnaryMinus), self.token.input.clone());
                    }
                    self.tex.push_str(&self.token.output);
                    self.tex.push(' ');
                    self.ok_to_append = false;
                    return Ok(());
                }
                if is_calc && self.token.output == "→" {
                    // The arrow of an anonymous function, e.g., x → cos x.
                    if let Some(p) = self.rpn.rfind('¿') {
                        let name = &self.rpn[p + '¿'.len_utf8()..];
                        if !name.is_empty() && !name.contains(NBSP) {
                            self.rpn = format!("{}\"{}\"", &self.rpn[..p], name);
                        }
                    }
                    self.pos_arrow = self.rpn.len();
                    if let Some(pb) = self.tex.rfind('〖') {
                        self.tex.replace_range(pb..pb + '〖'.len_utf8(), "");
                    } else {
                        // JS: tex.slice(0, -1) + tex.slice(0)
                        let mut head = self.tex.clone();
                        drop_last_char(&mut head);
                        self.tex = head + &self.tex;
                    }
                }
                if is_calc && self.token.ttype != Tt::Space {
                    if self.token.output != "\\text{-}" && self.token.ttype != Tt::BigOperator {
                        self.rpn.push_str(self.token_sep);
                    }
                    let t = if self.token.ttype == Tt::BigOperator {
                        Tt::Var
                    } else {
                        self.token.ttype
                    };
                    self.pop_rpn_tokens(rpn_prec(t));
                }
                self.pop_tex_tokens(tex_prec(self.token.ttype), self.ok_to_append)?;
                self.tex.push_str(&self.token.output);
                self.tex.push(' ');
                self.pos_of_prev_run = self.tex.len();
                if self.token.ttype == Tt::BigOperator && self.delims.len() > 1 {
                    self.top_delim()?.is_tall = true;
                }
                if is_calc {
                    if self.token.input == "∑" || self.token.input == "\\sum" {
                        self.rpn.push_str("\\∑");
                        self.sum_dep_start.get_or_insert(self.dependencies.len());
                    }
                    let symbol = if self.token.input == "mod" {
                        "modulo".to_string()
                    } else {
                        self.token.input.clone()
                    };
                    self.push_rpn(rpn_prec(self.token.ttype), symbol);
                }
                self.ok_to_append = true;
            }

            Tt::Accessor | Tt::Angle => {
                self.token = check_for_unary_minus(self.token.clone(), &self.prev_token);
                if is_calc {
                    self.rpn.push_str(self.token_sep);
                    let p = rpn_prec(self.token.ttype);
                    self.pop_rpn_tokens(p);
                    self.push_rpn(p, self.token.input.clone());
                }
                self.pop_tex_tokens(tex_prec(self.token.ttype), self.ok_to_append)?;
                if is_calc {
                    self.tex.push_str(&self.token.input);
                } else {
                    self.tex.push_str(&self.token.output);
                    self.tex.push(' ');
                }
                self.ok_to_append = true;
            }

            Tt::Boolean => {
                self.pop_tex_tokens(2, self.ok_to_append)?;
                if is_calc {
                    self.pop_rpn_tokens(-1);
                    self.rpn.push_str(&self.token.input);
                }
                if self.is_preceded_by_space {
                    self.pos_of_prev_run = self.tex.len();
                }
                self.tex.push_str(&self.token.output);
                self.ok_to_append = true;
            }

            Tt::Num | Tt::Ord | Tt::Date => {
                self.pop_tex_tokens(2, self.ok_to_append)?;
                if is_calc {
                    self.pop_rpn_tokens(-1);
                    let r = match self.token.ttype {
                        Tt::Num => rational_rpn(&self.token.input),
                        Tt::Date => crate::date::date_rpn(&self.token.input),
                        _ => self.token.input.clone(),
                    };
                    self.rpn.push_str(&r);
                }
                if self.is_preceded_by_space {
                    self.pos_of_prev_run = self.tex.len();
                }
                if is_calc
                    && (self.prev_token.ttype == Tt::Mult
                        || (self.followed_by_factor && self.prev_token.ttype != Tt::Div))
                {
                    self.token.output = format!("({})", self.token.output);
                }
                self.tex.push_str(&self.token.output);
                self.tex.push(' ');
                self.ok_to_append = true;

                if !self.is_followed_by_space && self.followed_by_factor {
                    // Something like "2(a)".
                    if is_calc {
                        self.implied_product(ImpliedKind::Adjacent)?;
                    }
                    // A call without parentheses ends at the product (`sin 2(a)`).
                    self.pop_at = self.offset();
                    self.pop_tex_tokens(2, self.ok_to_append)?;
                    if is_calc {
                        let p = rpn_prec(Tt::Mult);
                        self.rpn.push_str(self.token_sep);
                        self.pop_rpn_tokens(p);
                        self.push_rpn(p, "⌧");
                    }
                }
            }

            Tt::String => {
                self.pop_tex_tokens(2, self.ok_to_append)?;
                let ch = first_char(&self.token.input).unwrap_or('"');
                if is_calc {
                    self.rpn.push(ch);
                    self.rpn.push_str(&self.token.output);
                    self.rpn.push(ch);
                }
                if self.is_preceded_by_space {
                    self.pos_of_prev_run = self.tex.len();
                }
                let mut out = add_text_escapes(&self.token.output);
                // Prevent loss of a trailing space.
                let t = out.trim_end_matches(' ').len();
                if t < out.len() {
                    out.truncate(t);
                    out.push_str("\\,");
                }
                self.token.output = out;
                self.tex.push_str("\\text{");
                self.tex.push_str(&self.token.output);
                self.tex.push('}');
                self.ok_to_append = true;
            }

            Tt::RichText => {
                self.pop_tex_tokens(2, self.ok_to_append)?;
                let ch = first_char(&self.token.input).unwrap_or('`');
                if is_calc {
                    self.rpn.push(ch);
                    self.rpn.push_str(&self.token.output);
                    self.rpn.push(ch);
                }
                if self.is_preceded_by_space {
                    self.pos_of_prev_run = self.tex.len();
                }
                if self.token.output != "`" {
                    self.token.output = self
                        .sub_parse(&self.token.output.clone(), self.formats, false)?
                        .tex;
                }
                self.tex.push('{');
                self.tex.push_str(&self.token.output);
                self.tex.push('}');
                self.ok_to_append = true;
            }

            Tt::DataFrame => {
                self.pop_tex_tokens(2, self.ok_to_append)?;
                self.pos_of_prev_run = self.tex.len();
                self.tex.push_str(&self.token.output);
                if is_calc {
                    self.rpn.push_str(&self.token.input);
                    // String interpolation, ${varName}
                    let input = self.token.input.clone();
                    let mut rest = input.as_str();
                    while let Some(p) = rest.find("${") {
                        let after = &rest[p + 2..];
                        let n = after
                            .find(|c: char| c == '}' || is_js_space(c))
                            .unwrap_or(after.len());
                        if n > 0 && after[n..].starts_with('}') {
                            self.dependencies.push(after[..n].to_string());
                            rest = &after[n + 1..];
                        } else {
                            rest = &rest[p + 1..];
                        }
                    }
                }
                self.ok_to_append = true;
            }

            Tt::Var | Tt::LongVar => {
                if self.token.ttype == Tt::LongVar && self.prev_token.input == "⌧" {
                    self.tex.push_str("\\,"); // A space before a long variable name.
                }
                self.pop_tex_tokens(7, self.ok_to_append)?;
                if self.is_preceded_by_space {
                    self.pos_of_prev_run = self.tex.len();
                }
                if !is_calc {
                    if self.token.ttype == Tt::LongVar && !accent_then_underscore(&self.token.input)
                    {
                        self.token.output = format!("\\mathrm{{{}}}", self.token.output);
                    }
                } else if self.prev_token.input == "for" {
                    self.rpn.push('"');
                    self.rpn.push_str(&self.token.input);
                    self.rpn.push('"'); // a loop index variable name
                } else {
                    // The echo of a calculation.
                    let indexed = self.s.starts_with('[')
                        || (self.s.starts_with('.')
                            && self.s[1..].chars().next().is_some_and(|c| c != '.'));
                    if indexed {
                        // varName[index] renders the name of the variable, not its value.
                        if self.token.ttype == Tt::LongVar {
                            self.token.output = format!("\\mathrm{{{}}}", self.token.output);
                        }
                    } else {
                        self.token.input = check_for_numeric_subscript(&self.token.input);
                        self.token.output = format!(
                            "{}{}",
                            if self.pos_arrow > 0 { "" } else { "〖" },
                            self.token.input
                        );
                    }
                    if !self.sheet_name.is_empty()
                        && SPREADSHEET_CELL_RE.is_match(&self.token.input)
                    {
                        self.rpn.push('¿');
                        self.rpn.push_str(self.sheet_name);
                        self.rpn.push_str(self.token_sep);
                        self.rpn.push_str(&format!("\"{}\"", self.token.input));
                        self.rpn.push_str(self.token_sep);
                        self.rpn.push('.');
                    } else {
                        self.rpn.push('¿');
                        self.rpn.push_str(&self.token.input);
                    }
                    self.dependencies.push(self.token.input.clone());
                }
                self.tex.push_str(&self.token.output);
                if !self.s.starts_with('.') {
                    self.tex.push(' ');
                }
                if is_calc {
                    // The variable's value may be tall. We don't know.
                    self.top_delim()?.is_tall = true;
                }
                self.ok_to_append = true;
            }

            Tt::Unit => {
                if is_calc
                    && !matches!(self.prev_token.ttype, Tt::Num | Tt::RightBracket | Tt::Start)
                {
                    // `L 'mm'` multiplied L by a millimetre: a product without an operator.
                    self.implied_product(ImpliedKind::UnitAfterName)?;
                }
                self.unit_number = if self.prev_token.ttype == Tt::Num {
                    self.prev_token.input.clone()
                } else {
                    "x".into()
                };
                if self.delims.len() > 1 && self.top_delim()?.delim_type == DelimType::Matrix {
                    self.token.output = "\\text{Error. Write a unit name outside a matrix, not inside. Apply one unit to the entire matrix.}".into();
                }
                self.pop_tex_tokens(14, true)?;
                self.tex_stack.push(Op {
                    prec: 14,
                    pos: self.op.pos,
                    ttype: Tt::Unit,
                    close_delim: String::new(),
                });
                if is_calc {
                    self.pop_rpn_tokens(rpn_prec(Tt::Unit));
                    self.rpn.push_str(self.token_sep);
                    self.rpn.push_str("applyUnit");
                    self.rpn.push_str(self.token_sep);
                    self.rpn.push_str(&self.token.input.replace('\'', ""));
                }
                let inp = self.token.input.as_str();
                if !(inp == "°" || inp == "'°" || inp == "°'" || inp == "'°'") {
                    self.tex.push_str("\\;");
                }
                self.tex.push_str(&self.token.output);
                self.ok_to_append = true;
            }

            Tt::Property => {
                // A property name after a dot accessor.
                self.pop_tex_tokens(15, self.ok_to_append)?;
                let pos = self.token.input.find('_');
                if is_calc {
                    self.rpn.push_str(&format!("\"{}\"", self.token.output));
                    self.tex
                        .push_str(&format!("\\mathrm{{{}}}", self.token.output));
                    if !self.s.starts_with('.') {
                        self.tex.push(' ');
                    }
                } else if let Some(p) = pos {
                    let inp = &self.token.input;
                    self.tex
                        .push_str(&format!("{}_\\mathrm{{{}}}", &inp[..p], &inp[p + 1..]));
                } else {
                    let mut out = add_text_escapes(&self.token.output);
                    let t = out.trim_end_matches(' ').len();
                    if t < out.len() {
                        out.truncate(t);
                        out.push_str("\\,");
                    }
                    self.tex.push_str(&format!("\\text{{{out}}}"));
                }
                self.ok_to_append = true;
            }

            Tt::To => {
                // A probability distribution defined by its low and high values: (2 to 3).
                self.top_delim()?.delim_type = DelimType::Distrib;
                self.pop_tex_tokens(1, self.ok_to_append)?;
                self.pos_of_prev_run = self.tex.len();
                self.tex.push_str(&self.token.output);
                if is_calc {
                    self.rpn.push_str(self.token_sep);
                    self.pop_rpn_tokens(3);
                    // Hurmet reads `delims[…].symbol`, which is never set, so this is always
                    // "lognormal".
                    self.push_rpn(3, "lognormal");
                }
            }

            Tt::Range => {
                self.pop_tex_tokens(1, self.ok_to_append)?;
                self.pos_of_prev_run = self.tex.len();
                if is_calc && self.token.input != "..." {
                    self.rpn.push_str(self.token_sep);
                    self.pop_rpn_tokens(3);
                    self.push_rpn(3, ":");
                    if (self.prev_token.input == "[" || self.prev_token.input == ",")
                        && self.s.starts_with([',', ']'])
                    {
                        // A bare colon in an accessor, e.g., M[:, 2]
                        self.rpn.push_str("®1/1");
                        self.rpn.push_str(self.token_sep);
                        self.rpn.push_str("\"∞\"");
                    } else if self.s.starts_with("end,") || self.s.starts_with("end]") {
                        self.rpn.push_str("\"∞\""); // identifier[n:end]
                        self.s = &self.s[3..];
                    }
                }
                // Hurmet checks `topDelim.symbol === "{"` for "\colon", but `symbol` is never set.
                self.tex.push_str(&self.token.output);
            }

            Tt::Div => {
                if is_calc {
                    self.rpn.push_str(self.token_sep);
                }
                self.pop_tex_tokens(2, true)?;
                let p = rpn_prec(Tt::Div);
                self.pop_rpn_tokens(p);
                let pos = self.op.pos.min(self.tex.len());
                if self.token.input == "//" {
                    self.tex_stack.push(Op {
                        prec: 2,
                        pos,
                        ttype: Tt::Div,
                        close_delim: "}".into(),
                    });
                    self.tex = format!("{}\\tfrac{{{}}}{{", &self.tex[..pos], &self.tex[pos..]);
                } else if self.token.input == "/" || self.token.input == "\\over" {
                    self.tex_stack.push(Op {
                        prec: 2,
                        pos,
                        ttype: Tt::Div,
                        close_delim: "}".into(),
                    });
                    // Inner fractions become \frac.
                    let inner = self.tex[pos..].replace("\\dfrac{", "\\frac{");
                    self.tex = format!("{}\\dfrac{{{}}}{{", &self.tex[..pos], inner);
                } else {
                    // \atop, for binomials
                    self.tex_stack.push(Op {
                        prec: 2,
                        pos,
                        ttype: Tt::Div,
                        close_delim: "}}".into(),
                    });
                    self.tex = format!("{}{{{{{}}}\\atop{{", &self.tex[..pos], &self.tex[pos..]);
                    let d = self.top_delim()?;
                    if d.name == "(" {
                        d.delim_type = DelimType::Binomial;
                    }
                }
                if is_calc {
                    if self.token.input == "\\atop" {
                        if self.top_delim()?.delim_type == DelimType::Binomial {
                            self.push_rpn(p, "()");
                        }
                    } else {
                        self.push_rpn(p, self.token.input.clone());
                    }
                }
                self.top_delim()?.is_tall = true;
                self.pos_of_prev_run = self.tex.len();
                self.ok_to_append = false;
            }

            Tt::Sub => {
                self.pop_tex_tokens(15, true)?;
                let close = if self.prev_token.ttype == Tt::Function {
                    "}{"
                } else {
                    "}"
                };
                self.tex_stack.push(Op {
                    prec: 15,
                    pos: self.op.pos,
                    ttype: Tt::Sub,
                    close_delim: close.into(),
                });
                self.tex.push_str("_{");
                if is_calc {
                    self.rpn.push('_');
                }
                self.ok_to_append = false;
            }

            Tt::Sup | Tt::SupChar => {
                let is_char = self.token.ttype == Tt::SupChar;
                if is_calc && self.prev_token.ttype == Tt::Unit {
                    // `3 'm'^2` raises the whole quantity (9 m²) but reads as 3 m² (ADR-0035 §4).
                    let unit = self.prev_token.input.trim_matches('\'');
                    let n = &self.unit_number;
                    return Err(Error::Syntax(format!(
                        "A power after a unit raises the whole quantity: write ({n} '{unit}')^2 to raise the quantity, or {n} '{unit}^2' for a quantity in {unit}²."
                    )));
                }
                if is_calc {
                    // Hurmet replaced `e` before `^` with Euler's number here, so `e^2` was e²
                    // even where the document defines e (an eccentricity, a coefficient of
                    // restitution). The evaluator resolves `e` instead: Euler's number only
                    // when the document doesn't define it (ADR-0022, ADR-0025).
                    self.rpn.push_str(self.token_sep);
                    self.pop_rpn_tokens(rpn_prec(self.token.ttype));
                }
                self.pop_tex_tokens(13, true)?;
                let pos = if self.prev_token.ttype == Tt::RightBracket {
                    self.op.pos
                } else {
                    self.pos_of_prev_run
                };
                self.tex_stack.push(Op {
                    prec: 13,
                    pos,
                    ttype: Tt::Sup,
                    close_delim: "}".into(),
                });
                if is_char {
                    let sup_num = num_from_sup_chars(&self.token.output);
                    self.tex.push_str("^{");
                    self.tex.push_str(&sup_num);
                    if is_calc {
                        self.push_rpn(rpn_prec(Tt::SupChar), "^");
                        self.rpn.push_str(&rational_rpn(&sup_num));
                    }
                    self.ok_to_append = true;
                } else {
                    if is_calc {
                        self.push_rpn(rpn_prec(Tt::Sup), "^");
                    }
                    if !self.delims.is_empty() && self.s.starts_with('(') {
                        self.top_delim()?.is_tall = true;
                    }
                    self.tex.push_str("^{");
                    self.ok_to_append = false;
                }
            }

            Tt::Function => {
                self.pop_tex_tokens(2, self.ok_to_append)?;
                self.pos_of_prev_run = self.tex.len();
                let mut spaced = self.is_followed_by_space;
                // Is there an exponent on the function name?
                if self.s.starts_with([
                    '^', '⁻', '⁰', '¹', '²', '³', '\u{2074}', '\u{2075}', '\u{2076}', '\u{2077}',
                    '\u{2078}', '\u{2079}',
                ]) {
                    let (expo_input, expo_tex, expo_rpn) = self.exponent_of_function()?;
                    if is_calc
                        && expo_rpn == "®-1/1"
                        && TRIG_FUNCTIONS.contains(&self.token.input.as_str())
                    {
                        // Inverse trig function.
                        self.token.input = format!("a{}", self.token.input);
                        self.token.output = format!("\\a{}", &self.token.output[1..]);
                    } else {
                        if is_calc {
                            self.token.input = format!(
                                "{}{}{}{}^",
                                self.token.input, self.token_sep, expo_rpn, self.token_sep
                            );
                        }
                        self.token.output = format!("{}^{}", self.token.output, expo_tex);
                    }
                    let l = utf16_len(&expo_input) + usize::from(self.s.starts_with('^'));
                    let rest = skip_utf16(self.s, l);
                    spaced = rest.starts_with(is_leading_space);
                    self.s = js_trim(rest);
                }
                if is_calc {
                    self.check_call(spaced)?;
                    self.push_rpn(rpn_prec(Tt::Function), self.token.input.clone());
                    if self.prev_token.input == "⌧" {
                        self.tex.push('×');
                    }
                }
                let paren = self.s.starts_with('(');
                self.tex_stack.push(Op {
                    prec: 12,
                    pos: self.tex.len(),
                    ttype: Tt::Function,
                    close_delim: if paren { String::new() } else { "}".into() },
                });
                self.tex.push_str(&self.token.output);
                if !paren {
                    self.tex.push('{');
                }
                self.pending_function_name = self.token.input.clone();
                self.ok_to_append = false;
            }

            Tt::Accent => {
                if is_calc {
                    self.rpn.push_str(self.token_sep);
                    self.pop_rpn_tokens(rpn_prec(Tt::Accent));
                }
                self.pop_tex_tokens(1, self.ok_to_append)?;
                if is_calc {
                    self.tex_stack.push(Op {
                        prec: 16,
                        pos: self.tex.len(),
                        ttype: Tt::Accent,
                        close_delim: "〗".into(),
                    });
                    if self.pos_arrow == 0 {
                        self.tex.push('〖');
                    }
                    self.tex.push_str(&self.token.input);
                    self.rpn.push('¿');
                    self.rpn.push_str(&self.token.input);
                    self.dependencies.push(self.token.input.clone());
                } else {
                    self.tex_stack.push(Op {
                        prec: 16,
                        pos: self.tex.len(),
                        ttype: Tt::Accent,
                        close_delim: "}".into(),
                    });
                    self.tex.push_str(&self.token.output);
                    self.tex.push('{');
                }
                self.top_delim()?.is_tall = true;
                self.ok_to_append = false;
            }

            Tt::Prime => {
                self.pop_tex_tokens(15, true)?;
                if is_calc {
                    self.rpn.push_str(&self.token.input);
                    self.dependencies
                        .push(format!("{}{}", self.prev_token.input, self.token.input));
                }
                self.tex = format!("{}{} ", js_trim(&self.tex), self.token.output);
                self.ok_to_append = true;
            }

            Tt::Binary => {
                self.pop_tex_tokens(1, self.ok_to_append)?;
                self.pos_of_prev_run = self.tex.len();
                if self.token.input == "root" {
                    self.tex_stack.push(Op {
                        prec: 12,
                        pos: self.tex.len(),
                        ttype: Tt::Binary,
                        close_delim: "]{".into(),
                    });
                    self.tex.push_str("\\sqrt[");
                } else if VERBATIMS.contains(&self.token.input.as_str()) {
                    self.tex_stack.push(Op {
                        prec: 0,
                        pos: self.tex.len(),
                        ttype: Tt::Unary,
                        close_delim: "}".into(),
                    });
                    let arg = verbatim_arg(self.s);
                    self.tex
                        .push_str(&format!("{}{{{}}}{{", self.token.output, arg));
                    self.s = skip_utf16(self.s, utf16_len(&arg) + 2);
                    self.s = trim_leading_space(self.s);
                    self.s = skip_utf16(self.s, 1);
                    self.s = trim_leading_space(self.s);
                } else {
                    self.tex_stack.push(Op {
                        prec: 12,
                        pos: self.tex.len(),
                        ttype: Tt::Binary,
                        close_delim: "}{".into(),
                    });
                    self.tex.push_str(&self.token.output);
                    self.tex.push('{');
                }
                if is_calc && self.token.input == "root" {
                    self.push_rpn(rpn_prec(Tt::Binary), self.token.output.clone());
                }
                self.top_delim()?.is_tall = true;
                self.ok_to_append = false;
            }

            Tt::Currency => {
                self.pop_tex_tokens(1, self.ok_to_append)?;
                self.pos_of_prev_run = self.tex.len();
                self.tex_stack.push(Op {
                    prec: 12,
                    pos: self.tex.len(),
                    ttype: Tt::Currency,
                    close_delim: String::new(),
                });
                if is_calc {
                    let symbol = format!("applyUnit{}{}", self.token_sep, self.token.input);
                    self.push_rpn(rpn_prec(Tt::Currency), symbol);
                    if self.prev_token.input == "⌧" {
                        self.tex.push('×');
                    }
                }
                self.tex.push_str(&self.token.output);
                self.ok_to_append = false;
            }

            Tt::Environment => {
                self.pop_tex_tokens(1, self.ok_to_append)?;
                self.pos_of_prev_run = self.tex.len();
                self.tex.push_str(&self.token.output);
                if VERBATIMS.contains(&self.token.input.as_str())
                    || (self.token.input == "\\bordermatrix" && self.s.starts_with('['))
                {
                    let arg = verbatim_arg(self.s);
                    if self.token.output == "\\bordermatrix" {
                        self.tex.push_str(&format!("[{arg}]"));
                    } else {
                        self.tex.push_str(&format!("{{{arg}}}"));
                    }
                    self.s = skip_utf16(self.s, utf16_len(&arg) + 2);
                }
                if self.token.output == "\\bordermatrix" {
                    self.tex.push('{');
                }
                self.s = skip_utf16(self.s, 1);
                self.s = trim_leading_space(self.s);
                self.tex_stack.push(Op {
                    prec: 0,
                    pos: self.tex.len(),
                    ttype: Tt::Environment,
                    close_delim: self.token.close_delim.clone(),
                });
                self.delims.push(Delim {
                    name: self.token.input.clone(),
                    delim_type: DelimType::Environment,
                    is_tall: true,
                    open: self.token.output.clone(),
                    close: self.token.close_delim.clone(),
                    num_args: 1,
                    num_rows: 1,
                    rpn_pos: 0,
                    is_preceded_by_div: self.prev_token.ttype == Tt::Div,
                    is_control_word_paren: true,
                    arg_starts: Vec::new(),
                    dep_start: self.dependencies.len(),
                });
                self.ok_to_append = true;
            }

            Tt::Unary => {
                self.pop_tex_tokens(1, self.ok_to_append)?;
                self.pos_of_prev_run = self.tex.len();
                if VERBATIMS.contains(&self.token.input.as_str()) {
                    let arg = verbatim_arg(self.s);
                    self.tex
                        .push_str(&format!("{}{{{}}}", self.token.output, arg));
                    self.s = skip_utf16(self.s, utf16_len(&arg) + 2);
                    self.s = trim_leading_space(self.s);
                    self.token.ttype = Tt::RightBracket;
                    self.ok_to_append = true;
                } else {
                    if is_calc && self.token.input == "sqrt" {
                        self.check_call(self.is_followed_by_space)?;
                    }
                    self.tex_stack.push(Op {
                        prec: 12,
                        pos: self.tex.len(),
                        ttype: Tt::Unary,
                        close_delim: "}".into(),
                    });
                    if is_calc {
                        self.push_rpn(rpn_prec(Tt::Unary), self.token.input.clone());
                        if self.prev_token.input == "⌧" {
                            self.tex.push('×');
                        }
                    }
                    self.tex.push_str(&self.token.output);
                    if (self.token.input.contains("det") || self.token.input.contains("inf"))
                        && self.s.starts_with('_')
                    {
                        self.tex_stack.push(Op {
                            prec: 15,
                            pos: self.tex.len(),
                            ttype: Tt::Sub,
                            close_delim: "}".into(),
                        });
                        self.token = Token::new("_", "_", Tt::Sub);
                        self.tex.push_str("_{");
                        self.s = self.s[1..].trim_start_matches(is_js_space);
                    } else {
                        self.tex.push('{');
                    }
                    self.top_delim()?.is_tall = true;
                    self.ok_to_append = false;
                }
            }

            Tt::Factorial => {
                let n = self.products.len();
                self.pop_tex_tokens(12, true)?;
                // A factorial applies before a call without parentheses (`sin x!` computes
                // sin(x!), though Hurmet typesets sin(x)!), so the call ends after it.
                let at = self.tex_stack.len();
                let mut i = n;
                while i < self.products.len() {
                    if self.products[i].kind == ImpliedKind::CallClose {
                        let open = self.products.remove(i).open;
                        self.calls.push((at, open));
                    } else {
                        i += 1;
                    }
                }
                self.tex_stack.push(Op {
                    prec: 12,
                    pos: self.op.pos,
                    ttype: Tt::Factorial,
                    close_delim: String::new(),
                });
                if is_calc {
                    self.pop_rpn_tokens(rpn_prec(Tt::Factorial));
                    self.rpn.push_str(self.token_sep);
                    self.rpn.push_str(&self.token.output);
                }
                self.tex.push_str(&self.token.output);
                self.ok_to_append = true;
            }

            Tt::Return => {
                self.pop_tex_tokens(1, self.ok_to_append)?;
                self.pos_of_prev_run = self.tex.len();
                if is_calc {
                    self.pop_rpn_tokens(4);
                    self.push_rpn(4, "return");
                }
                self.tex.push_str(&self.token.output);
                self.tex.push(' ');
            }

            Tt::Keyword => {
                self.pop_tex_tokens(1, true)?;
                self.pos_of_prev_run = self.tex.len();
                if is_calc {
                    self.pop_rpn_tokens(2);
                }
                self.tex.push_str(&self.token.output);
                self.tex.push(' ');
            }

            Tt::Logic => {
                self.pop_tex_tokens(1, self.ok_to_append)?;
                if is_calc {
                    self.rpn.push_str(self.token_sep);
                }
                self.pop_rpn_tokens(4);
                let input = self.token.input.clone();
                let is_if_or_otherwise = input == "if" || input == "otherwise";
                let token_sep = self.token_sep;
                let di = self
                    .delims
                    .len()
                    .checked_sub(1)
                    .ok_or_else(|| err("unbalanced delimiters"))?;
                if is_if_or_otherwise
                    && self.delims[di].delim_type == DelimType::Paren
                    && self.delims[di].name == "{"
                {
                    // The enclosing braces are a CASES expression.
                    let d = &mut self.delims[di];
                    d.delim_type = DelimType::Cases;
                    d.close = "\\end{cases}".into();
                    d.open = "\\begin{cases}".into();
                    // For lazy evaluation, the expressions move after the conditions.
                    // Temporarily change the token separator.
                    if is_calc && token_sep == NBSP && input == "if" {
                        let rp = d.rpn_pos.min(self.rpn.len());
                        self.rpn =
                            format!("{}{}", &self.rpn[..rp], self.rpn[rp..].replace(NBSP, "§"));
                    }
                }
                let is_cases = self.delims[di].delim_type == DelimType::Cases;
                if is_cases && is_if_or_otherwise {
                    self.tex.push_str(&format!("& \\text{{{input}}}~ "));
                } else {
                    self.tex.push_str(&self.token.output);
                }
                if is_calc {
                    if is_cases && is_if_or_otherwise {
                        // The end of an expression in an If expression.
                        let rpn = std::mem::take(&mut self.rpn);
                        self.rpn =
                            set_up_if(rpn, &input, &mut self.expr_stack, &mut self.delims[di]);
                        self.token_sep = NBSP;
                    } else {
                        self.push_rpn(4, input);
                    }
                }
                self.pos_of_prev_run = self.tex.len();
                self.ok_to_append = true;
            }

            Tt::LeftBracket => self.left_bracket()?,
            Tt::Sep => self.separator()?,
            Tt::RightBracket => self.right_bracket()?,
            Tt::LeftRight => self.left_right()?,

            Tt::Comment => {
                self.pop_tex_tokens(0, true)?;
                self.tex.push_str(&self.token.output);
                self.tex.push(' ');
            }

            _ => {
                if is_calc {
                    self.rpn.push_str(self.token_sep);
                    self.pop_rpn_tokens(rpn_prec(Tt::Ord));
                }
                self.pop_tex_tokens(1, self.ok_to_append)?;
                self.tex_stack.push(Op {
                    prec: 1,
                    pos: self.tex.len(),
                    ttype: Tt::Ord,
                    close_delim: String::new(),
                });
                if is_calc {
                    self.push_rpn(rpn_prec(Tt::Ord), self.token.output.clone());
                }
                self.tex.push_str(&self.token.output);
                self.tex.push(' ');
                self.pos_of_prev_run = self.tex.len();
                self.ok_to_append = true;
            }
        }
        Ok(())
    }

    fn left_bracket(&mut self) -> Result<(), Error> {
        self.pop_tex_tokens(2, self.ok_to_append)?;
        let is_preceded_by_div = self.prev_token.ttype == Tt::Div;
        let mut is_func_paren = false;
        let input = self.token.input.clone();
        let mut item = Op {
            prec: 0,
            pos: self.tex.len(),
            ttype: Tt::LeftBracket,
            close_delim: self.token.close_delim.clone(),
        };

        if (input == "(" || input == "[") && self.prev_token.ttype.lt5() {
            // The delimiters delimit a TeX function's extent. Make them invisible.
            item.close_delim = String::new();
        } else if input == "(" && self.op.ttype == Tt::Binary {
            item.close_delim = String::new();
        } else {
            is_func_paren = (input == "(" || input == "[") && self.prev_token.ttype == Tt::Function;
            self.tex.push_str(&self.token.output);
        }
        let close = item.close_delim.clone();
        self.tex_stack.push(item);

        if self.is_calc {
            while self.rpn_stack.last().is_some_and(|o| o.symbol == ".") {
                let sym = self.pop_rpn()?.symbol;
                self.rpn.push_str(self.token_sep);
                self.rpn.push_str(&sym);
            }
            self.push_rpn(0, js_trim(&self.token.output).to_string());
        }

        let num_args = if self
            .s
            .trim_start_matches(is_js_space)
            .starts_with([')', '}', ']'])
        {
            0
        } else {
            1
        };

        let mut delim = Delim {
            name: input.clone(),
            delim_type: DelimType::Paren,
            is_tall: false,
            open: self.token.output.clone(),
            close,
            num_args,
            num_rows: num_args,
            rpn_pos: self.rpn.len(),
            is_preceded_by_div,
            is_control_word_paren: self.prev_token.ttype.lt5(),
            arg_starts: Vec::new(),
            dep_start: self.dependencies.len(),
        };

        if is_func_paren {
            delim.delim_type = DelimType::Function;
            delim.name = self.pending_function_name.clone();
        } else if self.prev_token.ttype == Tt::Sub {
            delim.delim_type = DelimType::Subscript;
            delim.name = "(".into();
        } else if input == "{" {
            // This may change to a CASES.
            delim.delim_type = DelimType::Paren;
        } else if input == "["
            && (matches!(
                self.prev_token.ttype,
                Tt::Var | Tt::LongVar | Tt::String | Tt::Property
            ) || self.prev_token.input == "]"
                || (self.prev_token.input == ")" && !self.is_preceded_by_space))
        {
            self.rpn.push_str(self.token_sep);
            delim.delim_type = DelimType::Accessor;
        } else {
            // This may change to a MATRIX, but for now it's a paren.
            delim.delim_type = DelimType::Paren;
        }
        self.delims.push(delim);

        self.pending_function_name = String::new();
        self.pos_of_prev_run = self.tex.len();
        self.ok_to_append = false;
        Ok(())
    }

    fn separator(&mut self) -> Result<(), Error> {
        // A comma, a tab or a semicolon. Colons are handled elsewhere.
        self.pop_tex_tokens(1, self.ok_to_append)?;
        self.pos_of_prev_run = self.tex.len();
        let input = self.token.input.clone();
        let n_delims = self.delims.len();
        let follow_nl = self.is_followed_by_space_or_newline;
        {
            let delim = self.top_delim()?;
            if matches!(delim.delim_type, DelimType::Paren | DelimType::Accessor)
                && (input == ";" || input == "\t" || (input == "," && follow_nl))
            {
                delim.delim_type = if delim.delim_type == DelimType::Paren {
                    DelimType::Matrix
                } else {
                    DelimType::Accessor
                };
                let ch = match delim.name.as_str() {
                    "[" => "b",
                    "(" => "p",
                    "{:" => "",
                    "|" => "v",
                    "‖" => "V",
                    _ => "B",
                };
                delim.open = format!("\\begin{{{ch}matrix}}");
                delim.close = format!("\\end{{{ch}matrix}}");
                for i in (1..n_delims).rev() {
                    self.delims[i].is_tall = true;
                }
            }
        }
        let delim_type = self.top_delim()?.delim_type;
        if self.is_calc {
            if self.prev_token.ttype == Tt::LeftBracket && delim_type == DelimType::Accessor {
                self.rpn.push_str("®0/1");
            }
            self.rpn.push_str(self.token_sep);
            self.pop_rpn_tokens(1);
        }
        if matches!(
            delim_type,
            DelimType::Matrix | DelimType::Cases | DelimType::Environment
        ) && input == ","
        {
            self.token.output = " & ".into();
        }
        if input == "," && delim_type == DelimType::Subscript {
            self.tex.push(',');
        } else {
            self.tex.push_str(&self.token.output);
            self.tex.push(' ');
        }

        if self.is_calc {
            if self.delims.len() == 1 {
                if input == "," {
                    self.num_free_commas += 1; // an item in a tuple
                }
            } else {
                let token_sep = self.token_sep;
                let next_is_close_bracket = self.s.starts_with(']');
                let di = self.delims.len() - 1;
                if input == ";" {
                    self.delims[di].num_rows += 1;
                    if self.delims[di].delim_type == DelimType::Cases {
                        // We're about to begin an expression inside an If expression.
                        self.token_sep = "§";
                    }
                }
                if self.delims[di].num_rows == 1 {
                    if (input == "," || input == "\t") && next_is_close_bracket {
                        self.rpn.push_str("®0/1");
                    }
                    if input == ","
                        && self.delims[di].delim_type == DelimType::Function
                        && self.delims[di].num_args == 2
                        && self.delims[di].name == "plot"
                    {
                        // The literal function of a plot() statement inside draw().
                        let a = char_offset(&self.rpn, self.delims[di].rpn_pos, 5);
                        let mut body = self.rpn[a..].to_string();
                        drop_last_char(&mut body);
                        self.rpn = format!(
                            "{}\"{}\"{}",
                            &self.rpn[..a],
                            body.replace(NBSP, "§"),
                            token_sep
                        );
                    }
                }
                self.delims[di].num_args += 1;
                let at = (self.rpn.len(), self.dependencies.len());
                self.delims[di].arg_starts.push(at);
            }
        }
        self.ok_to_append = true;
        Ok(())
    }

    fn right_bracket(&mut self) -> Result<(), Error> {
        self.pop_tex_tokens(0, true)?;
        let mut top = self
            .delims
            .pop()
            .ok_or_else(|| err("unbalanced delimiters"))?;

        if top.delim_type == DelimType::Paren
            && !top.is_control_word_paren
            && top.close != self.token.output
        {
            // Enable unmatched delims, such as (1.2] or |ϕ⟩
            let n = utf16_len(&top.close);
            self.tex = if n == 0 {
                // JS: tex.slice(0, -0) is the empty string.
                self.token.output.clone()
            } else {
                let keep = utf16_len(&self.tex).saturating_sub(n);
                let mut t: String = take_utf16(&self.tex, keep).to_string();
                t.push_str(&self.token.output);
                t
            };
        }

        if top.is_tall && self.delims.len() > 1 {
            self.top_delim()?.is_tall = true;
        }

        if self.is_calc {
            while self.rpn_stack.last().is_some_and(|o| o.prec > 0) {
                let sym = self.pop_rpn()?.symbol;
                self.rpn.push_str(self.token_sep);
                self.rpn.push_str(&sym);
            }
            // Only when the last row has no condition of its own (`{a if c; b}`; each row counts its
            // value and its condition): with one
            // (`{a if c; b if d}`) Hurmet added an `otherwise` anyway and lost the last
            // comparison (ADR-0025).
            if top.delim_type == DelimType::Cases
                && self.prev_token.input != "otherwise"
                && top.num_args < 2 * top.num_rows
            {
                // "otherwise" is optional. Run setUpIf as if it were present, with the
                // separator a Logic token pushes first (Hurmet didn't, so the value lost its
                // last character: `{1 if c; 25}` gave `®25/`).
                self.rpn.push_str(self.token_sep);
                let rpn = std::mem::take(&mut self.rpn);
                self.rpn = set_up_if(rpn, "otherwise", &mut self.expr_stack, &mut top);
                self.token_sep = NBSP;
            }
            let rpn_op = self.rpn_stack.pop();
            let num_args = top.num_args;
            let num_rows = top.num_rows;
            let num_cols = js_number(num_args as f64 / num_rows as f64);
            let sep = self.token_sep;
            let first_sep = if num_args == 0 { "" } else { sep };

            'sw: {
                match top.delim_type {
                    DelimType::Function => {
                        let mut symbol = self.pop_rpn()?.symbol;
                        if CALCULUS_FUNCTIONS.contains(&symbol.as_str()) {
                            self.bind_variable(&top, &symbol)?;
                        } else if symbol == "ode" {
                            self.bind_ode(&top)?;
                        } else if symbol == "poisson" {
                            // poisson(f, x, x0, x1, y, y0, y1, left, right, bottom, top[, tolerance]).
                            self.bind_spec(&top, "poisson", &[0, 7, 8, 9, 10], &[1, 4], 11, "poisson(0, x, 0 'm', 1 'm', y, 0 'm', 1 'm', fixed(0 '°C'), fixed(0 '°C'), fixed(0 '°C'), fixed(100 '°C'))")?;
                        } else if symbol == "wave" {
                            // wave(c, x, x0, x1, t, t1, u0, v0, left, right[, tolerance]).
                            self.bind_spec(&top, "wave", &[0, 6, 7, 8, 9], &[1, 4], 10, "wave(c, x, 0 'm', L, t, 0.05 's', u_0, 0 'm/s', fixed(0 'm'), free())")?;
                        } else if symbol == "heat" {
                            // heat(α, x, x0, x1, t, t1, T0, left, right[, tolerance]): α, the
                            // start and the two ends may depend on x and t (ADR-0048 stage 2).
                            self.bind_spec(&top, "heat", &[0, 6, 7, 8], &[1, 4], 9, "heat(α, x, 0 'm', L, t, 600 's', 20 '°C', fixed(80 '°C'), insulated())")?;
                        } else if symbol == "symbolic" {
                            self.quote_argument(&top)?;
                        }
                        let ends_bang = self.rpn.ends_with(&format!("{sep}!"));
                        if num_args == 2 {
                            match symbol.as_str() {
                                "log" => symbol = "logn".into(),
                                "round" => symbol = "roundn".into(),
                                "atan" => symbol = "atan2".into(),
                                "plot" => {
                                    let a = char_offset(&self.rpn, 0, 6);
                                    self.rpn = format!(
                                        "{}\"{}\"",
                                        &self.rpn[..a],
                                        self.rpn[a..].replace(NBSP, "§")
                                    );
                                }
                                _ => {}
                            }
                        } else if symbol == "log" && ends_bang {
                            drop_last_char(&mut self.rpn);
                            self.rpn.push_str("lfact");
                            break 'sw;
                        } else if symbol == "isnan" && num_args == 1 {
                            // Mark the start of the argument so the evaluator can catch its error.
                            let rp = top.rpn_pos.min(self.rpn.len());
                            let arg = self.rpn[rp..].to_string();
                            let marked = if arg.starts_with(sep) {
                                format!("{sep}{ISNAN_MARKER}{arg}")
                            } else {
                                format!("{ISNAN_MARKER}{sep}{arg}")
                            };
                            self.rpn.truncate(rp);
                            self.rpn.push_str(&marked);
                        }
                        let tail = if symbol.ends_with('^')
                            || BUILT_IN_FUNCTIONS.contains(&symbol.as_str())
                        {
                            format!("{first_sep}{symbol}")
                        } else if BUILT_IN_REDUCER_FUNCTIONS.contains(&symbol.as_str()) {
                            format!("{first_sep}{symbol}{sep}{num_args}")
                        } else {
                            format!("{first_sep}function{sep}{symbol}{sep}{num_args}")
                        };
                        self.rpn.push_str(&tail);
                    }
                    DelimType::Accessor => {
                        self.rpn.push_str(&format!("{first_sep}[]{sep}{num_args}"));
                    }
                    DelimType::Matrix => {
                        self.rpn
                            .push_str(&format!("{first_sep}matrix{sep}{num_rows}{sep}{num_cols}"));
                    }
                    DelimType::Cases => {
                        self.token_sep = NBSP;
                        let sep = NBSP;
                        self.rpn
                            .push_str(&format!("{sep}cases{sep}{num_rows}{sep}"));
                        for e in self.expr_stack.drain(..) {
                            self.rpn.push_str(&e);
                        }
                        drop_last_char(&mut self.rpn);
                    }
                    DelimType::VectorFromRange => {
                        self.rpn.push_str(&format!("{sep}matrix{sep}1{sep}1"));
                    }
                    DelimType::Distrib => {}
                    _ => {
                        if num_args == 0 && top.open == "[" {
                            // An empty matrix.
                            self.rpn.push_str(&format!("matrix{sep}0{sep}0"));
                        } else if num_args == 1 && top.open == "[" {
                            self.rpn.push_str(&format!("{sep}matrix{sep}1{sep}1"));
                        }
                        let rpn_op = rpn_op.ok_or_else(|| err("RPN operator stack underflow"))?;
                        if rpn_op.symbol == "\\lfloor" {
                            self.rpn.push_str(&format!("{sep}⎿⏌"));
                        }
                        if rpn_op.symbol == "\\lceil" {
                            self.rpn.push_str(&format!("{sep}⎾⏋"));
                        }
                    }
                }
            }
            let implicit = (self.token.input == ")"
                && !(top.delim_type == DelimType::Function
                    && self.s.starts_with('[')
                    && !self.is_followed_by_space)
                && next_char_is_factor(self.s, Tt::RightBracket, self.is_followed_by_space))
                || (self.token.input == "]" && self.s.starts_with('('))
                || (top.delim_type == DelimType::Matrix && self.s.starts_with('['));
            if implicit && self.is_calc && !self.after_sum_bound() {
                let kind = if self.is_followed_by_space {
                    ImpliedKind::Space
                } else {
                    ImpliedKind::Adjacent
                };
                self.implied_product(kind)?;
            }
            if implicit {
                // Implicit multiplication between parens, as in (2)(3).
                self.rpn.push_str(self.token_sep);
                self.pop_rpn_tokens(rpn_prec(Tt::Mult));
                self.push_rpn(rpn_prec(Tt::Mult), "⌧");
                self.is_followed_by_space = false;
                self.token = Token::new("⌧", "⌧", Tt::Mult);
            }
        }
        self.pos_of_prev_run = self.tex.len();
        self.ok_to_append = self.op.ttype != Tt::Binary;
        Ok(())
    }

    fn left_right(&mut self) -> Result<(), Error> {
        // "|" or "‖", as in |x|, ‖M‖, P(A|B), {x|x ∈ℝ}, |ϕ⟩
        self.pop_tex_tokens(1, self.ok_to_append)?;
        let bar = if self.token.input == "|" { "|" } else { "‖" };
        let is_right_delim = self.tex_stack.last().is_some_and(|t| {
            t.ttype == Tt::LeftRight || t.close_delim == "\u{27E9}" || t.close_delim == "\\right."
        });
        let (top_type, top_name) = {
            let d = self.top_delim()?;
            (d.delim_type, d.name.clone())
        };
        if is_right_delim {
            if top_type != DelimType::Matrix {
                self.top_delim()?.close = bar.into();
                if let Some(t) = self.tex_stack.last_mut() {
                    t.close_delim = bar.into();
                }
            }
            self.pop_tex_tokens(0, self.ok_to_append)?;
            self.delims.pop();
            if self.is_calc {
                while self.rpn_stack.last().is_some_and(|o| o.prec > 0) {
                    let sym = self.pop_rpn()?.symbol;
                    self.rpn.push_str(self.token_sep);
                    self.rpn.push_str(&sym);
                }
                let sym = self.pop_rpn()?.symbol;
                self.rpn.push_str(self.token_sep);
                self.rpn.push_str(&sym);
            }
            self.ok_to_append = self.op.ttype != Tt::Binary;
        } else if top_type == DelimType::Paren && top_name == "{" {
            self.tex.push_str("\\mid ");
            self.pos_of_prev_run = self.tex.len();
            self.ok_to_append = true;
        } else {
            // A left delimiter.
            self.tex_stack.push(Op {
                prec: 0,
                pos: self.tex.len(),
                ttype: Tt::LeftRight,
                close_delim: bar.into(),
            });
            self.delims.push(Delim {
                name: self.token.input.clone(),
                delim_type: DelimType::Paren,
                is_tall: false,
                open: bar.into(),
                close: bar.into(),
                num_args: 1,
                num_rows: 1,
                rpn_pos: self.rpn.len(),
                is_preceded_by_div: self.prev_token.ttype == Tt::Div,
                is_control_word_paren: false,
                arg_starts: Vec::new(),
                dep_start: self.dependencies.len(),
                });
            if self.is_calc {
                self.push_rpn(0, self.token.output.clone());
            }
            self.tex.push_str(bar);
            self.pos_of_prev_run = self.tex.len();
            self.ok_to_append = false;
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Output, Error> {
        // (The remaining close delimiters were popped by `parse_at_depth`.)

        let mut index_variables: Vec<String> = Vec::new();
        if self.is_calc {
            while let Some(op) = self.rpn_stack.pop() {
                self.rpn.push_str(self.token_sep);
                self.rpn.push_str(&op.symbol);
            }
            while let Some(c) = SUM_RE.captures(&self.rpn) {
                // A ∑_(i=0)^n … term. Edit the index variable and the local RPN.
                let whole = c.get(0).map_or(0..0, |m| m.range());
                index_variables.push(c[1].to_string());
                let replacement = format!(
                    "\"{}\"{}{}{}\"{}\"\u{a0}∑",
                    &c[1],
                    &c[2],
                    &c[3],
                    self.token_sep,
                    c[4].replace(NBSP, "§")
                );
                self.rpn.replace_range(whole, &replacement);
            }
            if self.num_free_commas > 0 {
                let sep = self.token_sep;
                self.rpn
                    .push_str(&format!("{sep}tuple{sep}{}", self.num_free_commas + 1));
            }
            // Close each 〖 variable marker with 〗, unless it is a method call.
            let mut start = 0;
            while let Some(m) = VAR_RE.find_at(&self.tex, start) {
                let second = m.as_str()['〖'.len_utf8()..].chars().next().unwrap_or(' ');
                let (m_start, m_end) = (m.start(), m.end());
                if "¨ˆˉ˙˜".contains(second) {
                    start = m_end;
                    continue;
                }
                if self.tex[m_end..].starts_with('(') {
                    // A method, not a data index. Delete the 〖.
                    self.tex
                        .replace_range(m_start..m_start + '〖'.len_utf8(), "");
                    // JS keeps lastIndex, which now points one char past the match end.
                    let new_end = m_end - '〖'.len_utf8();
                    start = next_char_boundary(&self.tex, new_end);
                } else {
                    self.tex.insert(m_end, '〗');
                    start = m_end;
                }
            }
        }

        let mut tex = collapse_spaces(&self.tex);
        tex = delete_spaces_before_right_delims(&tex);
        tex.truncate(tex.trim_end_matches(is_js_space).len());
        // A sum's index is its own (ADR-0047 §3): not a dependency from the first `∑` on (Hurmet
        // listed it, so a document's own `i` became a dependency), and the echo shows its name.
        if let Some(start) = self.sum_dep_start {
            let start = start.min(self.dependencies.len());
            let mut kept = self.dependencies[..start].to_vec();
            kept.extend(self.dependencies[start..].iter().filter(|d| !index_variables.contains(d)).cloned());
            self.dependencies = kept;
        }
        for v in &index_variables {
            tex = tex.replace(&format!("〖{v}〗"), v);
        }
        if self.is_calc && CALCULUS_FUNCTIONS.iter().chain(&["symbolic"]).any(|f| tex.contains(&format!("\\operatorname{{{f}}}"))) {
            tex = calculus_tex(&tex);
        }
        if self.must_align {
            let pos = tex.find('=').unwrap_or(0);
            tex = format!(
                "\\begin{{aligned}}{}&{}\\end{{aligned}}",
                &tex[..pos],
                &tex[pos..]
            );
        }
        Ok(Output {
            tex,
            rpn: self.rpn,
            dependencies: self.dependencies,
        })
    }
}

fn rpn_prec_of_sup() -> i32 {
    rpn_prec(Tt::Sup)
}

fn starts_with_atop_space(s: &str) -> bool {
    s.strip_prefix("\\atop")
        .is_some_and(|r| r.starts_with(is_js_space))
}

/// Byte offset of `base + n` chars (JS `rpnPos + n`).
fn char_offset(s: &str, base: usize, n: usize) -> usize {
    let mut p = base.min(s.len());
    for _ in 0..n {
        p = next_char_boundary(s, p);
    }
    p
}

fn take_utf16(s: &str, n: usize) -> &str {
    let rest = skip_utf16(s, n);
    &s[..s.len() - rest.len()]
}

/// `/ {2,}/g` → " "
fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for c in s.chars() {
        if c == ' ' {
            if !prev_space {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(c);
            prev_space = false;
        }
    }
    out
}

/// `/\s+(?=[_^'!)}\]〗])/g` → ""
fn delete_spaces_before_right_delims(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pending = String::new();
    for c in s.chars() {
        if is_js_space(c) {
            pending.push(c);
        } else {
            if !matches!(c, '_' | '^' | '\'' | '!' | ')' | '}' | ']' | '〗') {
                out.push_str(&pending);
            }
            pending.clear();
            out.push(c);
        }
    }
    out.push_str(&pending);
    out
}

pub(crate) fn parse(
    input: &str,
    formats: &Formats,
    is_calc: bool,
    in_real_time: bool,
    sheet_name: &str,
) -> Result<Output, Error> {
    parse_at_depth(input, formats, is_calc, in_real_time, sheet_name, 0)
}

fn parse_at_depth(
    input: &str,
    formats: &Formats,
    is_calc: bool,
    in_real_time: bool,
    sheet_name: &str,
    depth: usize,
) -> Result<Output, Error> {
    // Trim leading white space (except \n, \t, nbsp) and trailing white space.
    let s = trim_leading_space(input);
    let s = s.trim_end_matches(is_js_space);
    let mut p = Parser {
        implied: implied_mode(),
        products: Vec::new(),
        input,
        calls: Vec::new(),
        pop_at: 0,
        exact: true,
        num_against_name: false,
        token_start: 0,
        origin: input.as_ptr() as usize,
        origin_len: input.len(),
        depth,
        formats,
        is_calc,
        in_real_time,
        sheet_name,
        s,
        tex: String::new(),
        rpn: String::new(),
        token: start_token(),
        prev_token: start_token(),
        dependencies: Vec::new(),
        sum_dep_start: None,
        must_align: false,
        pos_of_prev_run: 0,
        is_preceded_by_space: false,
        is_followed_by_space: false,
        is_followed_by_space_or_newline: false,
        followed_by_factor: false,
        op: Op {
            prec: i32::MIN,
            pos: 0,
            ttype: Tt::Start,
            close_delim: String::new(),
        },
        tex_stack: Vec::new(),
        rpn_stack: Vec::new(),
        delims: vec![Delim::base()],
        ok_to_append: true,
        pending_function_name: String::new(),
        token_sep: NBSP,
        expr_stack: Vec::new(),
        num_free_commas: 0,
        unit_number: String::new(),
        pos_arrow: 0,
    };
    p.run()?;
    // Pop all the remaining close delimiters, closing any call still open at the end.
    p.pop_at = p.origin_len;
    p.pop_tex_tokens(0, true)?;
    if p.implied && is_calc {
        let parse = ImpliedParse {
            input: input.to_string(),
            products: std::mem::take(&mut p.products),
            exact: p.exact,
        };
        if depth == 0 {
            IMPLIED.with(|c| {
                if let Some(v) = c.borrow_mut().as_mut() {
                    v.push(parse);
                }
            });
        } else if !parse.products.is_empty() {
            // An inner parse (a function's exponent): its offsets aren't the outer text's.
            IMPLIED.with(|c| {
                if let Some(v) = c.borrow_mut().as_mut() {
                    v.push(ImpliedParse { exact: false, ..parse });
                }
            });
        }
    }
    p.finish()
}
