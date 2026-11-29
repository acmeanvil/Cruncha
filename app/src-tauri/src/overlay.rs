// SPDX-License-Identifier: GPL-3.0-or-later
//! Image annotations (ADR-0031 §11, item 10): an image block's `overlay` shapes as SVG, the
//! same markup the editor draws (`app/src/lib/editor/overlay.ts`; the shared fixture
//! `fixtures/overlay.json` holds both to it). Reports place the SVG over the picture as vector;
//! `view_image` and Copy image get it drawn onto the pixels with `resvg`.

use std::sync::{Arc, OnceLock};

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

fn text(t: &str, x: f64, y: f64, size: f64, color: &str, anchor: &str) -> String {
    let lines: Vec<&str> = t.split('\n').collect();
    let lh = size * 1.2;
    let top = y - (lines.len() - 1) as f64 * lh / 2.0 + size * 0.35;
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
                "text" => text(&s.text, x1, y1, s.size * w, &s.color, "start"),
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
                        text(&s.text, if right { x2 + gap } else { x2 - gap }, y2, s.size * w, &s.color, if right { "start" } else { "end" })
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

/// The fonts annotations are drawn with: the report's Inter, loaded once.
fn fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    static DB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        for data in cruncha_report::BUNDLED_FONTS {
            db.load_font_data(data.to_vec());
        }
        db.set_sans_serif_family("Inter");
        Arc::new(db)
    })
    .clone()
}

/// The shown frame `img` (any size) with `overlay` drawn on it; `None` when there's nothing
/// to draw.
pub fn draw(img: &image::DynamicImage, overlay: &str) -> Result<Option<image::RgbaImage>, String> {
    let list = shapes(overlay);
    let (w, h) = (img.width(), img.height());
    let Some(markup) = svg(&list, f64::from(w), f64::from(h)) else { return Ok(None) };
    let opts = resvg::usvg::Options { fontdb: fontdb(), ..Default::default() };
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
        assert_eq!(list.len(), 6);
        let got = svg(&list, f["width"].as_f64().unwrap(), f["height"].as_f64().unwrap()).unwrap();
        assert_eq!(got, f["svg"].as_str().unwrap());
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
