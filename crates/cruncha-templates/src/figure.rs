// SPDX-License-Identifier: GPL-3.0-or-later

//! Template figures (ADR-0049): a labelled sketch written as a short list of shapes in the
//! template's front matter (`[figure]`), drawn by Cruncha as SVG.
//!
//! The design space is `width × 100` (y down), as Lacewing Lab's sketches are. A shape is a
//! TOML table with exactly one kind key (`box`, `disc`, `poly`, `line`, `dimension`, `note`,
//! `marker`, `arrow`, `arc`, `ground`) and the options that kind takes. A `label` is a
//! variable name, checked against the template's inputs and outputs (a table template's
//! column names) and drawn as a calc draws it; `text` is plain words.
//!
//! The SVG uses a closed set of elements (`svg`, `rect`, `circle`, `path`, `line`, `text`,
//! `tspan`) with every text escaped, and no `href`, `style` or script, so any template draws
//! only a drawing. Numbers are written to two decimals, so the same spec gives the same bytes.

use serde::{Deserialize, Serialize};

/// The design space's height.
pub const HEIGHT: f64 = 100.0;

/// A template's figure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Figure {
    /// The design space's width (its height is 100).
    #[serde(default = "default_width")]
    pub width: f64,
    pub shapes: Vec<Shape>,
}

fn default_width() -> f64 {
    100.0
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

type P = [f64; 2];

/// One shape: exactly one of the kind fields is set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    /// A rectangle between two corners.
    #[serde(default, rename = "box", skip_serializing_if = "Option::is_none")]
    pub rect: Option<[P; 2]>,
    /// A circle's centre (with `radius`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disc: Option<P>,
    /// A polygon, or a polyline when `open`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poly: Option<Vec<P>>,
    /// A line from one point to another: an axis when `dashed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<[P; 2]>,
    /// A dimension between two points, arrowheads at both ends, `offset` to the left of the
    /// direction from the first to the second (0: on the part).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimension: Option<[P; 2]>,
    /// A label centred at a point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<P>,
    /// A dot and a label: where a value is taken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marker: Option<P>,
    /// A load or a direction: from its tail to its head, the label beyond the head.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow: Option<[P; 2]>,
    /// An arc's centre (with `radius`, `from` and `to` in degrees, counterclockwise from the
    /// right as on paper); an arrowhead at `to` when `head`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arc: Option<P>,
    /// A support: a ground line from one point to another, hatched on `side`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<[P; 2]>,

    #[serde(default, skip_serializing_if = "is_zero")]
    pub radius: f64,
    /// A disc's hole: a ring from this radius out to `radius` (a tube, a pipe).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub inner: f64,
    /// A poly's hole: an outline inside it left empty (a hollow section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole: Option<Vec<P>>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub from: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub to: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset: f64,
    /// A variable name (`τ_all`), drawn as a calc draws it and checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Plain words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub fill: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub accent: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub dashed: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub open: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub head: bool,
    /// A ground's hatched side: `below` (the default), `above`, `left` or `right`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
}

/// What a shape is, from its one kind field.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Box([P; 2]),
    Disc(P),
    Poly,
    Line([P; 2]),
    Dimension([P; 2]),
    Note(P),
    Marker(P),
    Arrow([P; 2]),
    Arc(P),
    Ground([P; 2]),
}

impl Shape {
    fn kinds(&self) -> Vec<(&'static str, Kind)> {
        let mut k = Vec::new();
        if let Some(r) = self.rect {
            k.push(("box", Kind::Box(r)));
        }
        if let Some(c) = self.disc {
            k.push(("disc", Kind::Disc(c)));
        }
        if self.poly.is_some() {
            k.push(("poly", Kind::Poly));
        }
        if let Some(l) = self.line {
            k.push(("line", Kind::Line(l)));
        }
        if let Some(d) = self.dimension {
            k.push(("dimension", Kind::Dimension(d)));
        }
        if let Some(p) = self.note {
            k.push(("note", Kind::Note(p)));
        }
        if let Some(p) = self.marker {
            k.push(("marker", Kind::Marker(p)));
        }
        if let Some(a) = self.arrow {
            k.push(("arrow", Kind::Arrow(a)));
        }
        if let Some(c) = self.arc {
            k.push(("arc", Kind::Arc(c)));
        }
        if let Some(g) = self.ground {
            k.push(("ground", Kind::Ground(g)));
        }
        k
    }

