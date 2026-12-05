// SPDX-License-Identifier: GPL-3.0-or-later
//! Images (ADR-0031): what an import stores, and the renditions the editor and reports show.
//!
//! **Import** ([`prepare`]) decodes every file before it is stored, within limits, so a damaged
//! or hostile file is refused with a reason. PNG, JPEG and WebP are stored as they arrive (the
//! asset is then the file itself, so importing it again stores nothing); BMP, TIFF and GIF
//! become PNG, losslessly. A file stored as it arrived keeps its EXIF orientation, which becomes
//! the block's `orient`/`flip`; a re-encoded one has the orientation applied to its pixels (and
//! loses the tag). Either way [`natural`] reads a stored image's own orientation back, for Reset
//! edits. A large image can be reduced ([`ImagePrefs`]): the format is kept and only the reduced
//! image is stored. "Reduce stored size…" ([`reduce`]) writes the image as shown, smaller.
//!
//! **Renditions** ([`Renditions`]) are the asset oriented, flipped, cropped and scaled to the
//! width it's shown at. They live in the app's cache directory, keyed by everything that made
//! them, never in the document, and can always be rebuilt.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, metadata::Orientation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Part of every rendition's key: bump it when renditions would come out differently.
/// 2: SVG text is drawn with the report's fonts only (ADR-0041), not the system's.
pub const RENDER_VERSION: &str = "cruncha-image/2";
/// Images over this many pixels are refused (decoding one would take gigabytes).
pub const MAX_PIXELS: u64 = 100_000_000;
const MAX_ALLOC: u64 = 1 << 30;
/// Rendition widths are rounded up to a multiple of this, so a resized window reuses them.
pub const WIDTH_STEP: u32 = 128;
/// JPEG quality of a reduced JPEG (stored) and of a JPEG rendition (shown).
const STORED_JPEG_QUALITY: u8 = 92;
const SHOWN_JPEG_QUALITY: u8 = 85;

/// What to do with a large image on import (Settings → Images).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OnLarge {
    #[default]
    Reduce,
    Ask,
    Keep,
}

/// Settings → Images (app-wide, ADR-0031 §3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImagePrefs {
    pub on_large: OnLarge,
    /// Large means a longest edge over this many pixels…
    pub large_px: u32,
    /// …or a file over this many megabytes.
    pub large_mb: u32,
    /// A reduced image's longest edge.
    pub reduce_to_px: u32,
    /// Renditions kept in the cache, in megabytes.
    pub cache_mb: u32,
}

impl Default for ImagePrefs {
    fn default() -> Self {
        ImagePrefs { on_large: OnLarge::Reduce, large_px: 4000, large_mb: 8, reduce_to_px: 2400, cache_mb: 500 }
    }
}

impl ImagePrefs {
    pub fn is_large(&self, px: [u32; 2], bytes: usize) -> bool {
        px[0].max(px[1]) > self.large_px || bytes as u64 > u64::from(self.large_mb) << 20
    }
}

/// An image ready to store: the bytes, and the block attributes they imply.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    /// The stored image's pixel size (before orientation).
    pub px: [u32; 2],
    pub orient: u8,
    pub flip: bool,
    /// The pixel size before a reduction.
    pub reduced: Option<[u32; 2]>,
}

fn mime_of(f: ImageFormat) -> &'static str {
    match f {
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::WebP => "image/webp",
        _ => "image/png",
    }
}

/// The largest SVG file Cruncha takes.
pub const MAX_SVG_BYTES: usize = 20 << 20;

/// Is `bytes` an SVG file (XML whose root is `<svg>`)?
pub fn is_svg(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_ascii_lowercase();
    head.trim_start_matches('\u{feff}').trim_start().starts_with('<') && head.contains("<svg")
}

