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
pub const RENDER_VERSION: &str = "cruncha-image/1";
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

/// The format of `bytes`, if it's one Cruncha takes.
fn format_of(bytes: &[u8]) -> Result<ImageFormat, String> {
    let head = &bytes[..bytes.len().min(256)];
    if String::from_utf8_lossy(head).trim_start().starts_with('<') {
        return Err("SVG and other vector files can't be inserted yet; export the image as PNG".into());
    }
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
    let format = format_of(bytes)?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(|e| format!("can't read the image: {e}"))?;
    Ok(orient_flip(decoder.orientation().unwrap_or(Orientation::NoTransforms)))
}

/// [`natural`] for a stored file, reading only as much of it as the header needs.
pub fn natural_file(path: &Path) -> Result<(u8, bool), String> {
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
                _ => {}
            }
        }
        v.width = v.width.div_ceil(WIDTH_STEP) * WIDTH_STEP;
        v
    }
}

/// An image block's frame in its stored image's pixels: turned, then cropped (what its
/// annotations' 0–1 coordinates span).
pub fn shown_size(i: &cruncha_prose::Image) -> (f64, f64) {
    let turned = if i.orient % 2 == 1 { [i.px[1], i.px[0]] } else { i.px };
    let [w, h] = i.crop.map_or(turned, |c| [c[2], c[3]]);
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
    let format = format_of(src)?;
    let (img, _) = decode(src, format)?;
    let mut img = oriented(img, view.orient, view.flip);
    if let Some([x, y, w, h]) = view.crop {
        let (iw, ih) = (img.width(), img.height());
        let (x, y) = (x.min(iw - 1), y.min(ih - 1));
        let (w, h) = (w.clamp(1, iw - x), h.clamp(1, ih - y));
        img = img.crop_imm(x, y, w, h);
    }
    if view.width > 0 && view.width < img.width() {
        let h = (u64::from(img.height()) * u64::from(view.width) / u64::from(img.width())).max(1) as u32;
        img = img.resize_exact(view.width, h, image::imageops::FilterType::CatmullRom);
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
        h.update(format!("\0{asset}\0{}\0{}\0{:?}\0{}\0{}", view.orient, view.flip, view.crop, view.width, view.print).as_bytes());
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
        assert!(prepare(b"<svg xmlns='http://www.w3.org/2000/svg'/>", None).unwrap_err().contains("SVG"));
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
        let v = View { orient: 1, flip: true, crop: Some([0, 0, 200, 200]), width: 0, print: false };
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
        let v = View { orient: 1, flip: false, crop: Some([0, 0, 200, 200]), width: 64, print: false };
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
        assert_eq!(v, View { orient: 1, flip: true, crop: Some([1, 2, 3, 4]), width: 1024, print: false });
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
