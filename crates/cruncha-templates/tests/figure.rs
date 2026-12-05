// SPDX-License-Identifier: GPL-3.0-or-later

//! Template figures (ADR-0049): the `[figure]` spec in a template file, its checks against the
//! template's names, the format it needs, and the SVG every shape draws (held by a golden file:
//! `CRUNCHA_UPDATE_GOLDEN=1` writes it again).

use cruncha_templates::figure::{self, DARK, LIGHT, PRINT};
use cruncha_templates::{parse, validate, write};

const THREAD: &str = r#"+++
cruncha-template = 2
id = "test.thread"
version = "1.0.0"
title = "A thread's diameters"
inputs = ["d", "p"]
outputs = ["d_r"]

[figure]
width = 140
shapes = [
  { line = [[10, 50], [135, 50]], dashed = true },
  { poly = [[20, 20], [29, 35], [38, 20]], open = true },
  { dimension = [[126, 20], [126, 80]], label = "d" },
  { dimension = [[8, 35], [8, 65]], label = "d_r", offset = 8 },
  { dimension = [[20, 14], [38, 14]], label = "p" },
]
+++

```calc
d = 10 mm_
```

```calc
p = 1.5 mm_
```

```calc
d_r = d - 1.226869 × p = ?? mm
```
"#;

#[test]
fn a_template_with_a_figure_reads_writes_back_and_is_valid() {
    let t = parse(THREAD).unwrap();
    let f = t.manifest.figure.as_ref().expect("a figure");
    assert_eq!(f.width, 140.0);
    assert_eq!(f.shapes.len(), 5);
    assert_eq!(figure::labels(f), ["d", "d_r", "p"]);
    assert!(validate(&t).is_empty(), "{:?}", validate(&t));
    let text = write(&t).unwrap();
    assert!(text.starts_with("+++\ncruncha-template = 2\n"), "{text}");
    assert_eq!(parse(&text).unwrap(), t);
}

#[test]
fn the_format_follows_the_figure() {
    // A figure in a format 1 file: an older Cruncha would refuse it, so the file says 2.
    let one = parse(&THREAD.replace("cruncha-template = 2", "cruncha-template = 1")).unwrap();
    assert!(validate(&one).iter().any(|p| p.contains("a template with a [figure] is cruncha-template = 2")), "{:?}", validate(&one));
    // Format 2 without a figure is refused too, so an older Cruncha reads every file it can.
    let mut bare = parse(THREAD).unwrap();
    bare.manifest.figure = None;
    assert!(validate(&bare).iter().any(|p| p.contains("is for a template with a [figure]")));
    // The writer sets it either way.
    assert!(write(&bare).unwrap().starts_with("+++\ncruncha-template = 1\n"));
    let mut one = one;
    assert!(write(&one).unwrap().starts_with("+++\ncruncha-template = 2\n"));
    one.manifest.format = 3;
    assert!(validate(&one).iter().any(|p| p.contains("this Cruncha reads 1 and 2")));
}

#[test]
fn every_label_names_one_of_the_templates_variables() {
    let wrong = parse(&THREAD.replace("label = \"p\"", "label = \"P\"")).unwrap();
    assert!(validate(&wrong).iter().any(|p| p == "figure shape 5: label P isn't one of the template's names"), "{:?}", validate(&wrong));
    // Plain words are not checked; a label and words together are refused.
    let words = parse(&THREAD.replace("label = \"p\"", "text = \"pitch\"")).unwrap();
    assert!(validate(&words).is_empty(), "{:?}", validate(&words));
    let both = parse(&THREAD.replace("label = \"p\"", "label = \"p\", text = \"pitch\"")).unwrap();
    assert!(validate(&both).iter().any(|p| p.contains("a label or text, not both")));
}