    fn kind(&self) -> Option<Kind> {
        match self.kinds().as_slice() {
            [(_, k)] => Some(*k),
            _ => None,
        }
    }
}

/// The names a figure labels, in order, each once.
pub fn labels(f: &Figure) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in &f.shapes {
        if let Some(l) = &s.label
            && !out.contains(l)
        {
            out.push(l.clone());
        }
    }
    out
}

/// The inputs a template's figure doesn't label (ADR-0049 §1): information for whoever draws
/// it, never a problem, since not every input is drawable (a factor of safety, a count).
pub fn undrawn(m: &crate::Manifest) -> Vec<String> {
    let Some(f) = &m.figure else { return Vec::new() };
    let canon = |n: &str| cruncha_lang::hurmet::check_for_numeric_subscript(n);
    let drawn: Vec<String> = labels(f).iter().map(|l| canon(l)).collect();
    m.inputs.iter().filter(|i| !drawn.contains(&canon(i))).cloned().collect()
}

/// Everything wrong with a figure, in words. `names` are the names a label may use.
pub fn validate(f: &Figure, names: &[String]) -> Vec<String> {
    let mut problems = Vec::new();
    if !(f.width.is_finite() && (10.0..=400.0).contains(&f.width)) {
        problems.push(format!("figure: width {} is outside 10 to 400 (the height is 100)", f.width));
    }
    if f.shapes.is_empty() {
        problems.push("figure: it has no shapes".into());
    }
    let canon = |n: &str| cruncha_lang::hurmet::check_for_numeric_subscript(n);
    let known: Vec<String> = names.iter().map(|n| canon(n)).collect();
    for (i, s) in f.shapes.iter().enumerate() {
        let at = format!("figure shape {}", i + 1);
        let kinds = s.kinds();
        let kind = match kinds.as_slice() {
            [] => {
                problems.push(format!("{at}: say what it is (box, disc, poly, line, dimension, note, marker, arrow, arc or ground)"));
                continue;
            }
            [(_, k)] => *k,
            many => {
                let names: Vec<&str> = many.iter().map(|(n, _)| *n).collect();
                problems.push(format!("{at}: one kind per shape, not {}", names.join(" and ")));
                continue;
            }
        };
        let mut points: Vec<P> = Vec::new();
        match kind {
            Kind::Box(r) | Kind::Line(r) | Kind::Dimension(r) | Kind::Arrow(r) | Kind::Ground(r) => points.extend(r),
            Kind::Disc(c) | Kind::Note(c) | Kind::Marker(c) | Kind::Arc(c) => points.push(c),
            Kind::Poly => points.extend(s.poly.iter().flatten()),
        }
        if points.iter().flatten().any(|x| !x.is_finite() || x.abs() > 1000.0) {
            problems.push(format!("{at}: a point is outside the drawing"));
        }
        if matches!(kind, Kind::Disc(_) | Kind::Arc(_)) && !(s.radius > 0.0 && s.radius.is_finite()) {
            problems.push(format!("{at}: a {} needs a radius above 0", kinds[0].0));
        }
        if s.inner != 0.0 && !(matches!(kind, Kind::Disc(_)) && s.inner > 0.0 && s.inner < s.radius) {
            problems.push(format!("{at}: inner is a disc's hole, above 0 and below its radius"));
        }
        if let Some(h) = &s.hole
            && (!matches!(kind, Kind::Poly) || s.open || h.len() < 3 || h.iter().flatten().any(|x| !x.is_finite() || x.abs() > 1000.0))
        {
            problems.push(format!("{at}: hole is a closed poly's, at least three points inside the drawing"));
        }
        if matches!(kind, Kind::Poly) && s.poly.as_ref().is_none_or(|p| p.len() < 2) {
            problems.push(format!("{at}: a poly needs at least two points"));
        }
        if matches!(kind, Kind::Note(_) | Kind::Marker(_) | Kind::Dimension(_)) && s.label.is_none() && s.text.is_none() {
            problems.push(format!("{at}: a {} needs a label or text", kinds[0].0));
        }
        if s.label.is_some() && s.text.is_some() {
            problems.push(format!("{at}: a label or text, not both"));
        }
        if let Some(side) = &s.side
            && (!matches!(kind, Kind::Ground(_)) || !["below", "above", "left", "right"].contains(&side.as_str()))
        {
            problems.push(format!("{at}: side is for a ground: below, above, left or right"));
        }
        if let Some(l) = &s.label
            && !known.contains(&canon(l))
        {
            problems.push(format!("{at}: label {l} isn't one of the template's names"));
        }
    }
    problems
}

