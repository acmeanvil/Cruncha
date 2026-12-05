// SPDX-License-Identifier: GPL-3.0-or-later

//! Charts from calcs (ADR-0050): the chart a `plot(…)` calc shows, in its display units, and
//! how it is drawn.
//!
//! The calc engine samples the series (`cruncha-eval`'s `chart.rs`) and converts them to the
//! axes' units; this crate holds the result ([`Chart`]), places the axis ticks ([`ticks`]) and
//! draws it as SVG ([`render`]) for reports and previews. The editor draws the same [`Chart`]
//! itself, live. The SVG uses a closed set of elements with every text escaped, numbers to
//! three decimals and only the report's fonts, so the same chart gives the same bytes.

use cruncha_units::jsmath;
use serde::{Deserialize, Serialize};

/// A chart, its values in the units its axes show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chart {
    pub x: Axis,
    pub y: Axis,
    pub series: Vec<Series>,
    /// The y-axis starts at zero (a stress–strain curve).
    #[serde(default)]
    pub from_zero: bool,
    /// Fixed y limits; the lines are clipped to them.
    #[serde(default)]
    pub y_range: Option<[f64; 2]>,
    /// The plot's own variable, as its calc names it (`x`, `σ`): a probe kept as a calc
    /// evaluates the series' source with it.
    #[serde(default)]
    pub var: String,
}

/// An axis: what it shows and in which unit.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Axis {
    /// The name it shows (`x`, `V`), as a calc writes it.
    pub label: String,
    /// The unit as a calc writes it (`kN·m`); empty for a plain number.
    pub unit: String,
    #[serde(default)]
    pub log: bool,
}

/// One series: its points in order. Two points with one x are a jump, drawn as a vertical
/// segment (shear at a point load).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Series {
    pub label: String,
    pub points: Vec<[f64; 2]>,
    /// Data points: drawn as markers, not joined.
    #[serde(default)]
    pub markers: bool,
    /// Its y as the calc wrote it (`V(x, a, P, R_A)`), and for a curve its x, for a probe kept
    /// as a calc. Empty for data.
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub x_source: String,
}

impl Chart {
    /// The range each axis shows: the data's, with zero for `from_zero`, and the fixed y limits.
    pub fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        let mut x = [f64::INFINITY, f64::NEG_INFINITY];
        let mut y = [f64::INFINITY, f64::NEG_INFINITY];
        for s in &self.series {
            for p in &s.points {
                if self.x.log && p[0] <= 0.0 || self.y.log && p[1] <= 0.0 {
                    continue;
                }
                x = [x[0].min(p[0]), x[1].max(p[0])];
                y = [y[0].min(p[1]), y[1].max(p[1])];
            }
        }
        if !x[0].is_finite() {
            x = [0.0, 1.0];
            y = [0.0, 1.0];
        }
        if self.from_zero && !self.y.log {
            y = [y[0].min(0.0), y[1].max(0.0)];
        }
        if let Some(r) = self.y_range {
            y = r;
        }
        (widen(x, self.x.log), widen(y, self.y.log))
    }
}

/// A range with some width: a flat series gets a span around its value.
fn widen(r: [f64; 2], log: bool) -> [f64; 2] {
    if r[1] > r[0] {
        return r;
    }
    if log {
        return [r[0] / 10.0, r[0] * 10.0];
    }
    let d = if r[0] == 0.0 { 1.0 } else { r[0].abs() * 0.1 };
    [r[0] - d, r[0] + d]
}

/// Tick values for an axis over `range`: about `target` round numbers (1, 2 or 5 × 10ⁿ apart),
/// the axis widened to the ticks that enclose it. A log axis ticks each decade.
pub fn ticks(range: [f64; 2], log: bool, target: usize) -> Vec<f64> {
    if log {
        let (lo, hi) = (jsmath::log10(range[0]).floor(), jsmath::log10(range[1]).ceil());
        let n = ((hi - lo) as usize).clamp(1, 30);
        return (0..=n).map(|k| jsmath::pow(10.0, lo + k as f64)).collect();
    }
    let span = range[1] - range[0];
    let raw = span / target.max(1) as f64;
    let mag = jsmath::pow(10.0, jsmath::log10(raw).floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * mag).find(|s| span / s <= target as f64 + 0.5).unwrap_or(10.0 * mag);
    let first = (range[0] / step).floor();
    let last = (range[1] / step).ceil();
    let n = ((last - first) as usize).min(100);
    (0..=n).map(|k| clean((first + k as f64) * step)).collect()
}

/// A tick value without the binary noise of `k × step` (0.30000000000000004 → 0.3).
fn clean(x: f64) -> f64 {
    if x == 0.0 {
        return 0.0;
    }
    let digits = 12 - jsmath::log10(x.abs()).floor() as i32;
    let f = jsmath::pow(10.0, digits.clamp(-300, 300) as f64);
    (x * f).round() / f
}

