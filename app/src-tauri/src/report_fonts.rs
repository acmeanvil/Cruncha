// SPDX-License-Identifier: GPL-3.0-or-later
//! The fonts reports and SVG images are drawn with (ADR-0041).
//!
//! Thai and emoji are bundled (`cruncha_report::SCRIPT_FONTS`). Chinese, Japanese and Korean
//! need Noto Sans CJK, 40 MB, so it isn't shipped: when a report has such text and the font
//! isn't here, the export says so (`ExportView.fontNeeded`) and the page asks before anything
//! is downloaded. The files are pinned (tag `Sans2.004` of notofonts/noto-cjk, by SHA-256),
//! so every computer that has them prints the same PDF; without them the characters print as
//! boxes with the existing warning, and the export still succeeds.
//!
//! They live in `<app data>/fonts/noto-sans-cjk-2.004/`, beside the Python environment, with
//! their licence. A file is used only when its size and SHA-256 match the pin (checked once per
//! process, on first use); a file that doesn't match is ignored and logged.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use cruncha_report::ExtraFonts;
use sha2::{Digest, Sha256};

use crate::applog;

/// A pinned font file.
#[derive(Debug, Clone, Copy)]
pub struct FontFile<'a> {
    pub name: &'a str,
    pub sha256: &'a str,
    pub bytes: u64,
}

/// Noto Sans CJK 2.004, the OpenType collections (each face of the five regions, Sans and
/// Sans Mono), regular and bold: the weights the report template uses.
pub const CJK: [FontFile<'static>; 2] = [
    FontFile { name: "NotoSansCJK-Regular.ttc", sha256: "b76b0433203017ca80401b2ee0dd69350349871c4b19d504c34dbdd80541690a", bytes: 19_484_784 },
    FontFile { name: "NotoSansCJK-Bold.ttc", sha256: "faa5f3656a78b2e2d450d27fe8382c778bc2b6bb5ea29c986664a6a435056ceb", bytes: 20_050_760 },
];
/// Where [`CJK`] is downloaded from: the files at a tagged release, never a branch.
pub const CJK_URL: &str = "https://raw.githubusercontent.com/notofonts/noto-cjk/Sans2.004/Sans/OTC/";
/// The face a Han character without another choice is set in (Han unification: one region's
/// forms). A house style naming another face of the collection (`Noto Sans CJK JP`, `KR`,
/// `TC`, `HK`) puts it first.
pub const CJK_FALLBACK: &str = "Noto Sans CJK SC";
const CJK_DIR: &str = "noto-sans-cjk-2.004";
const CJK_LICENSE: &str = include_str!("../../../crates/cruncha-report/fonts/LICENSE-NotoSansCJK-OFL.txt");

/// What the page shows about the downloadable fonts.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontStatus {
    pub name: String,
    pub installed: bool,
    /// Download size.
    pub bytes: u64,
}

/// A report that needs a font this computer doesn't have.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontNeed {
    pub name: String,
    pub scripts: String,
    pub bytes: u64,
}