/// The colours a figure is drawn in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// None: transparent.
    pub background: Option<&'static str>,
    pub line: &'static str,
    pub fill: &'static str,
    pub accent: &'static str,
    pub accent_fill: &'static str,
    pub text: &'static str,
    /// Axes, extension lines, plain text.
    pub quiet: &'static str,
    /// A highlighted label and its shape.
    pub highlight: &'static str,
}

/// For a document and a report: black lines on white.
pub const PRINT: Palette = Palette {
    background: Some("#ffffff"),
    line: "#1f2328",
    fill: "#dfe3e8",
    accent: "#b4530f",
    accent_fill: "#f6dcc4",
    text: "#1f2328",
    quiet: "#6b7280",
    highlight: "#c2410c",
};

/// On the app's light theme.
pub const LIGHT: Palette = Palette {
    background: None,
    line: "#2f5f8f",
    fill: "#dbe7f3",
    accent: "#a1530f",
    accent_fill: "#f5dfc9",
    text: "#1f2328",
    quiet: "#6b7280",
    highlight: "#d9480f",
};

/// On the app's dark theme.
pub const DARK: Palette = Palette {
    background: None,
    line: "#8cb8e6",
    fill: "#24384d",
    accent: "#f0a35e",
    accent_fill: "#4a3320",
    text: "#e6e8eb",
    quiet: "#9aa3ad",
    highlight: "#ff8a4c",
};

/// Pixels per design unit in the SVG's own size.
const SCALE: f64 = 3.0;
/// Space around what is drawn, in design units.
const MARGIN: f64 = 3.0;
/// A label's size, in design units.
const FONT: f64 = 6.0;

fn n(x: f64) -> String {
    let r = (x * 100.0).round() / 100.0;
    let r = if r == 0.0 { 0.0 } else { r };
    let s = format!("{r:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_owned()
}

fn esc(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            '"' => "&quot;".to_owned(),
            '\'' => "&#39;".to_owned(),
            c => c.to_string(),
        })
        .collect()
}

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn mul(a: P, k: f64) -> P {
    [a[0] * k, a[1] * k]
}

fn len(a: P) -> f64 {
    a[0].hypot(a[1])
}

/// A label's size, estimated (Inter's average advance; a subscript at its smaller size).
fn label_size(s: &Shape) -> P {
    let chars = |t: &str| t.chars().count() as f64;
    let w = match (&s.text, &s.label) {
        (Some(t), _) => chars(t),
        (None, Some(l)) => match l.split_once('_') {
            Some((b, sub)) => chars(b) + 0.72 * chars(sub.trim_start_matches('(').trim_end_matches(')')),
            None => chars(l),
        },
        _ => 0.0,
    };
    [w * FONT * 0.58, FONT]
}

/// Where a label's centre goes to stand `gap` clear of `p` in the unit direction `d`.
fn beside(p: P, d: P, s: &Shape, gap: f64) -> P {
    let [w, h] = label_size(s);
    add(p, mul(d, gap + (d[0].abs() * w + d[1].abs() * h) / 2.0))
}

/// Where a label is drawn, as fractions of the figure's width and height (from its top
/// left), so a page can put a hover target over it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LabelBox {
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

struct Svg {
    /// The drawing, without the `<svg>` around it.
    out: String,
    /// Each label's name and box, in design units.
    labels: Vec<(String, [f64; 4])>,
    /// What is drawn: min x, min y, max x, max y.
    ext: [f64; 4],
}

impl Svg {
    /// Count `p` (and `pad` around it) as drawn.
    fn grow(&mut self, p: P, pad: f64) {
        self.ext = [self.ext[0].min(p[0] - pad), self.ext[1].min(p[1] - pad), self.ext[2].max(p[0] + pad), self.ext[3].max(p[1] + pad)];
    }

