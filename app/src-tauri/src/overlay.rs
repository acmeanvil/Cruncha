// SPDX-License-Identifier: GPL-3.0-or-later
//! Image annotations (ADR-0031 §11, item 10): an image block's `overlay` shapes as SVG, the
//! same markup the editor draws (`app/src/lib/editor/overlay.ts`; the shared fixture
//! `fixtures/overlay.json` holds both to it). Reports place the SVG over the picture as vector;
//! `view_image` and Copy image get it drawn onto the pixels with `resvg`.

use serde_json::Value;

const TYPES: [&str; 6] = ["arrow", "line", "rect", "ellipse", "text", "leader"];
const DEFAULT_COLOR: &str = "#d62728";

/// One annotation, normalized as the editor stores it.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub kind: String,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub color: String,
    /// Stroke width and text size, as fractions of the frame's width.
    pub width: f64,
    pub text: String,
    pub size: f64,
}

fn r4(n: f64) -> f64 {
    (n * 1e4).round() / 1e4
}

/// The shapes in an `overlay` (JSON text): anything that isn't an object is dropped.
pub fn shapes(overlay: &str) -> Vec<Shape> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(overlay) else { return Vec::new() };
    items
        .iter()
        .filter(|v| v.is_object())
        .map(|v| {
            let n = |k: &str, d: f64| v[k].as_f64().filter(|x| x.is_finite()).unwrap_or(d);
            let color = v["color"].as_str().filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|h| h.is_ascii_hexdigit()));
            Shape {
                kind: v["type"].as_str().unwrap_or_default().to_owned(),
                x1: r4(n("x1", 0.0)),
                y1: r4(n("y1", 0.0)),
                x2: r4(n("x2", 0.0)),
                y2: r4(n("y2", 0.0)),
                color: color.map_or(DEFAULT_COLOR.to_owned(), str::to_ascii_lowercase),
                width: r4(n("width", 0.004).clamp(0.0005, 0.05)),
                text: v["text"].as_str().unwrap_or_default().to_owned(),
                size: r4(n("size", 0.032).clamp(0.005, 0.2)),
            }
        })
        .collect()
}

/// How many shapes this build can't draw (a newer Cruncha's).
pub fn unknown(shapes: &[Shape]) -> usize {
    shapes.iter().filter(|s| !TYPES.contains(&s.kind.as_str())).count()
}

