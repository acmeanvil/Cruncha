# Spike S8: images at scale (ADR-0031 item 9)

*Date: 2026-11-28. Code: `app/src-tauri/src/bench.rs` (ignored tests), `docs/spikes/s8/` (a WKWebView host and the page). Machine: Intel i7-1068NG7 MacBook (4 cores, 32 GB), macOS 26.6, release build, the WebKit that ships with macOS (as Tauri uses).*

ADR-0031 §4 promised that a document with hundreds of images stays light: the page loads only renditions, lazily, in frames whose size is known in advance, and the backend makes them off the session lock and caches them. Item 9 asked for open, scroll and memory with 300 images of 1–15 MB, and for a report with 100.

## Method

- **The set** (`bench::images_at_scale`, kept on disk between runs): 300 images, 2396 MB in all, 1.0–15.0 MB each (median 8.0 MB).
  - 100 are photo-like JPEGs: quality 92, coarse noise.
  - 200 are contour-plot-like PNGs: banded colour fields with light noise and a white margin.
  - Both kinds were made to compress badly, so they are worst cases for bytes. Real plots and screenshots compress far better, so real renditions and PDFs are smaller.
  - Aspect ratios vary from 16:9 to 3:4.
- **Backend** (`bench::images_at_scale`, one process):
  - The images are imported as the app imports them: read and planned off the lock, then stored. This runs once with Settings → Images on **Reduce automatically** (the default: over 4000 px or 8 MB → 2400 px) and once on **Keep original**.
  - One paragraph is committed between each image. The document is then closed and reopened.
  - The screen rendition is made at 1536 px, the editor's column at 2×, for every image: half one at a time, half four at a time, then all again from the cache.
  - A second document with the first 100 images, all captioned, is exported as a report at 200 dpi, twice.
  - Memory is the process's resident size, sampled every 50 ms.
- **Editor** (`docs/spikes/s8/`):
  - The page is the app's own editor: its schema, plugins and image view, bundled with rolldown. It shows the reduced document's 600 cells in the app's 880 px page column, in a 1200 × 900 WKWebView at 2×.
  - `cruncha-image` requests go to `bench::serve_renditions`, which answers through the app's own rendition handler (`image_response`) with an empty cache.
  - The page times the first paint and the first screen of images. It then scrolls the whole document at a steady 1500 px/s twice (cold, then warm), once at 6000 px/s, and jumps to 20 random places.
  - The host reads the web content process's `phys_footprint` (Activity Monitor's "Memory") at each mark, and the GPU process's.

## Results

### Backend

| | Reduce automatically (default) | Keep original |
| --- | --- | --- |
| Import, 300 images | 95.5 s (25 MB/s); per image median 322 ms, p95 831 ms, max 1.2 s | 32.8 s (73 MB/s); median 92 ms, p95 293 ms |
| Stored | 1286 MB | 2396 MB |
| Commit of 600 cells | 66 ms | 55 ms |
| One caption edit, 300 images present | 37 ms | 33 ms |
| Open (store) + read 600 cells | 35 + 9 ms | 29 + 4 ms |
| Screen rendition, not cached | median 166 ms, p95 333 ms, max 432 ms; 17 images/s four at a time | median 241 ms, p95 523 ms, max 645 ms; 12 images/s |
| Screen rendition, cached | 1.4 ms | 1.3 ms |
| Rendition cache after all 300 | 452 MB (the 500 MB default limit trims it) | 453 MB |
| Report, 100 images, not cached | renditions 5.7 s (were 17.5 s one at a time), typeset 3.0 s (compile 2.1 s, PDF 0.9 s): **8.7 s** | renditions 7.2 s (were 24.6 s), typeset 1.3 s: **8.5 s** |
| Report, 100 images, again | renditions 0.2 s, typeset 0.1 s | the same |
| Report output | 103 pages, 103 MB PDF (136 MB of print renditions; these test images compress badly) | 103 pages, 102 MB |

- **Memory:** the process peaks at 0.9–1.3 GB while importing and making renditions with reduction on, and at about 2.1–2.6 GB with Keep original (a second run; the first agreed within 15 %). A 15 MB original decodes to several hundred MB of pixels, and the allocator keeps what it has used, so these are high-water marks for the whole run, not the cost of each phase.

### Editor (WKWebView, reduced document, renditions not cached at the start)

| Measure | Value |
| --- | --- |
| Editor built (600 cells, 300 image views) | 43–76 ms |
| First paint | 120–137 ms |
| First screen of images | 340–398 ms after the editor started |
| Page height | 253,061 px |
| Steady scroll, 1500 px/s, cold | 60 fps; frame median 17 ms, p99 22 ms, max 87 ms; 1 frame over 50 ms; no image still loading on screen in any sample |
| Steady scroll, 1500 px/s, warm | 60 fps; p99 20 ms, max 40 ms; none over 50 ms |
| Steady scroll, 6000 px/s | 60 fps; p99 22 ms, max 39 ms; none over 50 ms |
| 20 jumps to random places | images on screen already drawn (median 0 ms, max 1 ms) |
| Web process memory | 45 MB after open → 710 MB after one full scroll → 890 MB after every image has been seen |
| GPU process memory | 20–100 MB |

- **The first run's 30 s first paint** was the host's first launch after it was compiled. Two later runs painted at 120 and 137 ms, and the scroll numbers above don't depend on it.

## Conclusions

1. **Opening and editing don't depend on how many images there are.**
   - A 300-image document opens in under 50 ms and paints in about 130 ms. Its first screen of images is drawn in under 0.4 s.
   - An edit commits in under 40 ms. The images are ~300-byte rows in the log; their bytes are never read for this.
2. **Scrolling holds 60 fps**, cold and warm, even at four times a fast reading speed.
   - Lazy loading starts each image early enough that none was caught loading on screen.
   - Making a rendition costs 0.2–0.3 s, off the session lock, about 17 per second. That is several times faster than a reader meets new images.
3. **Reduce automatically is the right default.**
   - It halves the stored size here: 1.3 vs 2.4 GB, and more for real photos.
   - It makes renditions about 1.5× faster.
   - It costs 0.2–0.8 s per large image, once, at import.
4. **Memory grows with what you have looked at.** WebKit keeps decoded images in memory: about 3 MB per image seen at 1536 px, ~900 MB for all 300 here, and macOS purges it under memory pressure.
   - Fine on this 32 GB machine.
   - On an 8 GB Mac, a very long image document might push other apps out of memory. If that shows up, the fix is in the image view: drop the `src` of images more than a few screens away and restore it when they come back, which the rendition cache makes cheap.
   - Not done now: nothing here needed it, and it would cost a reload flash when scrolling back.
5. **Reports.**
   - A first export of 100 images not yet cached took 17.5 s of rendition making, one image at a time. `Session::report_at` now makes the print renditions four at a time before the report is built (`report::print_renditions`), so it takes 5.7 s, and **8.7 s** with typesetting.
   - A second export of the same version is almost free: renditions are cached, and Typst memoizes the layout.
   - The PDF is as large as its print renditions. 100 noisy full-width images at 200 dpi make 100 MB; plots and screenshots make a fraction of that. A document can lower its resolution (Document settings → Report → Images) for a lighter PDF.
6. **The rendition cache's 500 MB default holds about 300 screen-size renditions of these worst-case images.** It trims the least recently used, so a larger document only remakes what scrolls back into view after a long time.