/// An SVG file parsed (ADR-0031 §11): it may embed images as `data:` URLs, never load a file or
/// anything else from outside; it runs no scripts (usvg doesn't).
fn svg_tree(bytes: &[u8]) -> Result<resvg::usvg::Tree, String> {
    if bytes.len() > MAX_SVG_BYTES {
        return Err(format!("the SVG is {} MB; Cruncha takes up to {} MB", bytes.len() >> 20, MAX_SVG_BYTES >> 20));
    }
    let opts = resvg::usvg::Options {
        // The report's fonts only (ADR-0041), never the system's: an SVG's text is drawn the
        // same on every computer, and a family the set lacks is drawn in Inter.
        fontdb: crate::report_fonts::svg_fontdb(),
        font_family: "Inter".into(),
        image_href_resolver: resvg::usvg::ImageHrefResolver {
            resolve_data: resvg::usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    resvg::usvg::Tree::from_data(bytes, &opts).map_err(|e| format!("can't read the SVG: {e}"))
}

/// An SVG's own size in pixels (its width and height, or its viewBox).
fn svg_size(tree: &resvg::usvg::Tree) -> Result<[u32; 2], String> {
    let s = tree.size();
    let (w, h) = (s.width().round().max(1.0), s.height().round().max(1.0));
    if w > 50_000.0 || h > 50_000.0 {
        return Err(format!("the SVG is {w} × {h}; Cruncha takes up to 50,000 px a side"));
    }
    Ok([w as u32, h as u32])
}

/// An SVG drawn at `scale` × its own size (capped at [`MAX_PIXELS`]), transparent behind.
fn svg_pixels(tree: &resvg::usvg::Tree, scale: f64) -> Result<DynamicImage, String> {
    let [w, h] = svg_size(tree)?;
    let room = (MAX_PIXELS as f64 / (f64::from(w) * f64::from(h))).sqrt();
    let k = scale.min(room).max(1e-3);
    let (pw, ph) = (((f64::from(w) * k).round() as u32).max(1), ((f64::from(h) * k).round() as u32).max(1));
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pw, ph).ok_or("the SVG has no pixels")?;
    resvg::render(tree, resvg::tiny_skia::Transform::from_scale(pw as f32 / w as f32, ph as f32 / h as f32), &mut pixmap.as_mut());
    let mut img = image::RgbaImage::new(pw, ph);
    for (dst, src) in img.pixels_mut().zip(pixmap.pixels()) {
        let c = src.demultiply();
        *dst = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Ok(DynamicImage::ImageRgba8(img))
}

/// An SVG as PNG bytes at `scale` × its own size: a template's figure for the Templates tab
/// (ADR-0049 §3), drawn as every SVG is, by `resvg`, so the page never loads the SVG itself.
pub fn svg_png(bytes: &[u8], scale: f64) -> Result<Vec<u8>, String> {
    encode(&svg_pixels(&svg_tree(bytes)?, scale)?, ImageFormat::Png, 0)
}

/// The format of `bytes`, if it's one Cruncha takes (SVG is handled before this).
fn format_of(bytes: &[u8]) -> Result<ImageFormat, String> {
    match image::guess_format(bytes) {
        Ok(f @ (ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif | ImageFormat::Bmp | ImageFormat::Tiff)) => Ok(f),
        Ok(f) => Err(format!("{f:?} images can't be inserted; use PNG, JPEG, WebP, GIF, BMP or TIFF")),
        Err(_) => Err("not an image Cruncha can read (PNG, JPEG, WebP, GIF, BMP or TIFF)".into()),
    }
}

/// The block's `orient` (quarter turns clockwise) and `flip` (after turning) for an EXIF
/// orientation.
pub fn orient_flip(o: Orientation) -> (u8, bool) {
    match o {
        Orientation::NoTransforms => (0, false),
        Orientation::Rotate90 => (1, false),
        Orientation::Rotate180 => (2, false),
        Orientation::Rotate270 => (3, false),
        Orientation::FlipHorizontal => (0, true),
        Orientation::FlipVertical => (2, true),
        Orientation::Rotate90FlipH => (1, true),
        Orientation::Rotate270FlipH => (3, true),
    }
}

fn limits() -> Limits {
    let mut l = Limits::default();
    l.max_alloc = Some(MAX_ALLOC);
    l
}

/// Decode `bytes` (a format [`format_of`] accepts) with the limits; also its EXIF orientation.
fn decode(bytes: &[u8], format: ImageFormat) -> Result<(DynamicImage, Orientation), String> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(|e| format!("can't read the image: {e}"))?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(format!("the image is {w} × {h} pixels; Cruncha takes up to {} megapixels", MAX_PIXELS / 1_000_000));
    }
    if w == 0 || h == 0 {
        return Err("the image has no pixels".into());
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let img = DynamicImage::from_decoder(decoder).map_err(|e| format!("can't read the image: {e}"))?;
    Ok((img, orientation))
}

fn encode(img: &DynamicImage, format: ImageFormat, jpeg_quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let r = match format {
        ImageFormat::Jpeg => {
            let rgb = img.to_rgb8();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, jpeg_quality).encode_image(&rgb)
        }
        ImageFormat::WebP => image::codecs::webp::WebPEncoder::new_lossless(&mut out).encode(
            img.to_rgba8().as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        ),
        _ => img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png),
    };
    r.map_err(|e| format!("can't encode the image: {e}"))?;
    Ok(out)
}

/// What an import of `bytes` stores. `reduce_to`: the longest edge of a reduced image (`None`:
/// keep the size). PNG, JPEG and WebP that need no reduction are stored byte for byte, with
/// their EXIF orientation as `orient`/`flip`; anything re-encoded is oriented first.
pub fn prepare(bytes: &[u8], reduce_to: Option<u32>) -> Result<Prepared, String> {
    // An SVG is stored as it is, at its own size: it's never "large" and never reduced on import.
    if is_svg(bytes) {
        let px = svg_size(&svg_tree(bytes)?)?;
        return Ok(Prepared { bytes: bytes.to_vec(), mime: "image/svg+xml", px, orient: 0, flip: false, reduced: None });
    }
    let format = format_of(bytes)?;
    let (img, orientation) = decode(bytes, format)?;
    let (orient, flip) = orient_flip(orientation);
    let keep = matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP);
    let stored = if keep { format } else { ImageFormat::Png };
    let edge = img.width().max(img.height());
    match reduce_to.filter(|&t| t > 0 && edge > t) {
        Some(t) => {
            let img = oriented(img, orient, flip);
            let px = [img.width(), img.height()];
            let small = img.resize(t, t, image::imageops::FilterType::Lanczos3);
            Ok(Prepared {
                bytes: encode(&small, stored, STORED_JPEG_QUALITY)?,
                mime: mime_of(stored),
                px: [small.width(), small.height()],
                orient: 0,
                flip: false,
                reduced: Some(px),
            })
        }
        None if keep => Ok(Prepared { bytes: bytes.to_vec(), mime: mime_of(stored), px: [img.width(), img.height()], orient, flip, reduced: None }),
        None => {
            let img = oriented(img, orient, flip);
            Ok(Prepared {
                bytes: encode(&img, ImageFormat::Png, STORED_JPEG_QUALITY)?,
                mime: mime_of(stored),
                px: [img.width(), img.height()],
                orient: 0,
                flip: false,
                reduced: None,
            })
        }
    }
}

/// A stored image's own orientation (its EXIF tag; none for anything Cruncha re-encoded): what
/// Reset edits returns `orient` and `flip` to. Reads the header only. (The app reads files:
/// [`natural_file`].)
#[cfg(test)]
pub fn natural(bytes: &[u8]) -> Result<(u8, bool), String> {
    if is_svg(bytes) {
        return Ok((0, false));
    }
    let format = format_of(bytes)?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(|e| format!("can't read the image: {e}"))?;
    Ok(orient_flip(decoder.orientation().unwrap_or(Orientation::NoTransforms)))
}