/// A number as the editor writes it: JavaScript's `Math.round(n * 100) / 100`, two decimals at
/// most, no trailing zeros.
fn num(n: f64) -> String {
    let r = (n * 100.0 + 0.5).floor() / 100.0;
    let s = format!("{r:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_owned() }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// An arrowhead at (x, y) pointing from (fx, fy): its points and where the line stops.
fn head(fx: f64, fy: f64, x: f64, y: f64, sw: f64, frame_w: f64) -> (String, f64, f64) {
    let len = (x - fx).hypot(y - fy);
    let len = if len == 0.0 { 1.0 } else { len };
    let l = (len * 0.6).min(sw * 4.0 + frame_w * 0.012);
    let (ux, uy) = ((x - fx) / len, (y - fy) / len);
    let (bx, by) = (x - ux * l, y - uy * l);
    let h = l * 0.45;
    let pts = [(x, y), (bx - uy * h, by + ux * h), (bx + uy * h, by - ux * h)];
    (pts.iter().map(|(a, b)| format!("{},{}", num(*a), num(*b))).collect::<Vec<_>>().join(" "), bx, by)
}

/// Inter's advance widths for U+0020 to U+007E, in ems (to 3 places); `overlay.ts` has the same.
const ADVANCE: [f64; 95] = [
    0.281, 0.288, 0.466, 0.633, 0.642, 0.982, 0.644, 0.3, 0.365, 0.365, 0.501, 0.662, 0.288, 0.46, 0.288, 0.36, 0.631, 0.407, 0.61,
    0.618, 0.646, 0.593, 0.62, 0.566, 0.619, 0.62, 0.288, 0.302, 0.662, 0.662, 0.662, 0.511, 0.966, 0.69, 0.654, 0.73, 0.722, 0.601,
    0.59, 0.746, 0.743, 0.269, 0.571, 0.672, 0.565, 0.903, 0.753, 0.765, 0.639, 0.765, 0.644, 0.642, 0.646, 0.744, 0.69, 0.985, 0.682,
    0.679, 0.629, 0.365, 0.36, 0.365, 0.471, 0.456, 0.323, 0.562, 0.612, 0.571, 0.612, 0.583, 0.37, 0.613, 0.591, 0.242, 0.242, 0.549,
    0.242, 0.876, 0.591, 0.6, 0.612, 0.612, 0.376, 0.528, 0.327, 0.591, 0.562, 0.818, 0.546, 0.562, 0.552, 0.426, 0.333, 0.426, 0.662,
];

/// A line's width in ems, estimated: Inter's advances for ASCII, 1 for wide (CJK, emoji)
/// characters and 0.6 for the rest. The same arithmetic as `overlay.ts`, so both place a label
/// in the same spot (REP-12).
fn em_width(line: &str) -> f64 {
    let mut w = 0.0;
    for c in line.chars() {
        let u = u32::from(c);
        w += if (0x20..0x7f).contains(&u) {
            ADVANCE[(u - 0x20) as usize]
        } else if matches!(u, 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1FAFF | 0x20000..=0x3FFFD) {
            1.0
        } else {
            0.6
        };
    }
    w
}

/// How far to move `lo..hi` so it lies within `0..len` with `pad` to spare: not at all when it
/// does; to the start when it can't fit (the rest is clipped, the same everywhere).
fn into_frame(lo: f64, hi: f64, len: f64, pad: f64) -> f64 {
    if hi - lo + 2.0 * pad > len || lo < pad {
        pad - lo
    } else if hi > len - pad {
        len - pad - hi
    } else {
        0.0
    }
}

/// A label's lines at (`x`, `y`), kept inside the `w` × `h` frame (REP-12): moved in from an
/// edge it would run past, so the editor, the report, `view_image` and Copy image all show
/// all of it; a label larger than the frame starts at its top left corner and is clipped.
#[allow(clippy::too_many_arguments)]
fn text(t: &str, x: f64, y: f64, size: f64, color: &str, anchor: &str, w: f64, h: f64) -> String {
    let lines: Vec<&str> = t.split('\n').collect();
    let lh = size * 1.2;
    let top = y - (lines.len() - 1) as f64 * lh / 2.0 + size * 0.35;
    let pad = size * 0.2;
    let mut width: f64 = 0.0;
    for line in &lines {
        width = width.max(em_width(line) * size);
    }
    let lo = if anchor == "end" { x - width } else { x };
    let x = x + into_frame(lo, lo + width, w, pad);
    let top = top + into_frame(top - size * 0.75, top + (lines.len() - 1) as f64 * lh + size * 0.25, h, pad);
    let halo = if color == "#ffffff" { "#000000" } else { "#ffffff" };
    let common = format!("font-family=\"Inter, Helvetica, Arial, sans-serif\" font-size=\"{}\" text-anchor=\"{anchor}\"", num(size));
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let yy = num(top + i as f64 * lh);
            let body = esc(line);
            format!(
                "<text x=\"{x}\" y=\"{yy}\" {common} fill=\"none\" stroke=\"{halo}\" stroke-width=\"{sw}\" stroke-linejoin=\"round\">{body}</text><text x=\"{x}\" y=\"{yy}\" {common} fill=\"{color}\">{body}</text>",
                x = num(x),
                sw = num(size * 0.18)
            )
        })
        .collect()
}

