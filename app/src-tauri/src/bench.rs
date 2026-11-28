// SPDX-License-Identifier: GPL-3.0-or-later
//! ADR-0031 item 9: images at scale, measured (docs/spikes/S8-images.md). Ignored tests, run
//! in release:
//!
//! ```sh
//! CRUNCHA_BENCH_DIR=<dir> cargo test -p cruncha-app --release --lib bench::images_at_scale -- --ignored --nocapture
//! CRUNCHA_BENCH_DIR=<dir> cargo test -p cruncha-app --release --lib bench::serve_renditions -- --ignored --nocapture
//! ```
//!
//! `images_at_scale` makes 300 images of 1–15 MB (kept in `<dir>/src` for later runs) and times
//! import, commit, open, renditions and a 100-image report under "Reduce automatically" and
//! "Keep original", with the process's peak memory in each phase. `serve_renditions` serves
//! the reduced document's renditions over HTTP, through the app's own handler, for the
//! WKWebView harness in `docs/spikes/s8/` (the real editor, scrolled).

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::images::{ImagePrefs, OnLarge, View};
use crate::session::{ChangeView, ImportOutcome, Session};

const COUNT: usize = 300;
const REPORT_COUNT: usize = 100;
/// The editor's column: 880 px page less 104 + 64 px padding, at 2× (rounded to 128 as the
/// page does).
const SCREEN_WIDTH: u32 = 1536;

fn bench_dir() -> PathBuf {
    std::env::var_os("CRUNCHA_BENCH_DIR").map(PathBuf::from).expect("set CRUNCHA_BENCH_DIR")
}

/// A small deterministic generator (xorshift64*).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

/// Image `i` of the set: every third a photo-like JPEG (q 92, coarse noise), the rest
/// contour-plot-like PNGs (smooth colour bands, light noise, a white margin), sized so the
/// file lands near its target (1–15 MB, spread evenly over the set, in a shuffled order).
fn make(i: usize) -> (String, Vec<u8>) {
    let target = 1.0 + 14.0 * ((i * 7919) % COUNT) as f64 / (COUNT - 1) as f64; // MB
    let photo = i.is_multiple_of(3);
    let aspect = [4.0 / 3.0, 16.0 / 9.0, 3.0 / 2.0, 1.0, 3.0 / 4.0][i % 5];
    let mut bpp = if photo { 1.6 } else { 1.9 }; // bytes per pixel, first guess
    let mut out = Vec::new();
    for _ in 0..3 {
        let px = target * 1048576.0 / bpp;
        let w = ((px * aspect).sqrt()).round().max(64.0) as u32;
        let h = (f64::from(w) / aspect).round().max(64.0) as u32;
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (i as u64 + 1));
        let img = image::RgbImage::from_fn(w, h, |x, y| {
            let n = rng.next();
            if photo {
                let g = |s: u32| ((x * s / w.max(1) + y * 97 / h.max(1)) % 256) as i32;
                let j = |k: u32| ((n >> k) & 63) as i32 - 32;
                image::Rgb([(g(180) + j(0)).clamp(0, 255) as u8, (g(140) + j(8)).clamp(0, 255) as u8, (g(90) + j(16)).clamp(0, 255) as u8])
            } else {
                let mx = w / 12;
                if x < mx || x > w - mx || y < h / 14 || y > h - h / 14 {
                    return image::Rgb([255, 255, 255]);
                }
                let fx = f64::from(x) / f64::from(w);
                let fy = f64::from(y) / f64::from(h);
                let v = ((fx * 9.0).sin() * (fy * 7.0).cos() + fx * fy) * 0.5 + 0.5;
                let band = (v * 12.0).floor() / 12.0; // contour bands
                let j = ((n & 15) as i32) - 8;
                let c = |a: f64| ((a * 255.0) as i32 + j).clamp(0, 255) as u8;
                image::Rgb([c(band), c(1.0 - (band - 0.5).abs() * 2.0), c(1.0 - band)])
            }
        });
        out.clear();
        let mut cur = std::io::Cursor::new(&mut out);
        if photo {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cur, 92).encode_image(&img).unwrap();
        } else {
            img.write_to(&mut cur, image::ImageFormat::Png).unwrap();
        }
        let got = out.len() as f64 / 1048576.0;
        if (got / target - 1.0).abs() < 0.12 {
            break;
        }
        bpp *= got / target;
    }
    (format!("img{i:03}.{}", if photo { "jpg" } else { "png" }), out)
}