/// [`natural`] for a stored file, reading only as much of it as the header needs.
pub fn natural_file(path: &Path) -> Result<(u8, bool), String> {
    let mut head = [0u8; 4096];
    let n = std::fs::File::open(path).and_then(|mut f| std::io::Read::read(&mut f, &mut head)).unwrap_or(0);
    if is_svg(&head[..n]) {
        return Ok((0, false));
    }
    let reader = ImageReader::open(path).map_err(|e| format!("can't read the image: {}", e.kind()))?;
    let mut reader = reader.with_guessed_format().map_err(|e| format!("can't read the image: {}", e.kind()))?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(|e| format!("can't read the image: {e}"))?;
    Ok(orient_flip(decoder.orientation().unwrap_or(Orientation::NoTransforms)))
}

/// The stored format "Reduce stored size…" writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReduceFormat {
    /// Lossless.
    Png,
    /// Lossy, at a quality (1–100).
    Jpeg,
}

/// "Reduce stored size…" (ADR-0031 §3): the image as `view` shows it (oriented, mirrored,
/// cropped, so the cropped-away pixels go too), with its longest edge at most `max_edge`, in
/// `format`. The result needs no orientation or crop; `reduced` is the shown size before.
pub fn reduce(src: &[u8], view: &View, max_edge: u32, format: ReduceFormat, quality: u8) -> Result<Prepared, String> {
    let (img, _) = shown(src, &View { width: 0, ..*view })?;
    let before = [img.width(), img.height()];
    let img = if max_edge > 0 && before[0].max(before[1]) > max_edge {
        img.resize(max_edge, max_edge, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let (f, q) = match format {
        ReduceFormat::Png => (ImageFormat::Png, 0),
        ReduceFormat::Jpeg => (ImageFormat::Jpeg, quality.clamp(1, 100)),
    };
    Ok(Prepared {
        bytes: encode(&img, f, q)?,
        mime: mime_of(f),
        px: [img.width(), img.height()],
        orient: 0,
        flip: false,
        reduced: Some(before),
    })
}

/// `img` turned `orient` quarter turns clockwise, then mirrored if `flip` (the block's order).
fn oriented(img: DynamicImage, orient: u8, flip: bool) -> DynamicImage {
    let img = match orient % 4 {
        1 => img.rotate90(),
        2 => img.rotate180(),
        3 => img.rotate270(),
        _ => img,
    };
    if flip { img.fliph() } else { img }
}

/// What an import does under the settings: store one image, or ask (both versions ready, so
/// the answer stores without decoding again).
#[derive(Debug)]
pub enum Planned {
    Store(Prepared),
    Ask { original: Prepared, reduced: Prepared },
}

/// Plan the import of `bytes`. `decision`: the user's answer to "reduce?" when the settings
/// ask (`Some(true)` reduce, `Some(false)` keep); it overrides the setting for large images.
pub fn plan(bytes: &[u8], prefs: &ImagePrefs, decision: Option<bool>) -> Result<Planned, String> {
    if is_svg(bytes) {
        return Ok(Planned::Store(prepare(bytes, None)?));
    }
    let px = dimensions(bytes)?;
    if !prefs.is_large(px, bytes.len()) {
        return Ok(Planned::Store(prepare(bytes, None)?));
    }
    let to = Some(prefs.reduce_to_px);
    Ok(match (decision, prefs.on_large) {
        (Some(true), _) | (None, OnLarge::Reduce) => Planned::Store(prepare(bytes, to)?),
        (Some(false), _) | (None, OnLarge::Keep) => Planned::Store(prepare(bytes, None)?),
        (None, OnLarge::Ask) => {
            let original = prepare(bytes, None)?;
            let reduced = prepare(bytes, to)?;
            if reduced.reduced.is_none() {
                // Large by file size only, with no edge over the target: nothing to reduce.
                Planned::Store(original)
            } else {
                Planned::Ask { original, reduced }
            }
        }
    })
}

/// The pixel size of `bytes` without decoding the pixels.
pub fn dimensions(bytes: &[u8]) -> Result<[u32; 2], String> {
    if is_svg(bytes) {
        return svg_size(&svg_tree(bytes)?);
    }
    let format = format_of(bytes)?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits());
    let decoder = reader.into_decoder().map_err(|e| format!("can't read the image: {e}"))?;
    let (w, h) = decoder.dimensions();
    Ok([w, h])
}

// ---------------------------------------------------------------------------------------
// Renditions

/// How to show an asset: the block's orientation and crop, at a width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct View {
    pub orient: u8,
    pub flip: bool,
    /// `[x, y, w, h]` in pixels of the oriented image.
    pub crop: Option<[u32; 4]>,
    /// Width in pixels (0: the cropped image's own); never more than that.
    pub width: u32,
    /// For a report (ADR-0031 §6): a JPEG comes out at the stored quality, not the screen's.
    pub print: bool,
    /// Free rotation after the turns (ADR-0031 §11, item 12), clockwise, in hundredths of a
    /// degree; the crop is in the rotated image's pixels.
    pub angle: i32,
    /// Brightness and contrast, in hundredths (−100 to 100 each); `None`: as stored.
    pub adjust: Option<[i16; 2]>,
}

impl View {
    /// Parsed from a rendition URL's query: `o=1&f=1&c=x,y,w,h&w=960`. Unknown keys are ignored.
    pub fn from_query(q: &str) -> View {
        let mut v = View::default();
        for pair in q.split('&') {
            let (k, val) = pair.split_once('=').unwrap_or((pair, ""));
            match k {
                "o" => v.orient = val.parse::<u8>().unwrap_or(0) % 4,
                "f" => v.flip = val == "1",
                "c" => {
                    let n: Option<Vec<u32>> = val.split(',').map(|x| x.parse().ok()).collect();
                    v.crop = n.filter(|n| n.len() == 4).map(|n| [n[0], n[1], n[2], n[3]]);
                }
                "w" => v.width = val.parse().unwrap_or(0),
                "a" => v.angle = angle_of(val.parse().unwrap_or(0.0)),
                "adj" => {
                    let n: Option<Vec<f64>> = val.split(',').map(|x| x.parse().ok()).collect();
                    v.adjust = n.filter(|n| n.len() == 2).and_then(|n| adjust_of(n[0], n[1]));
                }
                _ => {}
            }
        }
        v.width = v.width.div_ceil(WIDTH_STEP) * WIDTH_STEP;
        v
    }
}