/// The shapes as SVG over a frame of `w` × `h` shown pixels; `None` when there's nothing to draw.
pub fn svg(shapes: &[Shape], w: f64, h: f64) -> Option<String> {
    let drawn: Vec<&Shape> = shapes.iter().filter(|s| TYPES.contains(&s.kind.as_str())).collect();
    if drawn.is_empty() || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let parts: String = drawn
        .iter()
        .map(|s| {
            let (x1, y1, x2, y2) = (s.x1 * w, s.y1 * h, s.x2 * w, s.y2 * h);
            let sw = s.width * w;
            let stroke = format!("stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\" fill=\"none\"", s.color, num(sw));
            match s.kind.as_str() {
                "line" => format!("<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" {stroke}/>", num(x1), num(y1), num(x2), num(y2)),
                "arrow" => {
                    let (poly, bx, by) = head(x1, y1, x2, y2, sw, w);
                    format!(
                        "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" {stroke}/><polygon points=\"{poly}\" fill=\"{}\"/>",
                        num(x1),
                        num(y1),
                        num(bx),
                        num(by),
                        s.color
                    )
                }
                "rect" => format!(
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" {stroke}/>",
                    num(x1.min(x2)),
                    num(y1.min(y2)),
                    num((x2 - x1).abs()),
                    num((y2 - y1).abs())
                ),
                "ellipse" => format!(
                    "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" {stroke}/>",
                    num((x1 + x2) / 2.0),
                    num((y1 + y2) / 2.0),
                    num((x2 - x1).abs() / 2.0),
                    num((y2 - y1).abs() / 2.0)
                ),
                "text" => text(&s.text, x1, y1, s.size * w, &s.color, "start", w, h),
                "leader" => {
                    let (poly, bx, by) = head(x2, y2, x1, y1, sw, w);
                    let gap = s.size * w * 0.3;
                    let right = x2 >= x1;
                    format!(
                        "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" {stroke}/><polygon points=\"{poly}\" fill=\"{}\"/>{}",
                        num(x2),
                        num(y2),
                        num(bx),
                        num(by),
                        s.color,
                        text(&s.text, if right { x2 + gap } else { x2 - gap }, y2, s.size * w, &s.color, if right { "start" } else { "end" }, w, h)
                    )
                }
                _ => String::new(),
            }
        })
        .collect();
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" overflow=\"hidden\">{parts}</svg>",
        w = num(w),
        h = num(h)
    ))
}

/// The shown frame `img` (any size) with `overlay` drawn on it; `None` when there's nothing
/// to draw.
pub fn draw(img: &image::DynamicImage, overlay: &str) -> Result<Option<image::RgbaImage>, String> {
    let list = shapes(overlay);
    let (w, h) = (img.width(), img.height());
    let Some(markup) = svg(&list, f64::from(w), f64::from(h)) else { return Ok(None) };
    // The report's fonts (ADR-0041): Inter, Thai, emoji, and CJK once downloaded.
    let opts = resvg::usvg::Options { fontdb: crate::report_fonts::svg_fontdb(), ..Default::default() };
    let tree = resvg::usvg::Tree::from_str(&markup, &opts).map_err(|e| format!("annotations: {e}"))?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).ok_or("annotations: empty image")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    let mut base = img.to_rgba8();
    // tiny-skia's pixels are premultiplied: lay them over the picture.
    for (dst, src) in base.pixels_mut().zip(pixmap.pixels()) {
        let a = u32::from(src.alpha());
        if a == 0 {
            continue;
        }
        let c = src.demultiply();
        for (d, s) in dst.0.iter_mut().take(3).zip([c.red(), c.green(), c.blue()]) {
            *d = ((u32::from(s) * a + u32::from(*d) * (255 - a)) / 255) as u8;
        }
        dst.0[3] = dst.0[3].max(src.alpha());
    }
    Ok(Some(base))
}