pub fn cjk_dir(app_data: &Path) -> PathBuf {
    app_data.join("fonts").join(CJK_DIR)
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Are all of `files` in `dir`, at their pinned sizes? (The hash is checked when they load.)
pub fn present(dir: &Path, files: &[FontFile]) -> bool {
    files.iter().all(|f| std::fs::metadata(dir.join(f.name)).is_ok_and(|m| m.len() == f.bytes))
}

/// `files` from `dir` as report fonts, each checked against its pin.
pub fn load(dir: &Path, files: &[FontFile], fallback: &str) -> Result<ExtraFonts, String> {
    let mut data = Vec::new();
    for f in files {
        let bytes = std::fs::read(dir.join(f.name)).map_err(|e| format!("{}: {e}", f.name))?;
        if bytes.len() as u64 != f.bytes || sha256_hex(&bytes) != f.sha256 {
            return Err(format!("{} isn't the pinned file", f.name));
        }
        data.push(bytes);
    }
    let fonts = ExtraFonts::from_data(data, fallback);
    if fonts.is_empty() {
        return Err("the files hold no font".into());
    }
    Ok(fonts)
}

/// Download `files` from `base` (a URL ending in `/`) into `dir`: each to a `.part` file,
/// checked against its pinned SHA-256, then renamed. `progress(done, total)` is told the bytes.
/// Only `https` is allowed, and `file` for tests. A file already there and correct is kept.
pub async fn download(dir: &Path, base: &str, files: &[FontFile<'_>], progress: impl Fn(u64, u64)) -> Result<(), String> {
    let proto = if base.starts_with("file://") { "=file" } else { "=https" };
    std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make {}: {e}", dir.display()))?;
    let total: u64 = files.iter().map(|f| f.bytes).sum();
    let mut done = 0;
    progress(0, total);
    for f in files {
        let to = dir.join(f.name);
        if std::fs::read(&to).is_ok_and(|b| sha256_hex(&b) == f.sha256) {
            done += f.bytes;
            progress(done, total);
            continue;
        }
        let part = dir.join(format!("{}.part", f.name));
        let _ = std::fs::remove_file(&part);
        let url = format!("{base}{}", f.name);
        let child = cruncha_kernel_py::env::no_window(&mut tokio::process::Command::new("curl"))
            .args(["--proto", proto, "--tlsv1.2", "--silent", "--show-error", "--fail", "--location", "--output"])
            .arg(&part)
            .arg(&url)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("couldn't run curl: {e}"))?;
        let out = child.wait_with_output();
        tokio::pin!(out);
        let out = loop {
            match tokio::time::timeout(std::time::Duration::from_millis(200), &mut out).await {
                Ok(r) => break r.map_err(|e| format!("curl: {e}"))?,
                Err(_) => progress(done + std::fs::metadata(&part).map_or(0, |m| m.len()).min(f.bytes), total),
            }
        };
        if !out.status.success() {
            let _ = std::fs::remove_file(&part);
            return Err(format!("the download of {} failed: {}", f.name, String::from_utf8_lossy(&out.stderr).trim()));
        }
        let bytes = std::fs::read(&part).map_err(|e| e.to_string())?;
        if sha256_hex(&bytes) != f.sha256 {
            let _ = std::fs::remove_file(&part);
            return Err(format!("the downloaded {} didn't match its pinned checksum, so it wasn't kept", f.name));
        }
        std::fs::rename(&part, &to).map_err(|e| e.to_string())?;
        done += f.bytes;
        progress(done, total);
    }
    std::fs::write(dir.join("LICENSE-NotoSansCJK-OFL.txt"), CJK_LICENSE).map_err(|e| e.to_string())?;
    Ok(())
}

/// Is `c` Chinese, Japanese or Korean (Han, kana, Hangul, their punctuation and forms)?
pub fn is_cjk(c: char) -> bool {
    matches!(u32::from(c),
        0x1100..=0x11FF | 0x2E80..=0x2FDF | 0x3000..=0x303F | 0x3040..=0x30FF | 0x3100..=0x312F
        | 0x3130..=0x318F | 0x3190..=0x31FF | 0x3200..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF
        | 0x20000..=0x3134F)
}

/// What an export whose `missing` characters (no font of the report has them) needs.
pub fn need(missing: &[char], installed: bool) -> Option<FontNeed> {
    (!installed && missing.iter().any(|&c| is_cjk(c))).then(|| FontNeed {
        name: "Noto Sans CJK".into(),
        scripts: "Chinese, Japanese or Korean".into(),
        bytes: CJK.iter().map(|f| f.bytes).sum(),
    })
}

// ---------------------------------------------------------------------------------------
// The app's font set: one per process, reloaded after a download.

#[derive(Default)]
struct State {
    dir: Option<PathBuf>,
    cjk: Option<ExtraFonts>,
    svg: Option<Arc<resvg::usvg::fontdb::Database>>,
}

static STATE: Mutex<State> = Mutex::new(State { dir: None, cjk: None, svg: None });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the app keeps its fonts (`<app data>`); until it's set, there are no extra fonts.
pub fn init(app_data: &Path) {
    let mut s = state();
    *s = State { dir: Some(cjk_dir(app_data)), ..State::default() };
}

/// Forget what's loaded (after a download), so the next report and SVG load it.
pub fn reload() {
    let mut s = state();
    s.cjk = None;
    s.svg = None;
}

pub fn status() -> FontStatus {
    let dir = state().dir.clone();
    FontStatus {
        name: "Noto Sans CJK".into(),
        installed: dir.is_some_and(|d| present(&d, &CJK)),
        bytes: CJK.iter().map(|f| f.bytes).sum(),
    }
}

pub fn dir() -> Option<PathBuf> {
    state().dir.clone()
}

/// The downloaded fonts a report may use: none until they're downloaded and verified.
pub fn extra() -> ExtraFonts {
    let mut s = state();
    if let Some(f) = &s.cjk {
        return f.clone();
    }
    let fonts = match s.dir.clone() {
        Some(dir) if present(&dir, &CJK) => {
            let op = applog::Op::new("report", "load the CJK fonts");
            let r = load(&dir, &CJK, CJK_FALLBACK);
            drop(op);
            r.unwrap_or_else(|e| {
                applog::warn("report", format!("the CJK fonts aren't used: {e}"));
                ExtraFonts::none()
            })
        }
        _ => ExtraFonts::none(),
    };
    s.cjk = Some(fonts.clone());
    fonts
}

/// Part of a rendition's cache key: which fonts SVG text is drawn with.
pub fn label() -> &'static str {
    if extra().is_empty() { "" } else { "+noto-cjk-2.004" }
}