/// Degrees as the view's hundredths (within ±180°).
pub fn angle_of(deg: f64) -> i32 {
    if !deg.is_finite() {
        return 0;
    }
    (deg.clamp(-180.0, 180.0) * 100.0).round() as i32
}

/// Brightness and contrast (−1 to 1 each) as the view's hundredths; `None` when both are 0.
pub fn adjust_of(brightness: f64, contrast: f64) -> Option<[i16; 2]> {
    let h = |x: f64| if x.is_finite() { (x.clamp(-1.0, 1.0) * 100.0).round() as i16 } else { 0 };
    let (b, c) = (h(brightness), h(contrast));
    (b != 0 || c != 0).then_some([b, c])
}

impl View {
    /// How the image block `i` shows, at `width` (0: its own) and for print or screen.
    pub fn of(i: &cruncha_prose::Image, width: u32, print: bool) -> View {
        let adj: serde_json::Value = serde_json::from_str(&i.adjust).unwrap_or_default();
        View {
            orient: i.orient % 4,
            flip: i.flip,
            crop: i.crop,
            width,
            print,
            angle: angle_of(i.angle),
            adjust: adjust_of(adj["brightness"].as_f64().unwrap_or(0.0), adj["contrast"].as_f64().unwrap_or(0.0)),
        }
    }
}

/// The size of a `w` × `h` image turned `angle` (hundredths of a degree) on a canvas that holds
/// all of it (as `overlay.ts`'s `rotatedSize`).
pub fn rotated_size(w: u32, h: u32, angle: i32) -> (u32, u32) {
    if angle == 0 {
        return (w, h);
    }
    let t = f64::from(angle) / 100.0 * std::f64::consts::PI / 180.0;
    let (c, s) = (t.cos().abs(), t.sin().abs());
    let (w, h) = (f64::from(w), f64::from(h));
    ((w * c + h * s).round().max(1.0) as u32, (w * s + h * c).round().max(1.0) as u32)
}

/// `img` turned `angle` (hundredths of a degree, clockwise) on a canvas of [`rotated_size`],
/// bilinear, the corners white.
fn rotate_free(img: &DynamicImage, angle: i32) -> DynamicImage {
    let src = img.to_rgba8();
    let (w, h) = src.dimensions();
    let (ow, oh) = rotated_size(w, h, angle);
    let t = f64::from(angle) / 100.0 * std::f64::consts::PI / 180.0;
    let (c, s) = (t.cos(), t.sin());
    let (cx, cy, ocx, ocy) = (f64::from(w) / 2.0, f64::from(h) / 2.0, f64::from(ow) / 2.0, f64::from(oh) / 2.0);
    let px = |x: i64, y: i64| -> [f64; 4] {
        if x < 0 || y < 0 || x >= i64::from(w) || y >= i64::from(h) {
            [255.0, 255.0, 255.0, 255.0]
        } else {
            let p = src.get_pixel(x as u32, y as u32).0;
            [f64::from(p[0]), f64::from(p[1]), f64::from(p[2]), f64::from(p[3])]
        }
    };
    let out = image::RgbaImage::from_fn(ow, oh, |u, v| {
        // The source point under this pixel's centre: the clockwise turn undone.
        let (du, dv) = (f64::from(u) + 0.5 - ocx, f64::from(v) + 0.5 - ocy);
        let (x, y) = (du * c + dv * s + cx - 0.5, -du * s + dv * c + cy - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let (a, b, cc, d) = (px(x0, y0), px(x0 + 1, y0), px(x0, y0 + 1), px(x0 + 1, y0 + 1));
        let mut o = [0u8; 4];
        for k in 0..4 {
            let top = a[k] * (1.0 - fx) + b[k] * fx;
            let bottom = cc[k] * (1.0 - fx) + d[k] * fx;
            o[k] = (top * (1.0 - fy) + bottom * fy).round().clamp(0.0, 255.0) as u8;
        }
        image::Rgba(o)
    });
    if img.color().has_alpha() { DynamicImage::ImageRgba8(out) } else { DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(out).to_rgb8()) }
}

/// Brightness (added, ±255 at ±1) and contrast (scaled about mid-grey, ×(1 + c)), in hundredths.
fn adjusted(img: DynamicImage, [b, c]: [i16; 2]) -> DynamicImage {
    let (b, k) = (f32::from(b) / 100.0 * 255.0, 1.0 + f32::from(c) / 100.0);
    let f = |v: u8| ((f32::from(v) - 128.0) * k + 128.0 + b).round().clamp(0.0, 255.0) as u8;
    match img {
        DynamicImage::ImageRgba8(mut i) => {
            i.pixels_mut().for_each(|p| (0..3).for_each(|n| p.0[n] = f(p.0[n])));
            DynamicImage::ImageRgba8(i)
        }
        other => {
            let mut i = other.to_rgb8();
            i.pixels_mut().for_each(|p| p.0.iter_mut().for_each(|v| *v = f(*v)));
            DynamicImage::ImageRgb8(i)
        }
    }
}

/// An image block's frame in its stored image's pixels: turned, then cropped (what its
/// annotations' 0–1 coordinates span).
pub fn shown_size(i: &cruncha_prose::Image) -> (f64, f64) {
    let turned = if i.orient % 2 == 1 { [i.px[1], i.px[0]] } else { i.px };
    let (rw, rh) = rotated_size(turned[0], turned[1], angle_of(i.angle));
    let [w, h] = i.crop.map_or([rw, rh], |c| [c[2], c[3]]);
    (f64::from(w), f64::from(h))
}