/// `image` (PNG or JPEG bytes of the shown frame) with `overlay` drawn on it, as PNG for a PNG
/// and JPEG (quality 90) for a JPEG. Unchanged when there's nothing to draw.
pub fn compose(image: Vec<u8>, mime: &'static str, overlay: &str) -> Result<(Vec<u8>, &'static str), String> {
    if shapes(overlay).is_empty() {
        return Ok((image, mime));
    }
    let Ok(img) = image::load_from_memory(&image) else { return Ok((image, mime)) };
    let Some(base) = draw(&img, overlay)? else { return Ok((image, mime)) };
    let mut out = Vec::new();
    let mut cur = std::io::Cursor::new(&mut out);
    if mime == "image/jpeg" {
        let rgb = image::DynamicImage::ImageRgba8(base).to_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cur, 90).encode_image(&rgb).map_err(|e| e.to_string())?;
        Ok((out, "image/jpeg"))
    } else {
        image::DynamicImage::ImageRgba8(base).write_to(&mut cur, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        Ok((out, "image/png"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Value {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/lib/editor/fixtures/overlay.json");
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn the_svg_is_the_editors() {
        let f = fixture();
        let list = shapes(&f["shapes"].to_string());
        assert_eq!(list.len(), 7);
        let got = svg(&list, f["width"].as_f64().unwrap(), f["height"].as_f64().unwrap()).unwrap();
        assert_eq!(got, f["svg"].as_str().unwrap());
    }

    /// REP-12, by hand as in `overlay.test.ts`: "Peak 212 MPa" is 6.626 em, 198.78 px at 30 px,
    /// so on a 1000 px frame with a 6 px pad the label starts at 795.22, not past the edge.
    #[test]
    fn a_label_is_kept_inside_the_frame() {
        assert!((em_width("Peak 212 MPa") - 6.626).abs() < 1e-9);
        let leader = r##"[{"type":"leader","x1":0.7,"y1":0.5,"x2":0.95,"y2":0.5,"color":"#d62728","width":0.004,"text":"Peak 212 MPa","size":0.03}]"##;
        assert!(svg(&shapes(leader), 1000.0, 500.0).unwrap().contains(r#"<text x="795.22" y="260.5""#));
        let top = r##"[{"type":"text","x1":0.1,"y1":0,"text":"Peak 212 MPa","size":0.03}]"##;
        assert!(svg(&shapes(top), 1000.0, 500.0).unwrap().contains(r#"<text x="100" y="28.5""#));
        let huge = r##"[{"type":"text","x1":0.1,"y1":0,"text":"A label far too long for this picture","size":0.2}]"##;
        assert!(svg(&shapes(huge), 1000.0, 500.0).unwrap().contains(r#"<text x="40" y="190""#));
    }

    #[test]
    fn nothing_to_draw_and_unknown_kinds() {
        assert!(svg(&shapes("[]"), 10.0, 10.0).is_none());
        assert!(shapes("not json").is_empty());
        let list = shapes(r##"[{"type":"zigzag"},{"type":"line","x1":0,"y1":0,"x2":1,"y2":1,"color":"javascript:"}]"##);
        assert_eq!(unknown(&list), 1);
        assert_eq!(list[1].color, DEFAULT_COLOR);
    }

    #[test]
    fn annotations_are_drawn_onto_the_picture() {
        let img = image::RgbImage::from_pixel(200, 100, image::Rgb([255, 255, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let overlay = r##"[{"id":"r","type":"rect","x1":0.1,"y1":0.1,"x2":0.9,"y2":0.9,"color":"#d62728","width":0.02,"text":"","size":0.03},
                          {"id":"t","type":"text","x1":0.3,"y1":0.5,"x2":0,"y2":0,"color":"#000000","width":0.004,"text":"Peak","size":0.12}]"##;
        let (out, mime) = compose(png.clone(), "image/png", overlay).unwrap();
        assert_eq!(mime, "image/png");
        let shown = image::load_from_memory(&out).unwrap().to_rgb8();
        assert_eq!(shown.dimensions(), (200, 100));
        // The box's edge is red, its inside still white, and the text left dark pixels.
        let p = shown.get_pixel(20, 50).0;
        assert!(p[0] > 180 && p[1] < 80, "{p:?}");
        assert_eq!(shown.get_pixel(150, 25).0, [255, 255, 255]);
        assert!(shown.pixels().filter(|p| p.0[0] < 60 && p.0[1] < 60 && p.0[2] < 60).count() > 30, "text drawn");
        // No annotations: the bytes come back as they were.
        assert_eq!(compose(png.clone(), "image/png", "[]").unwrap().0, png);
    }
}