#[test]
fn a_misdrawn_shape_says_what_is_wrong() {
    let cases = [
        ("{ dimension = [[20, 14], [38, 14]], label = \"p\" }", "{ label = \"p\" }", "figure shape 5: say what it is"),
        ("{ dimension = [[20, 14], [38, 14]], label = \"p\" }", "{ note = [1, 1], line = [[0, 0], [1, 1]], label = \"p\" }", "one kind per shape, not line and note"),
        ("{ dimension = [[20, 14], [38, 14]], label = \"p\" }", "{ disc = [10, 10] }", "a disc needs a radius above 0"),
        ("{ dimension = [[20, 14], [38, 14]], label = \"p\" }", "{ note = [10, 10] }", "a note needs a label or text"),
        ("{ dimension = [[20, 14], [38, 14]], label = \"p\" }", "{ poly = [[1, 1]] }", "a poly needs at least two points"),
        ("{ dimension = [[20, 14], [38, 14]], label = \"p\" }", "{ ground = [[0, 90], [40, 90]], side = \"under\" }", "side is for a ground"),
        ("{ dimension = [[20, 14], [38, 14]], label = \"p\" }", "{ disc = [10, 10], radius = 5, inner = 6 }", "inner is a disc's hole"),
        ("{ dimension = [[20, 14], [38, 14]], label = \"p\" }", "{ box = [[0, 0], [9, 9]], hole = [[1, 1], [2, 2], [1, 2]] }", "hole is a closed poly's"),
        ("{ dimension = [[20, 14], [38, 14]], label = \"p\" }", "{ line = [[0, 0], [5000, 1]] }", "a point is outside the drawing"),
        ("width = 140", "width = 4", "width 4 is outside 10 to 400"),
    ];
    for (from, to, want) in cases {
        let t = parse(&THREAD.replace(from, to)).unwrap_or_else(|e| panic!("{to}: {e}"));
        let problems = validate(&t);
        assert!(problems.iter().any(|p| p.contains(want)), "{to}: {problems:?}");
    }
    // An unknown option is a parse error, as everywhere in the front matter.
    assert!(parse(&THREAD.replace("offset = 8", "ofset = 8")).is_err());
}

#[test]
fn a_tables_figure_labels_its_columns() {
    let mut t = parse(include_str!("../../../templates/mechanical/tables/screws/mechanical.tables.asme.hexCapScrew.cruncha.md")).unwrap();
    let table = t.manifest.table.as_ref().expect("a table");
    let (symbol, var) = (table.columns[0].symbol.clone(), table.columns[0].var.clone());
    t.manifest.format = 2;
    t.manifest.figure = Some(figure::Figure {
        width: 100.0,
        shapes: vec![
            figure::Shape { dimension: Some([[10.0, 50.0], [90.0, 50.0]]), label: Some(symbol), ..Default::default() },
            figure::Shape { dimension: Some([[10.0, 60.0], [90.0, 60.0]]), label: Some(var), ..Default::default() },
        ],
    });
    assert!(validate(&t).is_empty(), "{:?}", validate(&t));
}

/// One of each shape and option.
const EVERY_SHAPE: &str = r#"width = 160
shapes = [
  { box = [[10, 10], [50, 40]] },
  { box = [[55, 10], [75, 40]], accent = true, label = "t" },
  { box = [[80, 10], [100, 40]], fill = false, dashed = true },
  { disc = [120, 25], radius = 10 },
  { disc = [145, 25], radius = 8, fill = false, text = "hole" },
  { poly = [[10, 60], [40, 60], [25, 80]] },
  { poly = [[45, 60], [55, 75], [65, 60]], open = true, dashed = true },
  { line = [[0, 50], [160, 50]], dashed = true },
  { line = [[70, 60], [90, 80]], accent = true },
  { dimension = [[10, 45], [50, 45]], label = "b" },
  { dimension = [[10, 10], [10, 40]], label = "h", offset = 6 },
  { note = [30, 90], label = "τ_all" },
  { note = [60, 90], text = "weld <throat> & \"leg\"" },
  { marker = [100, 70], label = "σ_1" },
  { arrow = [[120, 50], [120, 70]], label = "F" },
  { arc = [140, 75], radius = 8, from = 0, to = 270, head = true, label = "M" },
  { ground = [[100, 95], [150, 95]] },
  { ground = [[0, 55], [0, 95]], side = "left" },
  { disc = [150, 60], radius = 6, inner = 4 },
  { poly = [[130, 82], [158, 82], [158, 92], [130, 92]], hole = [[133, 84], [155, 84], [155, 90], [133, 90]] },
]"#;