/// The asset `src` shown as `view`: oriented, flipped, cropped (clamped to the image) and
/// scaled down to the width. PNG for PNG, GIF, BMP and TIFF sources and for images with
/// transparency (plots, tables, screenshots); JPEG otherwise.
pub fn render(src: &[u8], view: &View) -> Result<(Vec<u8>, &'static str), String> {
    let (img, format) = shown(src, view)?;
    let png = !matches!(format, ImageFormat::Jpeg | ImageFormat::WebP) || img.color().has_alpha();
    if png {
        Ok((encode(&img, ImageFormat::Png, 0)?, "image/png"))
    } else {
        let q = if view.print { STORED_JPEG_QUALITY } else { SHOWN_JPEG_QUALITY };
        Ok((encode(&img, ImageFormat::Jpeg, q)?, "image/jpeg"))
    }
}

/// The asset `src` shown as `view`, as pixels (Copy Image), with the source's format.
pub fn shown(src: &[u8], view: &View) -> Result<(DynamicImage, ImageFormat), String> {
    // An SVG (ADR-0031 item 13) is drawn at the size the view needs (never served as SVG); its
    // crop is in its own pixels, so it scales with the drawing.
    let (img, format, scale) = if is_svg(src) {
        let tree = svg_tree(src)?;
        let [w, h] = svg_size(&tree)?;
        let turned = if view.orient % 2 == 1 { (h, w) } else { (w, h) };
        let frame = view.crop.map_or(rotated_size(turned.0, turned.1, view.angle).0, |c| c[2]);
        let k = if view.width > 0 { f64::from(view.width) / f64::from(frame.max(1)) } else { 1.0 };
        let img = svg_pixels(&tree, k)?;
        let k = f64::from(img.width()) / f64::from(w);
        (img, ImageFormat::Png, k)
    } else {
        let format = format_of(src)?;
        (decode(src, format)?.0, format, 1.0)
    };
    let mut img = oriented(img, view.orient, view.flip);
    // Free rotation (ADR-0031 §11): on a canvas that holds all of the turned image, so a crop
    // is in its pixels. Scaled down first when the result is to be smaller (rotating the full
    // original for a screen copy would be slow); the crop scales with it.
    let mut crop = view.crop.map(|[x, y, w, h]| {
        if scale == 1.0 {
            [x, y, w, h]
        } else {
            let s = |v: u32| (f64::from(v) * scale).round() as u32;
            [s(x), s(y), s(w).max(1), s(h).max(1)]
        }
    });
    if view.angle != 0 {
        let (rw, _) = rotated_size(img.width(), img.height(), view.angle);
        let wanted = crop.map_or(rw, |c| c[2]);
        if view.width > 0 && view.width < wanted {
            let k = f64::from(view.width) / f64::from(wanted) * 1.25;
            if k < 1.0 {
                let (w, h) = (((f64::from(img.width()) * k).round() as u32).max(1), ((f64::from(img.height()) * k).round() as u32).max(1));
                let full = rotated_size(img.width(), img.height(), view.angle);
                img = img.resize_exact(w, h, image::imageops::FilterType::Triangle);
                let small = rotated_size(w, h, view.angle);
                let (sx, sy) = (f64::from(small.0) / f64::from(full.0), f64::from(small.1) / f64::from(full.1));
                crop = crop.map(|[x, y, cw, ch]| {
                    [(f64::from(x) * sx).round() as u32, (f64::from(y) * sy).round() as u32, ((f64::from(cw) * sx).round() as u32).max(1), ((f64::from(ch) * sy).round() as u32).max(1)]
                });
            }
        }
        img = rotate_free(&img, view.angle);
    }
    if let Some([x, y, w, h]) = crop {
        let (iw, ih) = (img.width(), img.height());
        let (x, y) = (x.min(iw - 1), y.min(ih - 1));
        let (w, h) = (w.clamp(1, iw - x), h.clamp(1, ih - y));
        img = img.crop_imm(x, y, w, h);
    }
    if view.width > 0 && view.width < img.width() {
        let h = (u64::from(img.height()) * u64::from(view.width) / u64::from(img.width())).max(1) as u32;
        img = img.resize_exact(view.width, h, image::imageops::FilterType::CatmullRom);
    }
    if let Some(adj) = view.adjust {
        img = adjusted(img, adj);
    }
    Ok((img, format))
}

/// Renditions on disk (the app's cache directory), trimmed to a size by least recent use.
///
/// It also knows each open document's container folder, so the `cruncha-image` scheme finds an
/// asset's file (`<root>/assets/ab/cdef…`, immutable) without the session lock: images keep
/// loading while a long command holds it.
pub struct Renditions {
    dir: PathBuf,
    max_bytes: Mutex<u64>,
    writes: Mutex<u32>,
    roots: Mutex<std::collections::HashMap<String, PathBuf>>,
}

impl Renditions {
    pub fn new(dir: PathBuf, max_mb: u32) -> Renditions {
        Renditions { dir, max_bytes: Mutex::new(u64::from(max_mb) << 20), writes: Mutex::new(0), roots: Mutex::default() }
    }

    /// Open document `doc` lives in `root` (`None`: it closed).
    pub fn set_root(&self, doc: &str, root: Option<PathBuf>) {
        let mut r = self.roots.lock().unwrap();
        match root {
            Some(p) => r.insert(doc.to_owned(), p),
            None => r.remove(doc),
        };
    }

    /// The file holding asset `hash` of open document `doc`, if it's stored there.
    pub fn asset_file(&self, doc: &str, hash: &str) -> Option<PathBuf> {
        let root = self.roots.lock().unwrap().get(doc)?.clone();
        cruncha_store::asset_file_in(&root, hash).filter(|p| p.is_file())
    }