/// The set on disk (made once, in parallel).
fn source_files() -> Vec<PathBuf> {
    let dir = bench_dir().join("src");
    std::fs::create_dir_all(&dir).unwrap();
    let existing: Vec<PathBuf> = {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
        v.sort();
        v
    };
    if existing.len() == COUNT {
        return existing;
    }
    let t = Instant::now();
    let next = Arc::new(AtomicU64::new(0));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            let next = next.clone();
            let dir = dir.clone();
            s.spawn(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst) as usize;
                    if i >= COUNT {
                        break;
                    }
                    let (name, bytes) = make(i);
                    std::fs::write(dir.join(name), bytes).unwrap();
                }
            });
        }
    });
    println!("made {COUNT} images in {:.0} s", t.elapsed().as_secs_f64());
    source_files()
}

/// The process's resident memory (MB), sampled every 50 ms; `peak` resets the high mark.
struct Memory {
    peak: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

fn rss_kb() -> u64 {
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output();
    out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok()).unwrap_or(0)
}

impl Memory {
    fn start() -> Memory {
        let peak = Arc::new(AtomicU64::new(rss_kb()));
        let stop = Arc::new(AtomicBool::new(false));
        let (p, s) = (peak.clone(), stop.clone());
        std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                p.fetch_max(rss_kb(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        Memory { peak, stop }
    }
    /// Peak MB since the last call.
    fn peak(&self) -> f64 {
        let kb = self.peak.swap(rss_kb(), Ordering::Relaxed).max(rss_kb());
        kb as f64 / 1024.0
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn dir_mb(p: &Path) -> f64 {
    fn walk(p: &Path) -> u64 {
        std::fs::read_dir(p)
            .map(|d| d.flatten().map(|e| if e.path().is_dir() { walk(&e.path()) } else { e.metadata().map_or(0, |m| m.len()) }).sum())
            .unwrap_or(0)
    }
    walk(p) as f64 / 1048576.0
}

fn image_cell(order: &str, img: &crate::session::ImageView, n: usize) -> cruncha_store::Cell {
    let block = cruncha_prose::Image {
        asset: img.asset.clone(),
        mime: img.mime.clone(),
        px: img.px,
        orient: img.orient,
        flip: img.flip,
        reduced: img.reduced,
        caption: format!("Figure source {n}: load case {}", n % 7 + 1),
        origin: img.origin.clone(),
        ..Default::default()
    };
    cruncha_store::Cell::new(cruncha_store::CellKind::Prose, order, cruncha_prose::to_json(&cruncha_prose::Block::Image(Box::new(block))))
}

/// Order keys a0000, a0001, …: increasing, as the editor's are.
fn key(i: usize) -> String {
    format!("a{i:04}")
}

/// Import `files` into a new document at `path` and commit one image cell each (and a
/// paragraph between them, as a calc package has). Returns the per-image import times (ms).
async fn build(session: &mut Session, path: &Path, files: &[PathBuf]) -> (Vec<f64>, f64) {
    session.create(path).await.unwrap();
    let prefs = session.image_prefs();
    let mut times = Vec::new();
    let mut cells = Vec::new();
    for (n, f) in files.iter().enumerate() {
        let t = Instant::now();
        let planned = {
            let paths = vec![f.to_string_lossy().into_owned()];
            let prefs = prefs.clone();
            tokio::task::spawn_blocking(move || crate::session::read_image_files(paths, &prefs, None)).await.unwrap()
        };
        let out = session.store_planned(planned).await.unwrap();
        times.push(t.elapsed().as_secs_f64() * 1e3);
        let ImportOutcome::Stored { image } = &out[0] else { panic!("{:?}", out[0]) };
        cells.push(ChangeView::Upsert { cell: image_cell(&key(2 * n + 1), image, n) });
        let para = serde_json::json!({"type": "paragraph", "content": [{"type": "text", "text": format!("Notes on figure {n}: the peak is at the fillet.")}]});
        cells.push(ChangeView::Upsert { cell: cruncha_store::Cell::new(cruncha_store::CellKind::Prose, key(2 * n + 2), para.to_string()) });
    }
    let t = Instant::now();
    session.commit(cells, "bench: images").await.unwrap();
    (times, t.elapsed().as_secs_f64() * 1e3)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a benchmark: minutes and gigabytes; run in release with CRUNCHA_BENCH_DIR"]
async fn images_at_scale() {
    let files = source_files();
    let sizes: Vec<f64> = files.iter().map(|f| std::fs::metadata(f).unwrap().len() as f64 / 1048576.0).collect();
    let total: f64 = sizes.iter().sum();
    let mut s2 = sizes.clone();
    println!(
        "set: {COUNT} images, {:.0} MB in all, {:.1}–{:.1} MB (median {:.1}), {} JPEG / {} PNG",
        total,
        pct(&mut s2, 0.0),
        pct(&mut s2, 1.0),
        pct(&mut s2, 0.5),
        files.iter().filter(|f| f.extension().is_some_and(|e| e == "jpg")).count(),
        files.iter().filter(|f| f.extension().is_some_and(|e| e == "png")).count(),
    );
    let mem = Memory::start();
    println!("baseline memory: {:.0} MB", mem.peak());

    for (label, on_large) in [("reduce", OnLarge::Reduce), ("keep", OnLarge::Keep)] {
        let root = bench_dir().join(label);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let cache = root.join("cache");
        let mut session = Session::new(Some(root.join("config/preferences.json"))).with_image_cache(cache.clone());
        let mut prefs = session.prefs().clone();
        prefs.images = ImagePrefs { on_large, ..ImagePrefs::default() };
        session.set_prefs(prefs).unwrap();
        println!("\n## {label} (Settings → Images: {on_large:?})");

        // Import and commit.
        mem.peak();
        let doc_path = root.join("images.cruncha");
        let t = Instant::now();
        let (mut import, commit_ms) = build(&mut session, &doc_path, &files).await;
        let import_s = t.elapsed().as_secs_f64();
        println!(
            "import: {:.1} s for {COUNT} ({:.0} MB/s); per image median {:.0} ms, p95 {:.0} ms, max {:.0} ms; peak memory {:.0} MB",
            import_s,
            total / import_s,
            pct(&mut import, 0.5),
            pct(&mut import, 0.95),
            pct(&mut import, 1.0),
            mem.peak()
        );
        println!("commit of {} cells: {commit_ms:.0} ms; container {:.0} MB (assets {:.0} MB)", 2 * COUNT, dir_mb(&doc_path), dir_mb(&doc_path.join("assets")));
        // One edit with 300 images present.
        let cells = session.cells(None).await.unwrap();
        let mut c = cells.iter().find(|c| c.source.contains("\"image\"")).unwrap().clone();
        c.source = c.source.replace("load case", "Load case");
        let t = Instant::now();
        session.commit(vec![ChangeView::Upsert { cell: c }], "caption").await.unwrap();
        println!("one caption edit: {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
        let doc_id = session.doc_id().unwrap();
        session.close_all().await;

        // Open.
        mem.peak();
        let t = Instant::now();
        session.open(&doc_path).await.unwrap();
        let open_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let cells = session.cells(None).await.unwrap();
        println!(
            "open: {open_ms:.0} ms (+ cells {:.0} ms, {} cells); peak memory {:.0} MB",
            t.elapsed().as_secs_f64() * 1e3,
            cells.len(),
            mem.peak()
        );

        // Screen renditions: every image once at the editor's width, cold then cached, one at
        // a time (the first look at each) and four at a time (a page of them).
        let r = session.renditions();
        let images: Vec<cruncha_prose::Image> = cells
            .iter()
            .filter_map(|c| match cruncha_prose::parse_json(&c.source) {
                cruncha_prose::Block::Image(i) => Some(*i),
                _ => None,
            })
            .collect();
        let view = |i: &cruncha_prose::Image| View { orient: i.orient, flip: i.flip, crop: i.crop, width: SCREEN_WIDTH, print: false };
        mem.peak();
        let mut cold = Vec::new();
        let mut out_bytes = 0u64;
        for i in &images[..COUNT / 2] {
            let file = r.asset_file(&doc_id, &i.asset).unwrap();
            let t = Instant::now();
            let (b, _) = r.get(&i.asset, &file, &view(i)).unwrap();
            cold.push(t.elapsed().as_secs_f64() * 1e3);
            out_bytes += b.len() as u64;
        }
        let rest = &images[COUNT / 2..];
        let t = Instant::now();
        std::thread::scope(|s| {
            for chunk in rest.chunks(rest.len().div_ceil(4)) {
                let r = &r;
                let doc_id = &doc_id;
                s.spawn(move || {
                    for i in chunk {
                        let file = r.asset_file(doc_id, &i.asset).unwrap();
                        r.get(&i.asset, &file, &view(i)).unwrap();
                    }
                });
            }
        });
        let parallel = t.elapsed().as_secs_f64();
        let cold_peak = mem.peak();
        let mut warm = Vec::new();
        for i in &images {
            let file = r.asset_file(&doc_id, &i.asset).unwrap();
            let t = Instant::now();
            r.get(&i.asset, &file, &view(i)).unwrap();
            warm.push(t.elapsed().as_secs_f64() * 1e3);
        }
        println!(
            "screen renditions ({SCREEN_WIDTH} px): cold median {:.0} ms, p95 {:.0} ms, max {:.0} ms (avg {:.0} KB); 4 at a time {:.1} images/s; cached median {:.1} ms; peak memory {cold_peak:.0} MB; cache {:.0} MB",
            pct(&mut cold, 0.5),
            pct(&mut cold, 0.95),
            pct(&mut cold, 1.0),
            out_bytes as f64 / (COUNT / 2) as f64 / 1024.0,
            rest.len() as f64 / parallel,
            pct(&mut warm, 0.5),
            dir_mb(&cache)
        );
        session.close_all().await;

        // A report with 100 of them, captioned (numbered figures), at the default 200 dpi.
        let report_doc = root.join("report.cruncha");
        let (_, _) = build(&mut session, &report_doc, &files[..REPORT_COUNT]).await;
        for pass in ["cold", "warm"] {
            mem.peak();
            let t = Instant::now();
            let (report, files) = session.report_at(&Default::default()).await.unwrap();
            let gather = t.elapsed().as_secs_f64();
            let in_bytes: usize = files.iter().map(|f| f.1.len()).sum();
            let t = Instant::now();
            let pdf = cruncha_report::render(&report, files).unwrap();
            let typeset = t.elapsed().as_secs_f64();
            println!(
                "report, {REPORT_COUNT} images, {pass}: renditions {gather:.1} s ({:.0} MB), typeset {typeset:.1} s (compile {:.1} s, PDF {:.1} s); {} pages, {:.0} MB PDF; peak memory {:.0} MB",
                in_bytes as f64 / 1048576.0,
                pdf.compile_ms / 1e3,
                pdf.pdf_ms / 1e3,
                pdf.pages,
                pdf.pdf.len() as f64 / 1048576.0,
                mem.peak()
            );
        }
        session.close_all().await;
    }
}

/// Serve `<CRUNCHA_BENCH_DIR>/reduce/images.cruncha`'s renditions for the WKWebView harness:
/// `GET /cells.json` (the document's id and cells), `GET /<doc>/<asset>?…` (a rendition, through
/// the app's own handler; the cache starts empty), `GET /done` (stop). Prints a line per
/// request (ms) and a summary.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a benchmark helper: serves until the harness says done"]
async fn serve_renditions() {
    let root = bench_dir().join("reduce");
    let cache = bench_dir().join("serve-cache");
    let _ = std::fs::remove_dir_all(&cache);
    let mut session = Session::new(None).with_image_cache(cache);
    session.open(&root.join("images.cruncha")).await.unwrap();
    let doc = session.doc_id().unwrap();
    let cells = session.cells(None).await.unwrap();
    let body = serde_json::to_vec(&serde_json::json!({"doc": doc, "cells": cells})).unwrap();
    let r = session.renditions();
    let port: u16 = std::env::var("CRUNCHA_BENCH_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8731);
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
    println!("serving on http://127.0.0.1:{port}");
    let times = Arc::new(std::sync::Mutex::new(Vec::<f64>::new()));
    let done = Arc::new(AtomicBool::new(false));
    std::thread::scope(|s| {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (r, body, times, stop) = (r.clone(), body.clone(), times.clone(), done.clone());
            s.spawn(move || {
                let mut line = String::new();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                if reader.read_line(&mut line).is_err() {
                    return;
                }
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).map_or(true, |n| n == 0) || h == "\r\n" {
                        break;
                    }
                }
                let target = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let (status, mime, bytes) = if target == "/cells.json" {
                    (200, "application/json".to_owned(), body)
                } else if target == "/done" {
                    stop.store(true, Ordering::SeqCst);
                    // Wake the accept loop so it sees `done`.
                    let _ = std::net::TcpStream::connect(("127.0.0.1", port));
                    (200, "text/plain".to_owned(), b"bye".to_vec())
                } else {
                    let uri: tauri::http::Uri = format!("http://localhost{target}").parse().unwrap();
                    let t = Instant::now();
                    let resp = crate::image_response(&r, &uri);
                    let ms = t.elapsed().as_secs_f64() * 1e3;
                    times.lock().unwrap().push(ms);
                    println!("rendition {ms:.0} ms {}", &target[..target.len().min(90)]);
                    let mime = resp.headers().get("Content-Type").and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
                    (resp.status().as_u16(), mime, resp.into_body())
                };
                let head = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&bytes);
            });
            if done.load(Ordering::SeqCst) {
                break;
            }
        }
    });
    let mut t = times.lock().unwrap().clone();
    if !t.is_empty() {
        println!(
            "{} renditions served: median {:.0} ms, p95 {:.0} ms, max {:.0} ms",
            t.len(),
            pct(&mut t, 0.5),
            pct(&mut t, 0.95),
            pct(&mut t, 1.0)
        );
    }
}
