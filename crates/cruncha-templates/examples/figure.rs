// SPDX-License-Identifier: GPL-3.0-or-later

//! Draws a template's figure (ADR-0049) to PNG for checking by eye: the figure as a document
//! prints it, then once with each label highlighted in turn, and on the dark theme.
//!
//! cargo run -p cruncha-templates --example figure -- [--out <dir>] <file.cruncha.md>…

use cruncha_templates::figure::{self, DARK, PRINT, Palette};

const FONTS: [&[u8]; 4] = [
    include_bytes!("../../cruncha-report/fonts/Inter-Regular.ttf"),
    include_bytes!("../../cruncha-report/fonts/Inter-Italic.ttf"),
    include_bytes!("../../cruncha-report/fonts/Inter-Bold.ttf"),
    include_bytes!("../../cruncha-report/fonts/Inter-BoldItalic.ttf"),
];

fn png(svg: &str, path: &std::path::Path, ground: Option<[u8; 3]>) {
    let mut opts = resvg::usvg::Options::default();
    let db = opts.fontdb_mut();
    for f in FONTS {
        db.load_font_data(f.to_vec());
    }
    let tree = resvg::usvg::Tree::from_str(svg, &opts).expect("the SVG parses");
    let size = tree.size().to_int_size();
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size.width(), size.height()).expect("a size");
    if let Some([r, g, b]) = ground {
        pixmap.fill(resvg::tiny_skia::Color::from_rgba8(r, g, b, 255));
    }
    resvg::render(&tree, resvg::tiny_skia::Transform::default(), &mut pixmap.as_mut());
    pixmap.save_png(path).expect("the PNG is written");
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = std::path::PathBuf::from(".");
    if let Some(i) = args.iter().position(|a| a == "--out") {
        out = args.get(i + 1).expect("--out <dir>").into();
        args.drain(i..i + 2);
    }
    std::fs::create_dir_all(&out).unwrap();
    let mut failed = false;
    for file in &args {
        let text = std::fs::read_to_string(file).unwrap_or_else(|e| panic!("{file}: {e}"));
        let t = cruncha_templates::parse(&text).unwrap_or_else(|e| panic!("{file}: {e}"));
        let Some(f) = &t.manifest.figure else {
            println!("{file}: no figure");
            continue;
        };
        let problems = figure::validate(f, &cruncha_templates::figure_names(&t.manifest));
        for p in &problems {
            println!("{file}: {p}");
        }
        failed |= !problems.is_empty();
        let undrawn = figure::undrawn(&t.manifest);
        if !undrawn.is_empty() {
            println!("{file}: inputs it doesn't show (information): {}", undrawn.join(", "));
        }
        let id = &t.manifest.id;
        let draw = |name: String, palette: &Palette, lit: Option<&str>, ground| {
            let path = out.join(name);
            png(&figure::render(f, palette, lit), &path, ground);
            println!("{}", path.display());
        };
        draw(format!("{id}.png"), &PRINT, None, None);
        draw(format!("{id}.dark.png"), &DARK, None, Some([0x1e, 0x1f, 0x22]));
        for (k, label) in figure::labels(f).iter().enumerate() {
            draw(format!("{id}.{}.png", k + 1), &PRINT, Some(label), None);
        }
    }
    if failed {
        std::process::exit(1);
    }
}