    fn line(&mut self, a: P, b: P, color: &str, width: f64, dashed: bool) {
        self.grow(a, width);
        self.grow(b, width);
        let dash = if dashed { " stroke-dasharray=\"4 2.5\"" } else { "" };
        self.out.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{color}\" stroke-width=\"{}\" stroke-linecap=\"round\"{dash}/>\n",
            n(a[0]),
            n(a[1]),
            n(b[0]),
            n(b[1]),
            n(width)
        ));
    }

    fn path(&mut self, d: &str, fill: Option<&str>, stroke: Option<(&str, f64)>, dashed: bool) {
        self.path_rule(d, fill, stroke, dashed, false);
    }

    /// A path; `evenodd`: its inner outlines are holes.
    fn path_rule(&mut self, d: &str, fill: Option<&str>, stroke: Option<(&str, f64)>, dashed: bool, evenodd: bool) {
        let fill = match (fill, evenodd) {
            (Some(f), true) => format!("{f}\" fill-rule=\"evenodd"),
            (f, _) => f.unwrap_or("none").to_owned(),
        };
        let stroke = match stroke {
            Some((c, w)) => format!(" stroke=\"{c}\" stroke-width=\"{}\" stroke-linejoin=\"round\"", n(w)),
            None => String::new(),
        };
        let dash = if dashed { " stroke-dasharray=\"4 2.5\"" } else { "" };
        self.out.push_str(&format!("<path d=\"{d}\" fill=\"{fill}\"{stroke}{dash}/>\n"));
    }

    /// A filled arrowhead with its point at `tip`, coming along the unit vector `u`.
    fn head(&mut self, tip: P, u: P, color: &str, size: f64) {
        let nrm = [u[1], -u[0]];
        let back = sub(tip, mul(u, size));
        let a = add(back, mul(nrm, size * 0.42));
        let b = sub(back, mul(nrm, size * 0.42));
        for q in [tip, a, b] {
            self.grow(q, 0.0);
        }
        self.path(&format!("M{} {}L{} {}L{} {}Z", n(tip[0]), n(tip[1]), n(a[0]), n(a[1]), n(b[0]), n(b[1])), Some(color), None, false);
    }

    /// A label centred at `p`: a variable name set as a calc sets it, or plain words.
    fn label(&mut self, p: P, s: &Shape, color: &str, bold: bool) {
        let [w, h] = label_size(s);
        self.grow(add(p, [-w / 2.0, -h / 2.0]), 0.0);
        self.grow(add(p, [w / 2.0, h / 2.0]), 0.0);
        if let Some(name) = &s.label {
            self.labels.push((name.clone(), [p[0] - w / 2.0, p[1] - h / 2.0, w, h]));
        }
        let weight = if bold { " font-weight=\"700\"" } else { "" };
        let open = format!(
            "<text x=\"{}\" y=\"{}\" font-family=\"Inter, sans-serif\" font-size=\"{}\" text-anchor=\"middle\" dominant-baseline=\"central\" fill=\"{color}\"{weight}>",
            n(p[0]),
            n(p[1]),
            n(FONT)
        );
        if let Some(t) = &s.text {
            self.out.push_str(&format!("{open}{}</text>\n", esc(t)));
        } else if let Some(name) = &s.label {
            self.out.push_str(&format!("{open}{}</text>\n", name_spans(name)));
        }
    }
}

/// A variable name as a calc shows it: the base italic (Greek and Latin letters alike), the
/// subscript after the first `_` lower and smaller, upright when longer than one letter;
/// `d_(k,max)` drops the parentheses.
fn name_spans(name: &str) -> String {
    let (base, sub) = match name.split_once('_') {
        Some((b, s)) => (b, Some(s)),
        None => (name, None),
    };
    let mut out = format!("<tspan font-style=\"italic\">{}</tspan>", esc(base));
    if let Some(s) = sub {
        let s = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')).unwrap_or(s);
        let style = if s.chars().count() == 1 && s.chars().all(char::is_alphabetic) { " font-style=\"italic\"" } else { "" };
        out.push_str(&format!("<tspan dy=\"{}\" font-size=\"{}\"{style}>{}</tspan>", n(FONT * 0.3), n(FONT * 0.72), esc(s)));
    }
    out
}