fn every_shape() -> figure::Figure {
    toml::from_str(EVERY_SHAPE).expect("the figure parses")
}

#[test]
fn every_shape_draws_as_its_golden_svg() {
    let f = every_shape();
    let names: Vec<String> = ["t", "b", "h", "τ_all", "σ_1", "F", "M"].iter().map(|s| s.to_string()).collect();
    assert!(figure::validate(&f, &names).is_empty(), "{:?}", figure::validate(&f, &names));
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/figure-every-shape.svg");
    let svg = figure::render(&f, &PRINT, Some("b"));
    if std::env::var_os("CRUNCHA_UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &svg).unwrap();
    }
    let want = std::fs::read_to_string(&golden).expect("the golden file (CRUNCHA_UPDATE_GOLDEN=1 writes it)");
    assert_eq!(svg, want, "the drawing changed: look at it, then CRUNCHA_UPDATE_GOLDEN=1");
    // The same spec gives the same bytes.
    assert_eq!(figure::render(&f, &PRINT, Some("b")), svg);
}

#[test]
fn the_svg_is_a_closed_set_of_elements_with_its_text_escaped() {
    let f = every_shape();
    for palette in [&PRINT, &LIGHT, &DARK] {
        let svg = figure::render(&f, palette, None);
        let mut rest = svg.as_str();
        while let Some(i) = rest.find('<') {
            rest = &rest[i + 1..];
            let tag: String = rest.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            assert!(["svg", "rect", "circle", "path", "line", "text", "tspan"].contains(&tag.as_str()), "element {tag:?} in {svg}");
        }
        for bad in ["href", " style=", "script", "<throat>", "on"] {
            if bad == "on" {
                assert!(!svg.contains(" on"), "an event attribute in {svg}");
            } else {
                assert!(!svg.contains(bad), "{bad} in {svg}");
            }
        }
        assert!(svg.contains("weld &lt;throat&gt; &amp; &quot;leg&quot;"));
    }
    // Print has a white ground; the screen palettes are transparent.
    assert!(figure::render(&f, &PRINT, None).contains("fill=\"#ffffff\""));
    assert!(!figure::render(&f, &DARK, None).contains("#ffffff"));
}

#[test]
fn a_highlight_marks_only_its_own_label() {
    let f = every_shape();
    let plain = figure::render(&f, &PRINT, None);
    let lit = figure::render(&f, &PRINT, Some("b"));
    assert!(!plain.contains(PRINT.highlight));
    assert!(lit.contains(PRINT.highlight));
    // σ_1 is the same name as σ₁ (a numeric subscript), so either finds it.
    assert!(figure::render(&f, &PRINT, Some("σ₁")).contains(PRINT.highlight));
    assert!(!figure::render(&f, &PRINT, Some("nothing")).contains(PRINT.highlight));
}

#[test]
fn each_label_has_a_box_where_it_is_drawn() {
    let t = parse(THREAD).unwrap();
    let boxes = figure::label_boxes(t.manifest.figure.as_ref().unwrap());
    let names: Vec<&str> = boxes.iter().map(|b| b.label.as_str()).collect();
    assert_eq!(names, ["d", "d_r", "p"]);
    for b in &boxes {
        assert!(b.x > 0.0 && b.y > 0.0 && b.x + b.w < 1.0 && b.y + b.h < 1.0, "{b:?}");
    }
    // p is above the thread's first tooth, near the top left; d at the right.
    let (p, d) = (&boxes[2], &boxes[0]);
    assert!(p.y < 0.2 && p.x < 0.3, "{p:?}");
    assert!(d.x > 0.8, "{d:?}");
}

#[test]
fn inputs_a_figure_does_not_show_are_listed_not_refused() {
    let t = parse(THREAD).unwrap();
    assert!(figure::undrawn(&t.manifest).is_empty(), "d and p are both drawn");
    let one = parse(&THREAD.replace("  { dimension = [[20, 14], [38, 14]], label = \"p\" },\n", "")).unwrap();
    assert_eq!(figure::undrawn(&one.manifest), ["p"]);
    assert!(validate(&one).is_empty(), "information, not a problem: {:?}", validate(&one));
}
