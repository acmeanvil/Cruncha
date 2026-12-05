// SPDX-License-Identifier: GPL-3.0-or-later
//! ADR-0052 §1: every symbol the backslash completion and the Symbols palette insert is
//! something Cruncha reads where it says: a Greek letter as a name, a unit's text as a unit,
//! an operator or script in its example calc. Entries without an example say they are text only.

use cruncha_eval::{Options, UnitAware, Vars, calculate};
use cruncha_lang::symbols::{Group, SYMBOLS, TEXT_ONLY};
use cruncha_units::{Currencies, unit_from_name};

#[test]
fn every_symbol_reads_as_its_group_says() {
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    let mut failures = Vec::new();
    for s in SYMBOLS {
        let mut vars = Vars::new();
        calculate("x = 3", &mut vars, &opts);
        match s.group {
            Group::GreekLower | Group::GreekUpper if s.note.contains("built-in") => {}
            Group::GreekLower | Group::GreekUpper => {
                let r = calculate(&format!("{} = 2", s.text), &mut vars, &opts);
                let back = calculate(&format!("y = {} = ?", s.text), &mut vars, &opts);
                if r.contains("Error") || !back.ends_with("= 2") {
                    failures.push(format!("\\{}: {r} / {back}", s.name));
                }
            }
            Group::Units => {
                if let Err(e) = unit_from_name(s.example, &Currencies::new()) {
                    failures.push(format!("\\{} ({}): {e}", s.name, s.example));
                }
                if !s.example.contains(s.text) {
                    failures.push(format!("\\{}: the example {} doesn't use {}", s.name, s.example, s.text));
                }
            }
            _ if s.example.is_empty() => {
                if !s.note.starts_with("text only") {
                    failures.push(format!("\\{}: no example, and the note doesn't say text only", s.name));
                }
            }
            _ => {
                let r = calculate(&format!("{} = ?", s.example).replace("x₀ = 1 = ?", "x₀ = 1"), &mut vars, &opts);
                if r.contains("Error") || !s.example.contains(s.text) {
                    failures.push(format!("\\{}: {r}", s.name));
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    assert!(SYMBOLS.iter().any(|s| s.note == TEXT_ONLY));
}