    pub fn set_max_mb(&self, mb: u32) {
        *self.max_bytes.lock().unwrap() = u64::from(mb) << 20;
    }

    fn key(asset: &str, view: &View) -> String {
        let mut h = Sha256::new();
        h.update(RENDER_VERSION.as_bytes());
        // SVG text depends on the fonts (ADR-0041): a download of the CJK fonts makes new ones.
        h.update(crate::report_fonts::label().as_bytes());
        h.update(format!("\0{asset}\0{}\0{}\0{:?}\0{}\0{}", view.orient, view.flip, view.crop, view.width, view.print).as_bytes());
        // Added with free rotation and adjustments: unchanged keys for views without them.
        if view.angle != 0 || view.adjust.is_some() {
            h.update(format!("\0{}\0{:?}", view.angle, view.adjust).as_bytes());
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The rendition of the asset at `src` (its hash `asset`) as `view`: from the cache, or
    /// made and cached. Blocking (decodes and scales): call it off the async runtime.
    pub fn get(&self, asset: &str, src: &Path, view: &View) -> Result<(Vec<u8>, &'static str), String> {
        let key = Self::key(asset, view);
        for (ext, mime) in [("png", "image/png"), ("jpg", "image/jpeg")] {
            let p = self.dir.join(format!("{key}.{ext}"));
            if let Ok(bytes) = std::fs::read(&p) {
                // Touch it, so trimming keeps what's in use.
                let _ = std::fs::File::options().write(true).open(&p).and_then(|f| f.set_modified(std::time::SystemTime::now()));
                return Ok((bytes, mime));
            }
        }
        let bytes = std::fs::read(src).map_err(|e| format!("image {}: {e}", &asset[..asset.len().min(12)]))?;
        let (out, mime) = render(&bytes, view)?;
        let ext = if mime == "image/png" { "png" } else { "jpg" };
        if std::fs::create_dir_all(&self.dir).is_ok() {
            let tmp = self.dir.join(format!(".{key}.{}.tmp", ulid::Ulid::generate()));
            if std::fs::write(&tmp, &out).is_ok() {
                let _ = std::fs::rename(&tmp, self.dir.join(format!("{key}.{ext}")));
            }
            let mut w = self.writes.lock().unwrap();
            *w += 1;
            if *w % 50 == 1 {
                let _ = self.trim();
            }
        }
        Ok((out, mime))
    }

    /// Bytes of renditions on disk.
    pub fn size_bytes(&self) -> u64 {
        self.files().iter().map(|(_, n, _)| n).sum()
    }

    fn files(&self) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else { return vec![] };
        rd.flatten()
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                m.is_file().then(|| (e.path(), m.len(), m.modified().unwrap_or(std::time::UNIX_EPOCH)))
            })
            .collect()
    }

    /// Delete the least recently used renditions until the cache is under 90 % of its limit.
    pub fn trim(&self) -> std::io::Result<usize> {
        let max = *self.max_bytes.lock().unwrap();
        let mut files = self.files();
        let mut total: u64 = files.iter().map(|(_, n, _)| n).sum();
        if total <= max {
            return Ok(0);
        }
        files.sort_by_key(|(_, _, t)| *t);
        let mut removed = 0;
        for (p, n, _) in files {
            if total <= max / 10 * 9 {
                break;
            }
            std::fs::remove_file(p)?;
            total -= n;
            removed += 1;
        }
        Ok(removed)
    }

    /// Delete every rendition ("Clear image cache"). Returns the bytes freed.
    pub fn clear(&self) -> u64 {
        let mut freed = 0;
        for (p, n, _) in self.files() {
            if std::fs::remove_file(p).is_ok() {
                freed += n;
            }
        }
        freed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    /// A gradient, so scaling and cropping change it measurably.
    fn picture(w: u32, h: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| Rgb([(x * 255 / w) as u8, (y * 255 / h) as u8, 128])))
    }

    fn file(img: &DynamicImage, f: ImageFormat) -> Vec<u8> {
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), f).unwrap();
        out
    }

    #[test]
    fn svg_is_stored_as_it_is_and_shown_only_as_pixels() {
        let secret = std::env::temp_dir().join("cruncha-svg-test-secret.png");
        std::fs::write(&secret, file(&picture(8, 8), ImageFormat::Png)).unwrap();
        let svg = format!(
            r##"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100" height="50" viewBox="0 0 100 50">
  <script>alert(1)</script>
  <rect x="0" y="0" width="50" height="50" fill="#ff0000"/>
  <rect x="50" y="0" width="50" height="50" fill="#0000ff"/>
  <image x="0" y="0" width="100" height="50" xlink:href="{}"/>
  <text x="5" y="45" font-size="10">σ = 212 MPa</text>
</svg>"##,
            secret.display()
        );
        let bytes = svg.as_bytes();
        assert!(is_svg(bytes) && !is_svg(&file(&picture(8, 8), ImageFormat::Png)));
        let p = prepare(bytes, Some(10)).unwrap();
        assert_eq!((p.mime, p.px, p.bytes.as_slice(), p.reduced), ("image/svg+xml", [100, 50], bytes, None), "stored as it is, never reduced");
        assert!(matches!(plan(bytes, &ImagePrefs { large_px: 10, ..Default::default() }, None), Ok(Planned::Store(_))));
        assert_eq!(dimensions(bytes).unwrap(), [100, 50]);
        // Drawn at the width asked for (vector: sharper, not upscaled pixels), as PNG.
        let (out, mime) = render(bytes, &View { width: 400, ..View::default() }).unwrap();
        let img = image::load_from_memory(&out).unwrap().to_rgba8();
        assert_eq!((mime, img.dimensions()), ("image/png", (400, 200)));
        assert_eq!(img.get_pixel(100, 20).0[..3], [255, 0, 0], "the local file wasn't drawn over it");
        // A crop is in the SVG's own pixels: the right half, drawn 200 wide.
        let (c, _) = shown(bytes, &View { crop: Some([50, 0, 50, 50]), width: 200, ..View::default() }).unwrap();
        let c = c.to_rgba8();
        assert_eq!(c.dimensions(), (200, 200));
        assert_eq!(c.get_pixel(100, 30).0[..3], [0, 0, 255]);
        // Text is drawn (dark pixels near the bottom left).
        assert!(img.enumerate_pixels().filter(|(x, y, p)| *x < 300 && *y > 120 && p.0[0] < 100 && p.0[2] < 100).count() > 20);
        let _ = std::fs::remove_file(secret);
    }

    #[test]
    fn free_rotation_and_adjustments() {
        let src = file(&picture(200, 100), ImageFormat::Png);
        // 90° by angle matches a quarter turn (bilinear: within a level or two).
        let (a, _) = shown(&src, &View { angle: 9000, ..View::default() }).unwrap();
        let (b, _) = shown(&src, &View { orient: 1, ..View::default() }).unwrap();
        assert_eq!((a.width(), a.height()), (100, 200));
        let (a, b) = (a.to_rgb8(), b.to_rgb8());
        let worst = a.pixels().zip(b.pixels()).flat_map(|(p, q)| (0..3).map(move |k| (i16::from(p.0[k]) - i16::from(q.0[k])).abs())).max().unwrap();
        assert!(worst <= 3, "{worst}");
        // 10°: a canvas that holds it all, white in the corners; a crop is in its pixels.
        assert_eq!(rotated_size(200, 100, 1000), (214, 133));
        let (r, _) = shown(&src, &View { angle: 1000, ..View::default() }).unwrap();
        assert_eq!((r.width(), r.height()), (214, 133));
        assert_eq!(r.to_rgb8().get_pixel(0, 0).0, [255, 255, 255]);
        let (c, _) = shown(&src, &View { angle: 1000, crop: Some([20, 20, 150, 80]), width: 75, ..View::default() }).unwrap();
        assert_eq!((c.width(), c.height()), (75, 40));
        // Brightness up, contrast down: a mid-grey gets lighter, the extremes closer to it.
        let grey = file(&DynamicImage::ImageRgb8(RgbImage::from_fn(4, 1, |x, _| Rgb([[0, 128, 255, 64][x as usize]; 3]))), ImageFormat::Png);
        let (g, _) = shown(&grey, &View { adjust: adjust_of(0.1, -0.5), ..View::default() }).unwrap();
        let v: Vec<u8> = g.to_rgb8().pixels().map(|p| p.0[0]).collect();
        assert_eq!(v, vec![90, 154, 217, 122]);
        assert_eq!(adjust_of(0.0, 0.0), None);
        // The URL carries both; a view without them keeps its old cache key.
        let q = View::from_query("o=0&f=0&a=-2.5&adj=0.1,-0.05&w=640");
        assert_eq!((q.angle, q.adjust), (-250, Some([10, -5])));
        assert_eq!(Renditions::key("x", &View::default()), Renditions::key("x", &View { angle: 0, adjust: None, ..View::default() }));
        assert_ne!(Renditions::key("x", &View::default()), Renditions::key("x", &q));
    }

    #[test]
    fn png_jpeg_and_webp_are_stored_as_they_arrive() {
        for f in [ImageFormat::Png, ImageFormat::Jpeg] {
            let bytes = file(&picture(64, 32), f);
            let p = prepare(&bytes, None).unwrap();
            assert_eq!(p.bytes, bytes, "{f:?}");
            assert_eq!((p.px, p.orient, p.flip, p.reduced), ([64, 32], 0, false, None));
        }
        assert_eq!(prepare(&file(&picture(8, 8), ImageFormat::Jpeg), None).unwrap().mime, "image/jpeg");
    }

    #[test]
    fn bmp_tiff_and_gif_become_png_without_loss() {
        let img = picture(40, 30);
        for f in [ImageFormat::Bmp, ImageFormat::Tiff, ImageFormat::Gif] {
            let p = prepare(&file(&img, f), None).unwrap();
            assert_eq!((p.mime, p.px), ("image/png", [40, 30]), "{f:?}");
            let back = image::load_from_memory(&p.bytes).unwrap();
            if f != ImageFormat::Gif {
                // GIF has a palette of 256 colours; the others are exact.
                assert_eq!(back.to_rgb8(), img.to_rgb8(), "{f:?}");
            }
        }
    }

    #[test]
    fn a_large_image_is_reduced_in_its_own_format() {
        let bytes = file(&picture(5000, 2500), ImageFormat::Png);
        let p = prepare(&bytes, Some(2400)).unwrap();
        assert_eq!((p.mime, p.px, p.reduced), ("image/png", [2400, 1200], Some([5000, 2500])));
        assert!(p.bytes.len() < bytes.len());
        assert!(prepare(&bytes, Some(6000)).unwrap().reduced.is_none(), "already small enough");
        let prefs = ImagePrefs::default();
        assert!(prefs.is_large([5000, 2500], 1000) && prefs.is_large([10, 10], 9 << 20) && !prefs.is_large([4000, 3000], 1 << 20));
    }

    #[test]
    fn the_settings_decide_whether_a_large_import_is_reduced() {
        let big = file(&picture(5000, 100), ImageFormat::Png);
        let small = file(&picture(100, 100), ImageFormat::Png);
        let with = |on_large| ImagePrefs { on_large, ..ImagePrefs::default() };
        let stored = |p: Planned| match p {
            Planned::Store(p) => p,
            Planned::Ask { .. } => panic!("asked"),
        };
        assert_eq!(stored(plan(&big, &with(OnLarge::Reduce), None).unwrap()).reduced, Some([5000, 100]));
        assert_eq!(stored(plan(&big, &with(OnLarge::Keep), None).unwrap()).reduced, None);
        assert!(matches!(plan(&big, &with(OnLarge::Ask), None).unwrap(), Planned::Ask { .. }));
        // The answer to the question wins over the setting; small images are never touched.
        assert_eq!(stored(plan(&big, &with(OnLarge::Ask), Some(false)).unwrap()).px, [5000, 100]);
        assert_eq!(stored(plan(&big, &with(OnLarge::Keep), Some(true)).unwrap()).px, [2400, 48]);
        assert_eq!(stored(plan(&small, &with(OnLarge::Reduce), Some(true)).unwrap()).bytes, small);
    }

    #[test]
    fn what_isnt_a_usable_image_is_refused_with_a_reason() {
        assert!(prepare(b"not an image at all", None).unwrap_err().contains("PNG"));
        // SVG is taken (item 13), but not a broken one.
        assert!(prepare(b"<svg xmlns='http://www.w3.org/2000/svg'><rect", None).unwrap_err().contains("SVG"));
        let mut truncated = file(&picture(64, 64), ImageFormat::Png);
        truncated.truncate(80);
        assert!(prepare(&truncated, None).is_err());
        // A BMP whose header claims 20000 × 20000 pixels is refused before decoding.
        let mut huge = file(&picture(4, 4), ImageFormat::Bmp);
        huge[18..22].copy_from_slice(&20000i32.to_le_bytes());
        huge[22..26].copy_from_slice(&20000i32.to_le_bytes());
        assert!(prepare(&huge, None).unwrap_err().contains("megapixels"));
    }

    #[test]
    fn reduce_writes_the_image_as_shown_smaller() {
        // 400 × 200, a quarter turn (200 × 400), the top half cropped (200 × 200), at most 100.
        let src = file(&picture(400, 200), ImageFormat::Png);
        let v = View { orient: 1, flip: true, crop: Some([0, 0, 200, 200]), width: 0, ..View::default() };
        let p = reduce(&src, &v, 100, ReduceFormat::Png, 0).unwrap();
        assert_eq!((p.mime, p.px, p.orient, p.flip, p.reduced), ("image/png", [100, 100], 0, false, Some([200, 200])));
        // The same pixels as the rendition of that view at that width, so the block shows the same.
        let shown = image::load_from_memory(&render(&src, &View { width: 100, ..v }).unwrap().0).unwrap();
        let got = image::load_from_memory(&p.bytes).unwrap();
        let close = shown.to_rgb8().pixels().zip(got.to_rgb8().pixels()).all(|(a, b)| a.0.iter().zip(b.0).all(|(x, y)| x.abs_diff(y) <= 24));
        assert!(close, "reduced image differs from the shown one");
        // JPEG at a quality; a larger edge than the image keeps its size; nothing to orient after.
        let j = reduce(&src, &View::default(), 4000, ReduceFormat::Jpeg, 70).unwrap();
        assert_eq!((j.mime, j.px), ("image/jpeg", [400, 200]));
        assert_eq!(natural(&j.bytes).unwrap(), (0, false));
        assert_eq!(natural(&src).unwrap(), (0, false));
    }

    #[test]
    fn exif_orientations_map_to_turns_then_a_mirror() {
        assert_eq!(orient_flip(Orientation::Rotate90), (1, false));
        assert_eq!(orient_flip(Orientation::FlipVertical), (2, true));
        assert_eq!(orient_flip(Orientation::Rotate270FlipH), (3, true));
    }

    #[test]
    fn a_rendition_is_oriented_cropped_and_scaled() {
        let src = file(&picture(400, 200), ImageFormat::Png);
        // A quarter turn makes it 200 × 400; the crop takes the top half; width 64 → 64 × 64.
        let v = View { orient: 1, flip: false, crop: Some([0, 0, 200, 200]), width: 64, ..View::default() };
        let (out, mime) = render(&src, &v).unwrap();
        assert_eq!(mime, "image/png");
        let img = image::load_from_memory(&out).unwrap();
        assert_eq!((img.width(), img.height()), (64, 64));
        // Never upscaled; a crop past the edge is clamped.
        let v = View { crop: Some([300, 150, 500, 500]), width: 4096, ..View::default() };
        let img = image::load_from_memory(&render(&src, &v).unwrap().0).unwrap();
        assert_eq!((img.width(), img.height()), (100, 50));
        // A JPEG without transparency shows as JPEG; transparency forces PNG.
        assert_eq!(render(&file(&picture(32, 32), ImageFormat::Jpeg), &View::default()).unwrap().1, "image/jpeg");
        let clear = DynamicImage::ImageRgba8(RgbaImage::from_pixel(8, 8, Rgba([0, 0, 0, 0])));
        assert_eq!(render(&file(&clear, ImageFormat::WebP), &View::default()).unwrap().1, "image/png");
    }

    #[test]
    fn query_widths_round_up_so_resizes_share_renditions() {
        let v = View::from_query("o=5&f=1&c=1,2,3,4&w=900&x=y");
        assert_eq!(v, View { orient: 1, flip: true, crop: Some([1, 2, 3, 4]), width: 1024, ..View::default() });
        assert_eq!(View::from_query("c=1,2").crop, None);
    }

    #[test]
    fn renditions_are_cached_and_trimmed_by_least_recent_use() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("asset");
        std::fs::write(&src, file(&picture(300, 300), ImageFormat::Png)).unwrap();
        let cache = Renditions::new(dir.path().join("cache"), 1);
        let a = View { width: 128, ..View::default() };
        let first = cache.get("abc", &src, &a).unwrap();
        std::fs::remove_file(&src).unwrap();
        assert_eq!(cache.get("abc", &src, &a).unwrap(), first, "served from the cache");
        assert!(cache.size_bytes() > 0);
        cache.set_max_mb(0);
        assert!(cache.trim().unwrap() > 0);
        assert_eq!(cache.size_bytes(), 0);
        assert!(cache.get("abc", &src, &a).is_err(), "rebuilt from the asset, which is gone");
    }
}
