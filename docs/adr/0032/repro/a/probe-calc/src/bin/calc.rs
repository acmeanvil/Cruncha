// Reviewer A probe: evaluate calc statements as the app does (always unit-aware).
// Usage: calc <file> [separators]. Lines are statements; a blank line starts a new document;
// `#` lines are comments; `!format f2` sets the starting format (the app's NumberFormat).
use cruncha_eval::{Options, UnitAware, Vars, evaluate, prepare};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&args[1]).unwrap();
    let mut opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    if let Some(s) = args.get(2) { opts.formats.decimal_format = s.clone(); }
    let mut vars = Vars::new();
    vars.set_format("h15");
    for l in text.lines() {
        let l = l.trim_end();
        if l.is_empty() { vars = Vars::new(); vars.set_format("h15"); println!(); continue; }
        if l.starts_with('#') { println!("{l}"); continue; }
        if let Some(f) = l.strip_prefix("!format ") { vars.set_format(f.trim()); continue; }
        let l = &l.replace("\\n", "\n");
        match prepare(l, &opts) {
            Err(e) => println!("{l}\n    PREPARE ERROR: {e}"),
            Ok(stmt) => {
                let out = evaluate(&stmt, &vars, &opts);
                let check = out.check.map(|c| format!("  [check: {c}]")).unwrap_or_default();
                match &out.error {
                    Some(e) => println!("{l}\n    ERROR: {e}{check}"),
                    None => println!("{l}\n    => {}{check}", out.result),
                }
                if std::env::var("TEX").is_ok() { println!("    tex: {}", out.tex); }
                if std::env::var("NAMES").is_ok() { println!("    defines {:?} reads {:?}", stmt.defines, stmt.reads); }
                for (n, v) in out.values { vars.insert(n, v); }
            }
        }
    }
}