/// The figure as an SVG document, in `palette`, with the shapes labelled `highlight` drawn in
/// the highlight colour.
pub fn render(f: &Figure, palette: &Palette, highlight: Option<&str>) -> String {
    let svg = draw(f, palette, highlight);
    let [x, y, w, h] = view(&svg, f);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"{} {} {} {}\">\n",
        n(w * SCALE),
        n(h * SCALE),
        n(x),
        n(y),
        n(w),
        n(h)
    );
    if let Some(bg) = palette.background {
        out.push_str(&format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{bg}\"/>\n", n(x), n(y), n(w), n(h)));
    }
    out.push_str(&svg.out);
    out.push_str("</svg>\n");
    out
}

/// The part of the plane shown: the design space and everything drawn, labels included, with a
/// margin; to two decimals, as written.
fn view(svg: &Svg, f: &Figure) -> [f64; 4] {
    let r = |x: f64| (x * 100.0).round() / 100.0;
    let [x0, y0, x1, y1] = [svg.ext[0].min(0.0) - MARGIN, svg.ext[1].min(0.0) - MARGIN, svg.ext[2].max(f.width) + MARGIN, svg.ext[3].max(HEIGHT) + MARGIN];
    [r(x0), r(y0), r(x1 - x0), r(y1 - y0)]
}

/// The SVG's own size in pixels (3 a design unit, margins included).
pub fn pixel_size(f: &Figure) -> [u32; 2] {
    let [_, _, w, h] = view(&draw(f, &PRINT, None), f);
    [(w * SCALE).round() as u32, (h * SCALE).round() as u32]
}

/// The figure's width over its height, margins included.
pub fn aspect(f: &Figure) -> f64 {
    let [_, _, w, h] = view(&draw(f, &PRINT, None), f);
    w / h
}

/// Where each label is drawn, in the order drawn (a name labelled twice has two boxes).
pub fn label_boxes(f: &Figure) -> Vec<LabelBox> {
    let svg = draw(f, &PRINT, None);
    let [x, y, w, h] = view(&svg, f);
    let r = |v: f64| (v * 1e4).round() / 1e4;
    svg.labels
        .into_iter()
        .map(|(label, [bx, by, bw, bh])| LabelBox { label, x: r((bx - x) / w), y: r((by - y) / h), w: r(bw / w), h: r(bh / h) })
        .collect()
}

