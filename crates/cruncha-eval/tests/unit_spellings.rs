// SPDX-License-Identifier: GPL-3.0-or-later
//! ADR-0052 §2: units typed in ASCII (`degC`, `degF`, `um`, `kohm`) read as the units they spell
//! and are shown as their symbols, in a quantity, a result and a chart.

use cruncha_eval::{Options, UnitAware, Vars, calculate, evaluate, prepare};

fn line(src: &str, opts: &Options) -> String {
    let st = prepare(src, opts).unwrap();
    evaluate(&st, &Vars::new(), opts).tex
}

#[test]
fn the_display_table_is_the_units_table() {
    assert_eq!(cruncha_lang::hurmet::UNIT_SPELLINGS, cruncha_units::ASCII_SPELLINGS);
}

#[test]
fn ascii_units_read_and_show_as_symbols() {
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    let mut vars = Vars::new();
    calculate("T = 20 'degC'", &mut vars, &opts);
    assert_eq!(calculate("t = T = ?? degF", &mut vars, &opts), "t = T = 68 degF");
    assert_eq!(calculate("t = T = ?? °F", &mut vars, &opts), "t = T = 68 °F");
    let tex = line("T = 20 'degC' + 5 'Δ°C' = ?? degF", &opts);
    assert!(tex.contains("°C") && tex.contains("°F") && !tex.contains("degC"), "{tex}");
    let tex = line("R = 4.7 'kohm' × 1 = ?? ohm", &opts);
    assert!(tex.contains("kΩ") && tex.contains("4,700"), "{tex}");
    let tex = line("d = 5 'um' × 2 = ?? um", &opts);
    assert!(tex.contains("µm") && !tex.contains("{um}"), "{tex}");
}
