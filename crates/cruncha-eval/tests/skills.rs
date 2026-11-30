// SPDX-License-Identifier: GPL-3.0-or-later
//! The agent skills (`skills/*/SKILL.md`) are the agent-facing spec of the calc language
//! (ADR-0032 pattern 6: a promise names the test that keeps it). Their calc examples are
//! evaluated here, unit-aware as in the app, so a skill can't drift from the engine:
//!
//! - every top-level ```` ```calc ```` fence (one per skill, in order, sharing the skill's
//!   names) must evaluate without an error, and each `@test` in it must pass. A fence is one
//!   statement when it is a `function … end` or a data-frame literal; otherwise each line is
//!   one, and `>` lines (a group's step descriptions) are skipped. Fences inside a longer fence
//!   (the template example in `cruncha-templates`, checked by that crate's tests) are not read;
//! - every row of a table headed `| Calc | Result |`: the calc (a code span) gives exactly the
//!   result (a code span: the text after its last ` = `), or, when the cell reads
//!   ``error: `text` ``, an error whose message contains that text.

use cruncha_eval::{Options, UnitAware, Vars, evaluate, prepare};
use std::path::PathBuf;

fn skills() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../skills");
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).expect("skills/") {
        let p = e.unwrap().path().join("SKILL.md");
        if p.exists() {
            out.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap()));
        }
    }
    out.sort();
    assert!(out.len() >= 6, "found {} skills", out.len());
    out
}

/// What one statement gave: its result text, or its error.
fn run(src: &str, vars: &mut Vars, opts: &Options) -> Result<(String, Option<bool>), String> {
    let stmt = prepare(src, opts).map_err(|e| e.to_string())?;
    let out = evaluate(&stmt, vars, opts);
    for (name, value) in out.values {
        vars.insert(name, value);
    }
    match out.error {
        Some(e) => Err(e),
        None => Ok((out.result, out.check)),
    }
}

/// The code spans of a table cell (`a`, `b` → ["a", "b"]).
fn spans(cell: &str) -> Vec<String> {
    cell.split('`').enumerate().filter(|(i, _)| i % 2 == 1).map(|(_, s)| s.to_string()).collect()
}

enum Item {
    Fence(Vec<String>),
    Row { calc: String, want: String, error: bool },
}

/// The fences and example rows of one skill, in order.
fn items(text: &str) -> Vec<Item> {
    let mut items = Vec::new();
    let mut outer: Option<usize> = None; // the backtick count of an open non-calc fence
    let mut calc: Option<Vec<String>> = None;
    let mut in_examples = false;
    for line in text.lines() {
        let t = line.trim_start();
        let ticks = t.chars().take_while(|&c| c == '`').count();
        if let Some(body) = calc.as_mut() {
            if ticks == 3 && t.trim() == "```" {
                items.push(Item::Fence(std::mem::take(body)));
                calc = None;
            } else {
                body.push(line.to_string());
            }
            continue;
        }
        if let Some(n) = outer {
            if ticks == n && t[n..].trim().is_empty() {
                outer = None;
            }
            continue;
        }
        if ticks >= 3 {
            if ticks == 3 && t[3..].starts_with("calc") {
                calc = Some(Vec::new());
            } else {
                outer = Some(ticks);
            }
            continue;
        }
        let cells: Vec<&str> = t.trim().trim_matches('|').split('|').map(str::trim).collect();
        if t.starts_with('|') && cells.len() == 2 && cells[0] == "Calc" && cells[1] == "Result" {
            in_examples = true;
            continue;
        }
        if in_examples {
            if !t.starts_with('|') {
                in_examples = false;
                continue;
            }
            if cells[0].starts_with("---") {
                continue;
            }
            let calc = spans(cells[0]);
            let want = spans(cells[1]);
            assert!(calc.len() == 1 && want.len() == 1, "an example row needs one code span per cell: {line}");
            items.push(Item::Row { calc: calc[0].clone(), want: want[0].clone(), error: cells[1].starts_with("error:") });
        }
    }
    assert!(calc.is_none() && outer.is_none(), "an unclosed fence");
    items
}

fn statements(body: &[String]) -> Vec<String> {
    let text = body.join("\n");
    if text.trim_start().starts_with("function") || text.contains("``") {
        return vec![text];
    }
    body.iter().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with('>')).map(str::to_string).collect()
}

#[test]
fn every_calc_example_in_the_skills_evaluates() {
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    let mut failures = Vec::new();
    let mut counted = 0;
    for (path, text) in skills() {
        let mut vars = Vars::new();
        for item in items(&text) {
            match item {
                Item::Fence(body) => {
                    for s in statements(&body) {
                        counted += 1;
                        match run(&s, &mut vars, &opts) {
                            Err(e) => failures.push(format!("{path}: `{s}` is an error: {e}")),
                            Ok((_, Some(false))) => failures.push(format!("{path}: `{s}` fails")),
                            Ok(_) => {}
                        }
                    }
                }
                Item::Row { calc, want, error } => {
                    counted += 1;
                    match (run(&calc, &mut vars, &opts), error) {
                        (Err(e), true) if e.contains(&want) => {}
                        (Err(e), _) => failures.push(format!("{path}: `{calc}` gave the error `{e}`, expected `{want}`")),
                        (Ok((r, _)), true) => failures.push(format!("{path}: `{calc}` gave `{r}`, expected an error with `{want}`")),
                        (Ok((r, check)), false) => {
                            let got = r.rsplit(" = ").next().unwrap_or_default().trim().to_string();
                            if got != want || check == Some(false) {
                                failures.push(format!("{path}: `{calc}` gave `{r}`, expected `{want}`"));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    // The calc skill's examples table alone has more than this; a parser that finds nothing fails.
    assert!(counted >= 20, "only {counted} examples found");
}
