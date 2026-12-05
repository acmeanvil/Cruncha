// SPDX-License-Identifier: GPL-3.0-or-later
//! Check a materials library (ADR-0051 §6): every calc each material inserts evaluates, curves'
//! x increases, sources exist; `--builtin` also checks every source's licence.
//!
//!   cargo run -p cruncha-templates --example check-materials -- [--builtin] <file>
use cruncha_templates::materials;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let builtin = args.iter().any(|a| a == "--builtin");
    let Some(path) = args.iter().find(|a| !a.starts_with("--")) else {
        eprintln!("usage: check-materials [--builtin] <file>");
        std::process::exit(2);
    };
    let lib = match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| materials::parse(&t)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{path}: {e}");
            std::process::exit(1);
        }
    };
    let problems = materials::validate(&lib, builtin);
    for p in &problems {
        println!("{p}");
    }
    println!("{}: {} materials, {} sources, {} problems", lib.library.title, lib.materials.len(), lib.sources.len(), problems.len());
    if !problems.is_empty() {
        std::process::exit(1);
    }
}