/// SVG images and annotations are drawn with the report's fonts and nothing else (ADR-0041):
/// Inter, the Thai and emoji fallbacks, and the downloaded CJK fonts when they're here. Every
/// generic family is Inter, so an SVG naming a font the set lacks is drawn in Inter, the same
/// on every computer; a character none of them has is drawn as Inter's missing-glyph box.
pub fn svg_fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    let cjk = extra();
    let mut s = state();
    if let Some(db) = &s.svg {
        return db.clone();
    }
    let db = Arc::new(fontdb_with(&cjk_files(&s, &cjk)));
    s.svg = Some(db.clone());
    db
}

fn cjk_files(s: &State, cjk: &ExtraFonts) -> Vec<Vec<u8>> {
    match (&s.dir, cjk.is_empty()) {
        (Some(dir), false) => CJK.iter().filter_map(|f| std::fs::read(dir.join(f.name)).ok()).collect(),
        _ => Vec::new(),
    }
}

/// A font database of the built-in fonts and `extra` files.
pub fn fontdb_with(extra: &[Vec<u8>]) -> resvg::usvg::fontdb::Database {
    let mut db = resvg::usvg::fontdb::Database::new();
    for data in cruncha_report::BUNDLED_FONTS.iter().chain(cruncha_report::SCRIPT_FONTS.iter()) {
        db.load_font_data(data.to_vec());
    }
    for data in extra {
        db.load_font_data(data.clone());
    }
    db.set_sans_serif_family("Inter");
    db.set_serif_family("Inter");
    db.set_monospace_family("Inter");
    db.set_cursive_family("Inter");
    db.set_fantasy_family("Inter");
    db
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &[u8] = include_bytes!("../../../crates/cruncha-report/tests/fixtures/cjk-fixture.ttf");

    fn fixture_pin() -> (String, u64) {
        (sha256_hex(FIXTURE), FIXTURE.len() as u64)
    }

    fn served() -> (tempfile::TempDir, String) {
        let from = tempfile::tempdir().unwrap();
        std::fs::write(from.path().join("TestCJK.ttf"), FIXTURE).unwrap();
        // A file URL on every platform: `file:///tmp/x/` or `file:///C:/Users/…/`.
        let p = from.path().to_string_lossy().replace('\\', "/");
        let base = if p.starts_with('/') { format!("file://{p}/") } else { format!("file:///{p}/") };
        (from, base)
    }

    /// The plumbing with a local fixture: downloaded with progress, checked, kept, loaded;
    /// nothing comes from the network.
    #[tokio::test]
    async fn a_pinned_font_downloads_checks_and_loads() {
        let (_from, base) = served();
        let (hash, bytes) = fixture_pin();
        let files = [FontFile { name: "TestCJK.ttf", sha256: &hash, bytes }];
        let to = tempfile::tempdir().unwrap();
        let dir = to.path().join("fonts").join("x");
        assert!(!present(&dir, &files));
        let seen = Mutex::new(Vec::new());
        download(&dir, &base, &files, |d, t| seen.lock().unwrap().push((d, t))).await.unwrap();
        let seen = seen.into_inner().unwrap();
        assert_eq!(seen.first(), Some(&(0, bytes)));
        assert_eq!(seen.last(), Some(&(bytes, bytes)));
        assert!(present(&dir, &files));
        assert!(dir.join("LICENSE-NotoSansCJK-OFL.txt").is_file(), "the licence is kept beside the font");
        assert!(!dir.join("TestCJK.ttf.part").exists());
        let fonts = load(&dir, &files, "Cruncha Test CJK").unwrap();
        assert!(fonts.covers('钢'));
        // Again: kept, not fetched.
        download(&dir, "file:///nowhere/", &files, |_, _| {}).await.unwrap();
    }

    #[tokio::test]
    async fn a_download_that_does_not_match_its_pin_is_not_kept() {
        let (_from, base) = served();
        let (_, bytes) = fixture_pin();
        let wrong = "0".repeat(64);
        let files = [FontFile { name: "TestCJK.ttf", sha256: &wrong, bytes }];
        let to = tempfile::tempdir().unwrap();
        let err = download(to.path(), &base, &files, |_, _| {}).await.unwrap_err();
        assert!(err.contains("didn't match its pinned checksum"), "{err}");
        assert!(!to.path().join("TestCJK.ttf").exists() && !to.path().join("TestCJK.ttf.part").exists());
        // A file put there by hand that isn't the pinned one isn't used either.
        std::fs::write(to.path().join("TestCJK.ttf"), FIXTURE).unwrap();
        assert!(present(to.path(), &files), "the size matches");
        assert!(load(to.path(), &files, "Cruncha Test CJK").unwrap_err().contains("isn't the pinned file"));
    }

    #[tokio::test]
    async fn a_missing_file_or_other_scheme_fails_with_a_message() {
        let (hash, bytes) = fixture_pin();
        let files = [FontFile { name: "TestCJK.ttf", sha256: &hash, bytes }];
        let to = tempfile::tempdir().unwrap();
        let err = download(to.path(), "file:///nowhere/at/all/", &files, |_, _| {}).await.unwrap_err();
        assert!(err.contains("the download of TestCJK.ttf failed"), "{err}");
        let err = download(to.path(), "http://127.0.0.1:9/", &files, |_, _| {}).await.unwrap_err();
        assert!(err.contains("failed"), "plain http isn't allowed: {err}");
    }

    /// The OFL asks for each font's notice and licence with every copy: the bundle carries them.
    #[test]
    fn the_app_ships_the_font_licences() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let res = &conf["bundle"]["resources"];
        assert_eq!(res["../../crates/cruncha-report/fonts/LICENSE-*-OFL.txt"], "licenses/fonts/", "{res}");
    }

    #[test]
    fn the_need_is_cjk_text_without_the_font() {
        assert!(need(&['钢'], false).is_some_and(|n| n.bytes == 39_535_544));
        assert!(need(&['한', 'か'], false).is_some());
        assert_eq!(need(&['钢'], true), None);
        assert_eq!(need(&['\u{1F9FF}'], false), None, "not a CJK character");
        assert!(!is_cjk('A') && !is_cjk('ก') && is_cjk('。') && is_cjk('Ａ'));
    }

    /// SVG text is drawn with the report's fonts only: an unknown family is Inter; Thai and
    /// emoji are drawn; CJK only with the extra font.
    #[test]
    fn svg_text_uses_the_report_fonts_only() {
        let draw = |svg: &str, db: resvg::usvg::fontdb::Database| -> usize {
            let opts = resvg::usvg::Options { fontdb: Arc::new(db), font_family: "Inter".into(), ..Default::default() };
            let tree = resvg::usvg::Tree::from_str(svg, &opts).unwrap();
            let mut p = resvg::tiny_skia::Pixmap::new(400, 60).unwrap();
            resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut p.as_mut());
            p.pixels().iter().filter(|px| px.alpha() > 0).count()
        };
        let svg = |family: &str, text: &str| {
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="60"><text x="5" y="40" font-family="{family}" font-size="30">{text}</text></svg>"#)
        };
        let inter = draw(&svg("Inter", "Steel 212 MPa"), fontdb_with(&[]));
        assert!(inter > 0);
        assert_eq!(draw(&svg("Comic Sans MS", "Steel 212 MPa"), fontdb_with(&[])), inter, "an unknown family is Inter");
        assert_eq!(draw(&svg("serif", "Steel 212 MPa"), fontdb_with(&[])), inter, "and so is a generic one");
        assert!(draw(&svg("Inter", "เหล็ก"), fontdb_with(&[])) > 0, "Thai");
        assert!(draw(&svg("Inter", "😀"), fontdb_with(&[])) > 0, "emoji");
        // Without a CJK font, Inter's missing-glyph box (an outline); with the fixture, its
        // filled square (800 × 800 units at 30 px: about 24 × 24 pixels).
        let without = draw(&svg("Inter", "钢"), fontdb_with(&[]));
        let with = draw(&svg("Inter", "钢"), fontdb_with(&[FIXTURE.to_vec()]));
        assert!(with >= 500 && with > without, "with the CJK font: {with} pixels, without: {without}");
    }
}