/// A tick label: up to six significant digits, no trailing zeros, an exponent for the very
/// large and very small.
pub fn label(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    let a = x.abs();
    if !(1e-4..1e7).contains(&a) {
        let e = jsmath::log10(a).floor() as i32;
        let m = clean(x / jsmath::pow(10.0, e as f64));
        return format!("{}e{e}", trim(&format!("{m:.5}")));
    }
    let decimals = (5 - jsmath::log10(a).floor() as i32).clamp(0, 10) as usize;
    trim(&format!("{x:.decimals$}"))
}

fn trim(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

/// The colours a chart is drawn in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub background: Option<&'static str>,
    pub text: &'static str,
    pub axis: &'static str,
    pub grid: &'static str,
    /// Series colours, in order.
    pub series: [&'static str; 6],
    /// Dash patterns, in order, so print tells series apart without colour.
    pub dashes: [&'static str; 6],
}

/// For a document and a report.
pub const PRINT: Palette = Palette {
    background: Some("#ffffff"),
    text: "#1f2328",
    axis: "#57606a",
    grid: "#e5e7eb",
    series: ["#1f5f9e", "#c2410c", "#2e7d32", "#7b3fa0", "#a16207", "#0e7490"],
    dashes: ["", "6 3", "2 2", "8 3 2 3", "4 4", "1 3"],
};

/// The SVG size, in pixels.
pub const WIDTH: f64 = 600.0;
pub const HEIGHT: f64 = 340.0;
const LEFT: f64 = 64.0;
const RIGHT: f64 = 16.0;
const TOP: f64 = 30.0;
const BOTTOM: f64 = 44.0;
const FONT: f64 = 11.0;

fn n(x: f64) -> String {
    let r = (x * 1000.0).round() / 1000.0;
    let r = if r == 0.0 { 0.0 } else { r };
    trim(&format!("{r:.3}"))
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

/// An axis's title: the name, then its unit in parentheses.
pub fn title(a: &Axis) -> String {
    match (a.label.is_empty(), a.unit.is_empty()) {
        (_, true) => a.label.clone(),
        (true, false) => format!("({})", a.unit),
        (false, false) => format!("{} ({})", a.label, a.unit),
    }
}

/// Where a value falls along an axis, 0 to 1.
fn frac(v: f64, r: [f64; 2], log: bool) -> f64 {
    if log {
        let (a, b) = (jsmath::log10(r[0]), jsmath::log10(r[1]));
        (jsmath::log10(v.max(f64::MIN_POSITIVE)) - a) / (b - a)
    } else {
        (v - r[0]) / (r[1] - r[0])
    }
}

/// The chart as an SVG document in `palette`, [`WIDTH`] × [`HEIGHT`].
pub fn render(c: &Chart, palette: &Palette) -> String {
    let (xb, yb) = c.bounds();
    let xt = ticks(xb, c.x.log, 8);
    let yt = ticks(yb, c.y.log, 6);
    let xr = [xt[0].min(xb[0]), xt[xt.len() - 1].max(xb[1])];
    let yr = match c.y_range {
        Some(r) => r,
        None => [yt[0].min(yb[0]), yt[yt.len() - 1].max(yb[1])],
    };
    let (pw, ph) = (WIDTH - LEFT - RIGHT, HEIGHT - TOP - BOTTOM);
    let px = |v: f64| LEFT + frac(v, xr, c.x.log) * pw;
    let py = |v: f64| TOP + (1.0 - frac(v, yr, c.y.log)) * ph;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\" font-family=\"Inter, sans-serif\" font-size=\"{}\">\n",
        n(WIDTH),
        n(HEIGHT),
        n(WIDTH),
        n(HEIGHT),
        n(FONT)
    );
    if let Some(bg) = palette.background {
        out.push_str(&format!("<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"{bg}\"/>\n", n(WIDTH), n(HEIGHT)));
    }
    out.push_str(&format!(
        "<defs><clipPath id=\"plot\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath></defs>\n",
        n(LEFT),
        n(TOP),
        n(pw),
        n(ph)
    ));
    // Grid and ticks.
    for &v in xt.iter().filter(|v| **v >= xr[0] && **v <= xr[1]) {
        let x = px(v);
        out.push_str(&format!("<line x1=\"{0}\" y1=\"{1}\" x2=\"{0}\" y2=\"{2}\" stroke=\"{3}\" stroke-width=\"1\"/>\n", n(x), n(TOP), n(TOP + ph), palette.grid));
        out.push_str(&format!("<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" fill=\"{}\">{}</text>\n", n(x), n(TOP + ph + 15.0), palette.axis, esc(&label(v))));
    }
    for &v in yt.iter().filter(|v| **v >= yr[0] && **v <= yr[1]) {
        let y = py(v);
        out.push_str(&format!("<line x1=\"{0}\" y1=\"{1}\" x2=\"{2}\" y2=\"{1}\" stroke=\"{3}\" stroke-width=\"1\"/>\n", n(LEFT), n(y), n(LEFT + pw), palette.grid));
        out.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" text-anchor=\"end\" dominant-baseline=\"central\" fill=\"{}\">{}</text>\n",
            n(LEFT - 6.0),
            n(y),
            palette.axis,
            esc(&label(v))
        ));
    }
    // The zero line, when it is inside a linear axis.
    if !c.y.log && yr[0] < 0.0 && yr[1] > 0.0 {
        out.push_str(&format!("<line x1=\"{0}\" y1=\"{1}\" x2=\"{2}\" y2=\"{1}\" stroke=\"{3}\" stroke-width=\"1\"/>\n", n(LEFT), n(py(0.0)), n(LEFT + pw), palette.axis));
    }
    out.push_str(&format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1\"/>\n", n(LEFT), n(TOP), n(pw), n(ph), palette.axis));
    // Series.
    for (k, s) in c.series.iter().enumerate() {
        let color = palette.series[k % 6];
        let pts: Vec<&[f64; 2]> = s.points.iter().filter(|p| !(c.x.log && p[0] <= 0.0 || c.y.log && p[1] <= 0.0)).collect();
        if s.markers {
            for p in &pts {
                out.push_str(&format!("<circle cx=\"{}\" cy=\"{}\" r=\"3\" fill=\"{color}\" clip-path=\"url(#plot)\"/>\n", n(px(p[0])), n(py(p[1]))));
            }
            continue;
        }
        if pts.len() < 2 {
            continue;
        }
        let d: Vec<String> = pts.iter().enumerate().map(|(i, p)| format!("{}{} {}", if i == 0 { 'M' } else { 'L' }, n(px(p[0])), n(py(p[1])))).collect();
        let dash = palette.dashes[k % 6];
        let dash = if dash.is_empty() { String::new() } else { format!(" stroke-dasharray=\"{dash}\"") };
        out.push_str(&format!(
            "<path d=\"{}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"1.8\" stroke-linejoin=\"round\"{dash} clip-path=\"url(#plot)\"/>\n",
            d.join("")
        ));
    }
    // Axis titles: x below, y above the axis.
    out.push_str(&format!("<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" fill=\"{}\">{}</text>\n", n(LEFT + pw / 2.0), n(HEIGHT - 8.0), palette.text, esc(&title(&c.x))));
    out.push_str(&format!("<text x=\"{}\" y=\"{}\" fill=\"{}\">{}</text>\n", n(8.0), n(TOP - 12.0), palette.text, esc(&title(&c.y))));
    // Legend, top right, when there is more than one series.
    if c.series.len() > 1 {
        let mut x = LEFT + pw;
        for (k, s) in c.series.iter().enumerate().rev() {
            let w = s.label.chars().count() as f64 * FONT * 0.6 + 26.0;
            x -= w;
            let color = palette.series[k % 6];
            if s.markers {
                out.push_str(&format!("<circle cx=\"{}\" cy=\"{}\" r=\"3\" fill=\"{color}\"/>\n", n(x + 8.0), n(TOP - 12.0)));
            } else {
                let dash = palette.dashes[k % 6];
                let dash = if dash.is_empty() { String::new() } else { format!(" stroke-dasharray=\"{dash}\"") };
                out.push_str(&format!("<line x1=\"{0}\" y1=\"{1}\" x2=\"{2}\" y2=\"{1}\" stroke=\"{color}\" stroke-width=\"1.8\"{dash}/>\n", n(x), n(TOP - 12.0), n(x + 16.0)));
            }
            out.push_str(&format!("<text x=\"{}\" y=\"{}\" dominant-baseline=\"central\" fill=\"{}\">{}</text>\n", n(x + 20.0), n(TOP - 12.0), palette.text, esc(&s.label)));
        }
    }
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_are_round_numbers_around_the_range() {
        assert_eq!(ticks([0.0, 6.0], false, 8), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(ticks([-12.5, 37.5], false, 6), [-20.0, -10.0, 0.0, 10.0, 20.0, 30.0, 40.0]);
        assert_eq!(ticks([0.0, 0.3], false, 6), [0.0, 0.05, 0.1, 0.15, 0.2, 0.25, 0.3]);
        assert_eq!(ticks([3.0, 4000.0], true, 6), [1.0, 10.0, 100.0, 1000.0, 10000.0]);
    }

    #[test]
    fn labels_are_short() {
        assert_eq!(label(0.1 + 0.2), "0.3");
        assert_eq!(label(1500.0), "1500");
        assert_eq!(label(-2.5), "-2.5");
        assert_eq!(label(2.0e9), "2e9");
        assert_eq!(label(1.5e-6), "1.5e-6");
    }
}
