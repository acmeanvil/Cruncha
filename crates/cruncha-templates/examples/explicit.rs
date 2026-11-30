// SPDX-License-Identifier: GPL-3.0-or-later
//! Make every implied product in Markdown files explicit (ADR-0035 §8): each fenced `calc`
//! block is rewritten by `cruncha_eval::explicit_products`, nothing else in the file changes.
//! For a template (`.cruncha.md`), the calcs are evaluated in order before and after, the
//! old text with Hurmet's implied multiplication and the new one without, and any result that
//! differs is reported.
//!
//! With `--spans`, calc statements written inline are rewritten too: a Markdown code span
//! (`` `M = w L^2/8 = ?? kip·ft` ``) or a quoted string in Rust or JSON (`"x = a b = ?"`)
//! that holds a statement (`= ?`, `= ??`, `= @`, `= %`, `@test`), outside the calc fences.
//! A string with a backslash escape is listed, not rewritten.
//!
//! ```sh
//! cargo run -p cruncha-templates --example explicit -- [--write] [--spans] <file>…
//! ```

use cruncha_eval::{Options, UnitAware, Vars, evaluate, explicit_products_checked, hurmet_outcome, prepare};
use cruncha_templates::Cell;

fn opts() -> Options {
    Options { unit_aware: UnitAware::Always, ..Options::default() }
}

/// The byte ranges of the bodies of ```` ```calc ```` (or `~~~calc`) fences.
fn calc_blocks(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut pos = 0;
    let mut open: Option<(String, usize)> = None;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        match &open {
            None => {
                let fence: String = t.chars().take_while(|c| *c == '`' || *c == '~').collect();
                if fence.len() >= 3 && t[fence.len()..].trim_start().starts_with("calc") {
                    open = Some((fence, pos + line.len()));
                }
            }
            Some((fence, start)) => {
                if t.trim_end() == fence.as_str() {
                    out.push((*start, pos));
                    open = None;
                }
            }
        }
        pos += line.len();
    }
    out
}

/// Each calc's outcome (error, check, value displays), evaluated in order: the old text in
/// Hurmet's reading, or the new one.
type Outcome = (Option<String>, Option<bool>, Vec<(String, String)>);
fn results(text: &str, old: bool) -> Option<Vec<Outcome>> {
    let t = cruncha_templates::parse(text).ok()?;
    let o = opts();
    let mut vars = Vars::new();
    let mut out = Vec::new();
    for c in &t.cells {
        let Cell::Calc { source, .. } = c else { continue };
        out.push(hurmet_outcome(source, &vars, &o, old));
        let run = || prepare(source, &o).map(|st| evaluate(&st, &vars, &o).values).unwrap_or_default();
        let values = if old { cruncha_lang::hurmet::with_implied(run).0 } else { run() };
        for (n, v) in values {
            vars.insert(n, v);
        }
    }
    Some(out)
}

/// The variables of the template's calcs in order, in Hurmet's reading, before each calc.
fn vars_before(text: &str) -> Vec<(String, Vars)> {
    let Ok(t) = cruncha_templates::parse(text) else { return Vec::new() };
    let o = opts();
    let mut vars = Vars::new();
    let mut out = Vec::new();
    for c in &t.cells {
        let Cell::Calc { source, .. } = c else { continue };
        out.push((source.clone(), vars.clone()));
        let run = || prepare(source, &o).map(|st| evaluate(&st, &vars, &o).values).unwrap_or_default();
        for (n, v) in cruncha_lang::hurmet::with_implied(run).0 {
            vars.insert(n, v);
        }
    }
    out
}

/// A string that holds several statements, one per line (a test's little document), is
/// rewritten line by line; a function is one cell.
fn explicit_lines(text: &str) -> cruncha_eval::Explicit {
    if text.trim_start().starts_with("function ") || !text.contains('\n') {
        return cruncha_eval::explicit_products(text, &opts());
    }
    let mut out = cruncha_eval::Explicit { source: String::new(), changes: 0, left: Vec::new() };
    let mut lines = Vec::new();
    for l in text.split('\n') {
        let e = cruncha_eval::explicit_products(l, &opts());
        out.changes += e.changes;
        out.left.extend(e.left);
        lines.push(e.source);
    }
    out.source = lines.join("\n");
    out
}

/// Whether a piece of text is a calc statement worth rewriting.
fn looks_like_calc(t: &str) -> bool {
    let t = t.trim();
    (t.starts_with("@test ")
        || t.contains("= ?")
        || t.contains("= @")
        || t.contains("= %")
        || t.starts_with("function "))
        && (t.contains('=') || t.starts_with("function "))
}