fn draw(f: &Figure, palette: &Palette, highlight: Option<&str>) -> Svg {
    let mut svg = Svg { out: String::new(), labels: Vec::new(), ext: [0.0, 0.0, f.width, HEIGHT] };
    let canon = |x: &str| cruncha_lang::hurmet::check_for_numeric_subscript(x);
    let lit = |s: &Shape| highlight.is_some_and(|h| s.label.as_deref().is_some_and(|l| canon(l) == canon(h)));
    const LINE: f64 = 0.7;
    for s in &f.shapes {
        let Some(kind) = s.kind() else { continue };
        let on = lit(s);
        let edge = if on {
            palette.highlight
        } else if s.accent {
            palette.accent
        } else {
            palette.line
        };
        let fill = if s.accent { palette.accent_fill } else { palette.fill };
        let text_color = if on { palette.highlight } else { palette.text };
        let weight = if on { LINE * 2.0 } else { LINE };
        match kind {
            Kind::Box([a, b]) => {
                let (x0, y0, x1, y1) = (a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1]));
                svg.grow([x0, y0], 0.5);
                svg.grow([x1, y1], 0.5);
                let d = format!("M{} {}H{}V{}H{}Z", n(x0), n(y0), n(x1), n(y1), n(x0));
                svg.path(&d, s.fill.then_some(fill), Some((edge, weight)), s.dashed);
                if s.label.is_some() || s.text.is_some() {
                    svg.label([(x0 + x1) / 2.0, (y0 + y1) / 2.0], s, text_color, on);
                }
            }
            Kind::Disc(c) if s.inner > 0.0 => {
                svg.grow(c, s.radius + 0.5);
                let ring = |r: f64| {
                    format!("M{} {}A{r} {r} 0 1 0 {} {}A{r} {r} 0 1 0 {} {}Z", n(c[0] + r), n(c[1]), n(c[0] - r), n(c[1]), n(c[0] + r), n(c[1]), r = n(r))
                };
                let d = format!("{}{}", ring(s.radius), ring(s.inner));
                svg.path_rule(&d, s.fill.then_some(fill), Some((edge, weight)), s.dashed, true);
                if s.label.is_some() || s.text.is_some() {
                    svg.label(c, s, text_color, on);
                }
            }
            Kind::Disc(c) => {
                svg.grow(c, s.radius + 0.5);
                let dash = if s.dashed { " stroke-dasharray=\"4 2.5\"" } else { "" };
                svg.out.push_str(&format!(
                    "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\" stroke=\"{edge}\" stroke-width=\"{}\"{dash}/>\n",
                    n(c[0]),
                    n(c[1]),
                    n(s.radius),
                    if s.fill { fill } else { "none" },
                    n(weight)
                ));
                if s.label.is_some() || s.text.is_some() {
                    svg.label(c, s, text_color, on);
                }
            }
            Kind::Poly => {
                let pts = s.poly.as_deref().unwrap_or_default();
                let mut d = String::new();
                for (i, p) in pts.iter().enumerate() {
                    svg.grow(*p, 0.5);
                    d.push_str(&format!("{}{} {}", if i == 0 { 'M' } else { 'L' }, n(p[0]), n(p[1])));
                }
                if !s.open {
                    d.push('Z');
                }
                let hole = s.hole.as_deref().filter(|_| !s.open).unwrap_or_default();
                for (i, p) in hole.iter().enumerate() {
                    d.push_str(&format!("{}{} {}", if i == 0 { 'M' } else { 'L' }, n(p[0]), n(p[1])));
                }
                if !hole.is_empty() {
                    d.push('Z');
                }
                svg.path_rule(&d, (s.fill && !s.open).then_some(fill), Some((edge, weight)), s.dashed, !hole.is_empty());
                if (s.label.is_some() || s.text.is_some()) && !pts.is_empty() {
                    let c = mul(pts.iter().fold([0.0, 0.0], |acc, p| add(acc, *p)), 1.0 / pts.len() as f64);
                    svg.label(c, s, text_color, on);
                }
            }
            Kind::Line([a, b]) => {
                let color = if on {
                    palette.highlight
                } else if s.accent {
                    palette.accent
                } else if s.dashed {
                    palette.quiet
                } else {
                    palette.line
                };
                svg.line(a, b, color, if s.dashed { LINE * 0.7 } else { weight }, s.dashed);
                if s.label.is_some() || s.text.is_some() {
                    let mid = mul(add(a, b), 0.5);
                    let u = mul(sub(b, a), 1.0 / len(sub(b, a)).max(1e-9));
                    svg.label(beside(mid, [u[1], -u[0]], s, 1.6), s, text_color, on);
                }
            }
            Kind::Dimension([pa, pb]) => {
                let along = sub(pb, pa);
                if len(along) < 1.0 {
                    continue;
                }
                let u = mul(along, 1.0 / len(along));
                let nrm = [u[1], -u[0]];
                let shift = mul(nrm, s.offset);
                let (a2, b2) = (add(pa, shift), add(pb, shift));
                let color = if on { palette.highlight } else { palette.text };
                if s.offset != 0.0 {
                    let past = mul(nrm, s.offset.signum() * 1.8);
                    svg.line(pa, add(a2, past), palette.quiet, LINE * 0.6, false);
                    svg.line(pb, add(b2, past), palette.quiet, LINE * 0.6, false);
                }
                svg.line(a2, b2, color, if on { LINE * 1.4 } else { LINE * 0.6 }, false);
                svg.head(a2, mul(u, -1.0), color, 2.6);
                svg.head(b2, u, color, 2.6);
                let mid = mul(add(a2, b2), 0.5);
                let side = if s.offset < 0.0 { -1.0 } else { 1.0 };
                svg.label(beside(mid, mul(nrm, side), s, 1.6), s, text_color, on);
            }
            Kind::Note(p) => {
                let color = if on {
                    palette.highlight
                } else if s.accent {
                    palette.accent
                } else if s.text.is_some() {
                    palette.quiet
                } else {
                    palette.text
                };
                svg.label(p, s, color, on);
            }
            Kind::Marker(p) => {
                let color = if on { palette.highlight } else { palette.accent };
                svg.grow(p, 1.5);
                svg.out.push_str(&format!("<circle cx=\"{}\" cy=\"{}\" r=\"1.5\" fill=\"{color}\"/>\n", n(p[0]), n(p[1])));
                // Up and to the right of the dot, clear of it, as Lacewing places it.
                let [w, _] = label_size(s);
                svg.label(add(p, [2.5 + w / 2.0, -4.5]), s, color, on);
            }
            Kind::Arrow([a, b]) => {
                let along = sub(b, a);
                if len(along) < 1.0 {
                    continue;
                }
                let u = mul(along, 1.0 / len(along));
                let color = if on { palette.highlight } else { palette.accent };
                svg.line(a, sub(b, mul(u, 2.0)), color, LINE * 1.5, s.dashed);
                svg.head(b, u, color, 3.6);
                if s.label.is_some() || s.text.is_some() {
                    svg.label(beside(b, u, s, 1.5), s, if on { palette.highlight } else { palette.text }, on);
                }
            }
            Kind::Arc(c) => {
                // Angles counterclockwise from the right, as on paper; the design space's y is down.
                let at = |deg: f64| {
                    let r = deg.to_radians();
                    [c[0] + s.radius * cruncha_units::jsmath::cos(r), c[1] - s.radius * cruncha_units::jsmath::sin(r)]
                };
                let (p0, p1) = (at(s.from), at(s.to));
                svg.grow(c, s.radius + 0.5);
                let sweep = s.to - s.from;
                let large = if sweep.abs() > 180.0 { 1 } else { 0 };
                let dir = if sweep > 0.0 { 0 } else { 1 };
                let color = if on {
                    palette.highlight
                } else if s.accent {
                    palette.accent
                } else {
                    palette.line
                };
                let d = format!("M{} {}A{} {} 0 {large} {dir} {} {}", n(p0[0]), n(p0[1]), n(s.radius), n(s.radius), n(p1[0]), n(p1[1]));
                svg.path(&d, None, Some((color, if on { LINE * 2.0 } else { LINE * 1.2 })), s.dashed);
                if s.head {
                    // The tangent at `to`, in the direction of travel.
                    let r = s.to.to_radians();
                    let sign = sweep.signum();
                    let u = [-cruncha_units::jsmath::sin(r) * sign, -cruncha_units::jsmath::cos(r) * sign];
                    svg.head(p1, u, color, 3.0);
                }
                if s.label.is_some() || s.text.is_some() {
                    let mid = at((s.from + s.to) / 2.0);
                    let out = sub(mid, c);
                    let out = mul(out, 1.0 / len(out).max(1e-9));
                    svg.label(beside(mid, out, s, 1.5), s, text_color, on);
                }
            }
            Kind::Ground([a, b]) => {
                let along = sub(b, a);
                if len(along) < 1.0 {
                    continue;
                }
                let u = mul(along, 1.0 / len(along));
                let away: P = match s.side.as_deref().unwrap_or("below") {
                    "above" => [0.0, -1.0],
                    "left" => [-1.0, 0.0],
                    "right" => [1.0, 0.0],
                    _ => [0.0, 1.0],
                };
                svg.line(a, b, edge, LINE * 1.3, false);
                // Hatching: short strokes slanting away from the line, every 3 units.
                let count = (len(along) / 3.0).floor() as usize;
                let slant = add(mul(away, 2.6), mul(u, -1.8));
                for k in 0..=count {
                    let p = add(a, mul(u, (k as f64) * len(along) / (count.max(1) as f64)));
                    svg.line(p, add(p, slant), palette.quiet, LINE * 0.6, false);
                }
                if s.label.is_some() || s.text.is_some() {
                    let mid = mul(add(a, b), 0.5);
                    svg.label(beside(add(mid, mul(away, 2.6)), away, s, 1.5), s, text_color, on);
                }
            }
        }
    }
    svg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short_and_stable() {
        assert_eq!(n(1.0), "1");
        assert_eq!(n(1.25), "1.25");
        assert_eq!(n(-0.001), "0");
        assert_eq!(n(2.0 / 3.0), "0.67");
    }

    #[test]
    fn text_is_escaped() {
        assert_eq!(esc("<a href='x'>&"), "&lt;a href=&#39;x&#39;&gt;&amp;");
    }

    #[test]
    fn names_are_set_as_calcs_set_them() {
        assert_eq!(
            name_spans("τ_all"),
            "<tspan font-style=\"italic\">τ</tspan><tspan dy=\"1.8\" font-size=\"4.32\">all</tspan>"
        );
        assert!(name_spans("d_(k,max)").ends_with(">k,max</tspan>"));
        assert!(name_spans("L_w").contains("font-style=\"italic\">w<"));
    }
}