/// Rewrite inline statements (see the module docs) in `text`, outside calc fences: Markdown
/// code spans, or double-quoted strings in other files. (calcs, operators, left)
fn rewrite_spans(f: &str, text: &mut String) -> (usize, usize, usize) {
    let fences = calc_blocks(text);
    let in_fence = |i: usize| fences.iter().any(|(a, b)| i >= *a && i < *b);
    let quote = if f.ends_with(".md") { '`' } else { '"' };
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let (mut n, mut ops, mut left) = (0, 0, 0);
    let bytes: Vec<(usize, char)> = text.char_indices().collect();
    let mut k = 0;
    while k < bytes.len() {
        let (i, c) = bytes[k];
        if c != quote || in_fence(i) || (quote == '"' && k > 0 && bytes[k - 1].1 == '\\') {
            k += 1;
            continue;
        }
        // A run of backticks opens a span closed by the same run (Markdown).
        let mut run = 1;
        while quote == '`' && k + run < bytes.len() && bytes[k + run].1 == '`' {
            run += 1;
        }
        let start = if k + run < bytes.len() { bytes[k + run].0 } else { text.len() };
        let mut j = k + run;
        let mut end = None;
        while j < bytes.len() {
            let (bi, bc) = bytes[j];
            if quote == '"' && bc == '\\' {
                j += 2;
                continue;
            }
            if quote == '"' && bc == '\n' {
                break;
            }
            if bc == quote {
                let mut r = 1;
                while quote == '`' && j + r < bytes.len() && bytes[j + r].1 == '`' {
                    r += 1;
                }
                if r == run {
                    end = Some((bi, j + r));
                    break;
                }
                j += r;
                continue;
            }
            j += 1;
        }
        let Some((stop, next)) = end else {
            k += run;
            continue;
        };
        let body = &text[start..stop];
        if looks_like_calc(body) {
            // A string whose only escapes are \n and \" is unescaped, rewritten, escaped again.
            let simple = body.replace("\\n", "").replace("\\\"", "");
            if quote == '"' && body.contains('\\') && !simple.contains('\\') {
                let plain = body.replace("\\n", "\n").replace("\\\"", "\"");
                let e = explicit_lines(&plain);
                if e.changed() {
                    let back = e.source.replace('"', "\\\"").replace('\n', "\\n");
                    println!("{f}:\n  - {body}\n  + {back}");
                    edits.push((start, stop - start, back));
                    n += 1;
                    ops += e.changes;
                }
                for l in &e.left {
                    println!("{f}: LEFT {l}\n    {body}");
                    left += 1;
                }
            } else if quote == '"' && body.contains('\\') {
                println!("{f}: LEFT (escaped string) {body}");
                left += 1;
            } else {
                let e = cruncha_eval::explicit_products(body, &opts());
                if e.changed() {
                    println!("{f}:\n  - {body}\n  + {}", e.source);
                    edits.push((start, stop - start, e.source));
                    n += 1;
                    ops += e.changes;
                }
                for l in &e.left {
                    println!("{f}: LEFT {l}\n    {body}");
                    left += 1;
                }
            }
        }
        k = next;
    }
    for (at, len, t) in edits.into_iter().rev() {
        text.replace_range(at..at + len, &t);
    }
    (n, ops, left)
}

fn main() {
    let (mut write, mut spans) = (false, false);
    let mut files = Vec::new();
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--write" => write = true,
            "--spans" => spans = true,
            _ => files.push(a),
        }
    }
    let (mut n_files, mut n_calcs, mut n_ops, mut n_left, mut n_diff) = (0, 0, 0, 0, 0);
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{f}: {e}"));
        let mut new = text.clone();
        let mut changed_here = 0;
        let scopes = vars_before(&text);
        for (a, b) in calc_blocks(&text).into_iter().rev() {
            let body = &text[a..b];
            let mut block = body.to_string();
            let mut cursor = 0;
            let mut edits: Vec<(usize, usize, String)> = Vec::new();
            for src in cruncha_prose::calc_statements(body) {
                let Some(at) = body[cursor..].find(src.as_str()) else {
                    println!("{f}: LEFT statement not found in its block\n    {src}");
                    n_left += 1;
                    continue;
                };
                let start = cursor + at;
                cursor = start + src.len();
                if src.starts_with('>') {
                    continue;
                }
                let empty = Vars::new();
                let vars = scopes.iter().find(|(s, _)| *s == src).map_or(&empty, |(_, v)| v);
                let e = explicit_products_checked(&src, vars, &opts());
                for l in &e.left {
                    println!("{f}: LEFT {l}\n    {}", src.replace('\n', "\n    "));
                    n_left += 1;
                }
                if e.changed() {
                    println!("{f}:\n  - {}\n  + {}", src.replace('\n', "\n    "), e.source.replace('\n', "\n    "));
                    edits.push((start, src.len(), e.source.clone()));
                    changed_here += 1;
                    n_ops += e.changes;
                }
            }
            for (at, len, t) in edits.into_iter().rev() {
                block.replace_range(at..at + len, &t);
            }
            new.replace_range(a..b, &block);
        }
        if spans {
            let (n, ops, left) = rewrite_spans(f, &mut new);
            changed_here += n;
            n_ops += ops;
            n_left += left;
        }
        if changed_here == 0 {
            continue;
        }
        n_files += 1;
        n_calcs += changed_here;
        if f.ends_with(".cruncha.md")
            && let (Some(before), Some(after)) = (results(&text, true), results(&new, false))
        {
            for (i, (x, y)) in before.iter().zip(&after).enumerate() {
                if x != y {
                    println!("{f}: VALUE CHANGED at calc {i}: {x:?} -> {y:?}");
                    n_diff += 1;
                }
            }
        }
        if write {
            std::fs::write(f, &new).unwrap();
        }
    }
    println!(
        "{n_files} files, {n_calcs} calcs changed, {n_ops} operators or fractions written, {n_left} left by hand, {n_diff} values changed"
    );
}
