# ADR-0031: Image blocks: originals stored once in `assets/`, edited by attributes, previewed and printed from renditions

**Status:** Accepted (2026-11-28)
**Date:** 2026-11-28
**Deciders:** acmeanvil

## Context

A Cruncha document can't hold an image today. Engineering documentation needs them constantly:

- FEA output: stress and displacement contour plots, mesh views, convergence charts from Ansys, Abaqus, SolidWorks Simulation, CalculiX and the like;
- screenshots of other software, scanned tables, vendor data sheets, sketches and photographs.

The owner asked (2026-11-28) for an image block that can be:

- inserted from files on disk (one or several at once) or pasted from the clipboard;
- cropped, rotated, resized, and changed in resolution.

The owner's other requirements:

- **Lightweight.** A large document may hold many images.
- **Fork or reuse open-source work** where it fits.
- **Versioning without duplicate copies.** History must not store several copies of an image that hasn't changed.

What already exists:

- **`assets/` is planned** (ADR-0003, design 02 §5.2): "content-addressed blobs (images, figures): sha256 → file (never rewritten)". ADR-0003 item 3 is still open for it.
- **ADR-0013 §9 kept `assets/` apart from `blobs/`** because asset references live inside cell content, which blob clean-up doesn't parse.
- **The `doc/` log is append-only** (ADR-0010). A commit writes only the rows that changed.
- **Prose cells are one top-level block each**, stored as ProseMirror JSON. A new block kind goes into the editor's schema, `cruncha-prose`, the report template and the canonical fixture together (ADR-0028 is the model).
- **The `image` crate (0.25) is already in the build**, through Typst 0.15, with PNG, JPEG, GIF and WebP. Typst places PNG, JPEG, GIF, WebP and SVG.
- **Figures already use a preview cache outside the container:** a static SVG cache keyed by spec and renderer (`figures.rs`).

## Decision

### 1. An `image` prose block

An image is a top-level prose block, like `page_break` (ADR-0028), so it is one cell. It gets the existing cell machinery for free:
- moving (⌥↑/⌥↓), deleting, copy and paste (ADR-0024);
- the outline, Markdown in and out, proposals, history and diffs.

Its stored form is an atom with attributes and no content:

```json
{"type":"image","attrs":{
  "asset":"9f2c…(64 hex)", "mime":"image/png", "px":[3840,2160],
  "orient":0, "flip":false, "angle":0,
  "crop":[412,180,2900,1700],
  "width":0.75, "dpi":null,
  "caption":"Von Mises stress, load case 3", "alt":"…",
  "origin":"bracket_lc3.png", "reduced":null,
  "overlay":[], "adjust":null}}
```

| Attribute | Meaning |
| --- | --- |
| `asset` | SHA-256 of the original's bytes: its file in `assets/` |
| `mime`, `px` | the original's format and pixel size, so the editor reserves the space before loading |
| `orient`, `flip` | quarter turns clockwise (0–3) and a horizontal mirror, applied first |
| `crop` | `[x, y, w, h]` in pixels of the oriented original; `null` keeps all of it |
| `width` | printed width as a fraction of the text width (0.1–1.0) |
| `dpi` | resolution of the printed image; `null` uses the document's setting (§5) |
| `caption`, `alt` | plain text; the report numbers captions as "Figure n" |
| `origin` | the file name it was imported from (never a full path; §8) |
| `reduced` | `[w, h]` of the file before an import reduction (§3), or `null` |
| `angle`, `overlay`, `adjust` | free rotation, annotations, brightness/contrast: in the schema from v1, built later (§11) |

`cruncha_prose::to_json` writes the block exactly as the editor does.

**Markdown:** `![caption](cruncha-asset:<hash>){width=75% crop=412,180,2900,1700 orient=1}`, which is pandoc's attribute syntax. Pasted Markdown with a `cruncha-asset:` reference whose asset isn't in the document becomes a placeholder ("image not in this document"), not an error.

### 2. Originals are stored once; edits are attributes

This is the answer to "versioning without multiple copies."

- **Content addressing.** An imported image's bytes are written to `assets/ab/cdef…` (named by SHA-256, written before the commit that references them, never rewritten), as ADR-0013 does for blobs.
  - The same file imported twice, pasted into two cells, or used in two versions is one file on disk.
  - PNG, JPEG and WebP are stored as they arrive, with no zstd, because they are already compressed.
- **Edits never write pixels.** Cropping, rotating, flipping, resizing and changing the printed resolution change only the block's attributes.
  - The edit is a ~300-byte row in the append-only log (ADR-0010).
  - A hundred crop adjustments across a hundred versions cost a hundred small rows, and the image still exists once.
- **Explicit references.** Each `doc/` and `pins/` row gets a nullable `assets` column: the asset hashes its cell uses.
  - The backend recomputes it on every commit, from the block's JSON, as it does `defines` and `reads`. The editor's value is ignored.
  - Clean-up reads this column, never cell content. That removes ADR-0013 §9's reason for caution.
  - Container format 7. Older containers get the column on open; no data is rewritten.
- **Prune** deletes an asset only when no data file left in `doc/` or `pins/` lists it, the same rule as blobs (CLAUDE.md "Pruning order", as one more step after the blobs).
  - Snapshots pin their rows, so their images stay.
  - Archiving (ADR-0023) keeps the images its kept snapshots use.
  - Time travel and `Store::restore` need nothing new: an old version's rows still name their assets.
- **Size accounting.** New asset bytes count toward the history size limit (ADR-0011), as `cruncha.blobBytes` does for blobs. The document's History settings show the bytes `assets/` holds.

### 3. Optional reduction: the one edit that writes a new file

An original may be much larger than any report needs. A 6000 × 4000 screenshot is about 15 MB as PNG; the printed page needs about 1900 px across.

"Reduce stored size…" rewrites the original:
- to a chosen longest edge;
- lossless (PNG) or lossy (JPEG or WebP, with a quality setting);
- applying the crop and orientation first, so the cropped-away pixels are dropped too.

It writes one new asset and updates the block, whose attributes reset to fit the new image. The old asset stays while any retained version refers to it, and prune removes it after that (§2). The editor shows the saving before you apply it ("15.2 MB → 0.9 MB").

**On import**, an image larger than a threshold gets the same reduction. Settings → Images (app-wide, `preferences.json`) chooses how (owner's decision, 2026-11-28):

| Setting | Choices | Default |
| --- | --- | --- |
| Large images on import | **Reduce automatically**, Ask to reduce size, Keep original | Reduce automatically |
| Large means | longest edge over N px, or file over M MB | 4000 px or 8 MB |
| Reduce to | longest edge | 2400 px |

- **The format is kept:** PNG stays PNG (lossless), JPEG and WebP are re-encoded at quality 92.
- **Only the reduced image is stored**, or nothing would be saved.
- **The info strip says it happened:** "reduced on import from 6000 × 4000". A reduced import can't be undone in place: insert the file again with "Keep original" to get the full size.
- **"Ask to reduce size"** shows the saving and both choices once per import (or once for a multi-file import).

### 4. Lightweight in the editor: renditions, never originals

The page never loads an original, except at screen size in the edit dialog.

- **A new `cruncha-image` scheme** serves *renditions*: the asset, oriented and cropped, scaled to the width the editor displays it at × the device pixel ratio.
  - The URL is `cruncha-image://localhost/<doc>/<hash>?o=1&f=0&c=412,180,2900,1700&w=960`.
  - The format is JPEG (quality 85) or PNG for images with transparency or few colours (plots, tables, screenshots).
- **Rendition cache.** The backend makes renditions with the `image` crate, off the session lock. It caches them on disk under the app's cache directory, keyed by (asset, orientation, crop, size, renderer version) and trimmed by least recent use (default 500 MB).
  - Renditions are never stored in the container; they can always be rebuilt.
- **Lazy loading.** Images are `<img loading="lazy" decoding="async">` inside a box whose aspect ratio comes from `px` and `crop`. Scrolling a 300-image document shifts nothing, and only the images in view are decoded.
- **CSP.** The page's CSP gains `img-src cruncha-image:` only.

### 5. Editing: the image toolbar, resize handles, and a crop dialog on Cropper.js

- **Selecting an image** shows:
  - a small toolbar: Crop/rotate…, Rotate 90° left and right, Flip, Reset edits, Reduce stored size…, Replace…, Reload from file (§8), Copy image;
  - an info strip: format, pixel size, stored size, printed width, effective dpi.
- **Resize** is a drag handle on the image's right edge. It sets `width` and snaps to 25, 33, 50, 67, 75 and 100 % of the text width (⌥ to drag freely).
- **Crop and rotate** open a dialog built on **Cropper.js 2** (MIT, fengyuanchen/cropperjs; actively maintained, 2.3.1 released 2026-10). It works with a screen-size rendition and maps the crop back to the original's pixels.
  - It is web components without framework ties, so it sits in a Svelte dialog unwrapped.
  - It provides crop handles, aspect presets (free, 1:1, 4:3, 16:9, the original's), zoom, quarter-turn rotation and flip.
  - It is a dependency, not a fork. Its features are what's needed, and staying on upstream keeps fixes coming.
- **Resolution.** `dpi` sets the printed image's resolution:
  - the document default is 200 dpi (Document settings → Report);
  - per image it can be set to 150, 300 or 600. Line art and tables want 300.
  - It changes only report renditions (§6), never the stored original. The info strip warns when the original has fewer pixels than the printed size needs ("prints at 96 dpi").
- **Rotation is in 90° steps** (owner's decision, 2026-11-28).
- **Built later on attributes v1 already has (§11):** free-angle rotation (straightening needs a fill colour and resampling), annotation (arrows, text, markup), and brightness/contrast.

### 6. Reports

- **Placement.** An image block is a Typst `figure(image(<rendition bytes>, width: <width × 100%>), caption: …)`, numbered with the other figures.
- **Report renditions.** The rendition is made at the printed size × `dpi`, never upscaled. It is PNG for PNG sources and JPEG (quality 92) for JPEG sources. It is cached like editor renditions and handed to the in-memory Typst world (ADR-0015).
- **Determinism.** Renditions are deterministic, and the renderer version is part of the cache key, so the same version still gives a byte-identical PDF.
- **Missing assets.** If an asset is missing or can't be decoded (for example, in a damaged container), the report prints IMAGE MISSING with the caption and hash, never a silent gap.

### 7. Inserting

- **From disk:**
  - Insert → Image… (⌘⇧I) opens the system file dialog, filtered to images, with several selections allowed.
  - Files dropped on the editor are inserted at the drop point.
  - The backend reads the path itself, so no image bytes cross IPC.
- **From the clipboard:** pasting an image puts it in a block after the cursor. This covers a screenshot, "Copy image" in an FEA viewer, or an image copied from a browser.
  - The bytes come from the paste event's files.
  - They cross IPC once, as a binary request body, not base64.
- **Several images** become one block each, in the order chosen, with an empty caption. Side-by-side layout (two or three images in a row) is not in v1 (§ Consequences).
- **Import checks:**
  - the backend decodes every import before storing it, with the `image` crate's limits (at most 100 megapixels and 1 GB decoded), so a corrupt or hostile file is refused with a reason;
  - EXIF orientation becomes `orient`, and other metadata is ignored;
  - BMP and TIFF, which several FEA and scanning tools export, are converted to PNG, losslessly. This needs the `image` crate's `bmp` and `tiff` features in `cruncha-app`; `tiff` is MIT;
  - GIF keeps its first frame;
  - SVG is not accepted in v1: it is scriptable and needs its own sanitizer.
- **Copy and paste of cells (ADR-0024):**
  - An image cell copies with its asset hash.
  - Pasting into another open document copies the asset from that document's `assets/`. Assets are immutable files, so reading them doesn't touch the other document's tables or its single writer.
  - "Copy image" also puts the edited image (oriented, cropped, at print resolution) on the system clipboard as PNG, for email, reports and other tools.

### 8. Reloading from a file (FEA iterations)

FEA work produces new images of the same view after every model change.

- An image remembers the full path it was imported from, in the app's per-document local state: never in the document, because a path leaks the user's folder layout to anyone the document is sent to.
- "Reload from file" re-imports that path:
  - a changed file becomes a new asset;
  - the block keeps its crop, orientation, width and caption when the new image has the same pixel size, and asks otherwise;
  - an unchanged file is a no-op.
- History keeps each distinct result, and only those, which is what a reviewer needs to compare runs.

### 9. Agents

- **The mirror (`read_doc`)** shows an image as one line: `[image: Von Mises stress, load case 3 — PNG 3840×2160, cropped to 2900×1700, 75 % width, asset 9f2c…]`. No pixels are sent.
- **Agents see images from the start** (owner's decision, 2026-11-28). A `view_image` MCP tool takes a cell id and returns the image as MCP image content, so a multimodal agent can read a stress plot or a screenshotted table.
  - It sends the edited image (orientation, crop and later annotation applied), with the longest edge at most 1568 px, PNG or JPEG, from the rendition cache.
  - It's a read, like `read_doc`: allowed whenever the agent may read the document, and logged by name.
  - It works for past versions and snapshots too (`version` or `snapshot`, as `read_doc`).
  - The built-in agent (`cruncha-agent`) passes image content to the model; providers without image input get the mirror line and a note.
- **Proposals:** agents can change a caption, alt text, width or crop through proposals, like any cell.
- **Not in v1:** agents can't add images.
- **The skill.** `skills/` describes the block and `view_image` for agents in the same change.

### 10. Logging

Following ADR-0029:
- imports, reductions and reloads each log one line: asset hash prefix, format, pixel size and byte counts;
- rendition misses log at debug;
- never file names, captions or pixels.

### 11. Built for the features that come later

The owner's direction (2026-11-28): the later features will be part of the app, so the first version's format and code must already support them, even where they aren't built yet. Concretely:

- **Every attribute is in the v1 schema**, with a default that means "not used". The editor's ProseMirror schema drops attributes it doesn't declare, and `cruncha-prose` writes what the editor writes. So an attribute added later would be lost whenever a v1 build edited the cell. Declaring them now means every build keeps them.
  - `angle`: free rotation in degrees, default `0`.
  - `overlay`: annotations, default `[]`.
  - `adjust`: brightness and contrast, default `null`.
- **The order of operations is fixed now:** orient and flip → `angle` → crop → scale; then `overlay` is drawn on top.
  - `crop` is in the coordinates of the rotated image, so adding free rotation later doesn't change the meaning of any existing crop (`angle = 0`).
- **`overlay` is a list of shapes**, stored as attributes and never baked into pixels:
  - `arrow`, `line`, `rect`, `ellipse`, `text` and `leader`;
  - each with `id`, coordinates in the 0–1 range of the cropped frame (so they survive a reduction or a reload at the same aspect), stroke, colour and text.
  - It is drawn as SVG over the rendition in the editor and as Typst shapes in the report.
  - A build that can't draw `overlay` shows "annotations need a newer Cruncha" rather than the image without them.
- **Image rows:** an `image` node belongs to a node group that both the top level and a future `image_row` block (2–3 images side by side, each with `width` as a fraction of the row) accept.
  - The backend's `assets` column comes from walking the whole block tree, not just the top node.
  - Renditions, the report and `view_image` take a node, not a cell, so a row needs only its own layout.
- **SVG:** assets are bytes with a MIME type, and nothing in the store or the scheme assumes a raster.
  - SVG import will store the original and serve only rasterized renditions (through `resvg`/`usvg`, already in the build through Typst).
  - The page never loads the SVG itself, so scripts in it can't run.
- **Python figures and templates:** import takes bytes and a MIME type, the same path a "Keep as image" action on a Python output, or a template's image file, will use.

## Options Considered

### Option A: A prose `image` block, originals in `assets/`, edits as attributes, renditions cached outside the container (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Medium: a store column and asset files, one prose block, a scheme handler, a node view and a dialog |
| Cost | No new Rust dependency (the `image` crate is already built); Cropper.js on npm (MIT) |
| Scalability | Each image is stored once however often it's edited or versioned; the page holds only visible, screen-size renditions |
| Team familiarity | Blobs (ADR-0013), the figure cache (ADR-0017/0020) and page breaks (ADR-0028) are the models |

**Pros:**
- no duplicate pixels in history;
- edits are tiny, reviewable rows (a diff reads "crop changed");
- fast with hundreds of images;
- the report gets the right resolution per image;
- it delivers ADR-0003's planned `assets/`.

**Cons:**
- a container format change (7);
- a second content-addressed store beside `blobs/`;
- renditions cost CPU the first time each is needed.

### Option B: A new `CellKind::Image` with a JSON source

**Pros:** an image is clearly not prose.
**Cons:**
- copy and paste, the outline, Markdown, moving and proposals would all need new code paths that prose blocks already have;
- `Drawing` and `Plot` kinds exist unused, and adding a third doesn't make them easier.

Rejected. A block is the smaller change.

### Option C: Images inline in the prose JSON as data URIs

**Pros:** no new store.
**Cons:**
- base64 is a third larger;
- a cell's source above 1 KiB becomes a blob (ADR-0013), so **every crop or caption edit writes a new copy of the whole image**: the duplication the owner wants to avoid;
- zstd recompresses data that can't be compressed;
- the page decodes every original.

Rejected.

### Option D: Destructive edits (store the cropped or rotated pixels)

**Pros:** what's stored is what's shown; renditions are simpler.
**Cons:**
- every edit is a new image file kept in history;
- undoing a crop can't recover the pixels outside it, except from an older version;
- repeated JPEG edits lose quality.

Rejected; only explicit reduction (§3) rewrites pixels.

### Option E: Linked files outside the container

**Pros:** nothing stored; FEA output updates in place.
**Cons:**
- the document is no longer one portable container;
- history doesn't know what the image looked like when a snapshot was issued, which matters for a stamped calculation package;
- a moved folder breaks every image.

Rejected. "Reload from file" (§8) gives the convenience with the history kept.

### Editor components considered

| Component | Licence | Size | Fit |
| --- | --- | --- | --- |
| **Cropper.js 2** (chosen) | MIT | 557 KB unpacked, all builds; framework-free web components | Crop handles, aspect presets, zoom, rotation, flip; maintained (2.3.1, 2026-10) |
| svelte-easy-crop 5 | MIT | 30 KB, Svelte 5 | Small, but drag-and-zoom with a fixed aspect: no crop handles, and no rotation in the Svelte port |
| TOAST UI Image Editor 3.15 | MIT | 3.7 MB plus fabric.js | A full editor (drawing, filters, text): heavier than everything else in the page, and most of it unused |
| Filerobot Image Editor 5 (beta) | MIT | React + Konva | Would bring React into a Svelte app |
| prosemirror-image-plugin 2.12 | MIT | 58 KB | Resize handles in a node view, but it stores URLs or base64; its handle idea is borrowed, its storage isn't |

Forking isn't needed. Cropper.js does exactly the crop-and-rotate part. Cruncha's own code is the small parts that touch the store: the node view, the toolbar and renditions.

## Consequences

- **Engineering documents** can carry FEA plots, screenshots and scans, printed at a resolution chosen per image, with every revision of an image kept once in history.
- **Storage** grows by the images themselves and nothing else. Edits, versions, snapshots and copies inside a document add no pixels.
- **Readers of the format:** documents with images need format 7 to open. `cruncha-prose`, the editor, the report, the fixture and the agents' mirror learn one block.
- **The app's cache directory** holds renditions, which can be cleared at any time ("Clear image cache" in Settings).
- **ADR-0013 §9** is resolved, not reversed: assets stay separate from blobs, and their references are now explicit.
- **To revisit:**
  - side-by-side image rows;
  - free-angle rotation;
  - annotation (arrows, labels on a stress plot), likely as an SVG overlay stored as attributes, not pixels;
  - SVG import with a sanitizer;
  - turning a Python figure output into an image block;
  - images in templates (ADR-0014), as files beside the template;
  - `.crunchaz` export with assets (ADR-0003 item 4).

## Action Items

1. [x] Store: `assets/` (raw bytes, SHA-256 names, written before the commit); the nullable `assets` column on `doc/` and `pins/` (container format 7, migration on open); prune deletes unreferenced assets; asset bytes in the size limit and History settings. Tests, including the crash test's prune cases. *(2026-11-28: `src/assets.rs`, `Cell::assets`, `Store::put_asset`/`read_asset`/`asset_path`; a commit refuses a row listing an asset that isn't stored; prune keeps assets stored since the last commit; `tests/assets.rs`; every crash-test commit now writes an image too; Document settings → History shows the images' share.)*
2. [x] `cruncha-prose`: the `image` block with every §1 and §11 attribute, in JSON and Markdown (`cruncha-asset:` with attributes) both ways; the image node group for future rows; the canonical fixture; the backend recomputes `assets` on commit by walking the block tree. *(2026-11-28: `Block::Image`/`Image`, `assets()`, `ASSET_SCHEME`; attributes read leniently, `overlay` and `adjust` kept byte for byte; an image that isn't a whole top-level paragraph stays text; the editor schema's `image` node (groups `block image`; a placeholder view until item 4); two fixture images checked by both the Rust and the app's tests; `Session::with_assets` on every commit and accepted proposal, leaving out hashes the document doesn't hold; reports print a placeholder until item 6; `cruncha-core` skill.)*
3. [x] Backend: import from paths and from bytes with a MIME type (limits, EXIF orientation, BMP/TIFF → PNG, dedupe); Settings → Images (reduce automatically, ask, keep; threshold; target size); the `cruncha-image` scheme and rendition cache (Clear image cache); the CSP's `img-src`; copying assets between open documents. *(2026-11-28: `app/src-tauri/src/images.rs` (`plan`, `prepare`, `render`, `Renditions`); the format is sniffed, so no MIME type is passed; commands `import_image_files` (paths, read and decoded off the session lock), `import_image_bytes` (raw body, not base64), `decide_images` ("Ask" keeps both versions until answered), `image_cache_bytes`, `clear_image_cache`; the scheme finds assets through a map of open documents' folders, so images load while a long command holds the session; a pasted image cell copies its asset from another open document on commit; GIF and BMP also become PNG; new crates `tiff` and `fax` (MIT).)*
4. [x] Editor: the schema node and its view (lazy rendition, reserved aspect, caption, alt), resize handle with snaps, toolbar and info strip; Insert → Image… (⌘⇧I), drop and paste; copy and paste of image cells; Copy image. *(2026-11-28: `imageView.ts`, `imageEdit.ts` (a turn of a mirrored image steps `orient` the other way, and a crop turns with the image; checked against a reference model of the renderer); toolbar: rotate left/right, flip, Copy image, Replace…; Crop… and Reduce stored size… come with item 5; a multi-file insert is one undo step; "Ask" imports show one dialog for all; drops arrive through Tauri's webview drag-drop event; Copy image renders in the backend and uses `arboard` (MIT OR Apache-2.0; on Windows `clipboard-win` MIT and `error-code` BSL-1.0, on Linux `x11rb`); `image_info` gives the stored size for the info strip.)*
5. [x] Crop and rotate dialog on Cropper.js 2 (licence checked, version pinned): crop, aspect presets, 90° rotation, flip; Reset edits; Reduce stored size… with the saving shown. *(2026-11-28: `cropperjs` 2.3.1 pinned exactly, it and its eleven `@cropper/*` packages MIT; `CropDialog.svelte` uses only Cropper's selection, over a rendition of the turned, uncropped image on a canvas of the image's exact shape, so a selection maps to pixels by scale (`cropFromRect`, `clampRect`, `fitAspect` in `imageEdit.ts`); turns and the mirror in the dialog re-render and reuse the toolbar's `rotate`/`flip`; Apply is one edit. Reset edits returns to the stored file's own orientation: an import that is re-encoded (reduced, or BMP/TIFF/GIF) now has its EXIF orientation applied to the pixels, and `image_info` reads a kept file's EXIF tag (`images::natural_file`). `ReduceDialog.svelte` and the `reduce_image` command (`images::reduce`): longest edge, PNG or JPEG with a quality; a preview gives the size before anything is stored. Lossy WebP isn't offered: the `image` crate encodes WebP losslessly only.)*
6. [x] Report: image figures with captions and numbering at the image's dpi; IMAGE MISSING; a determinism test (same version, same PDF bytes). *(2026-11-28: `cruncha_report::Block::Image` and the template's `image-block`: a captioned image is a numbered Typst `figure` ("Figure 1: …"), one without a caption is placed unnumbered; `report::print_view` sizes the rendition to the printed width (a fraction of the text width, 2 cm margins) × dpi, never wider than the image; print renditions go through the same `Renditions` cache (`View::print`: JPEG at quality 92); the document's resolution is `Options::image_dpi` (default 200, Document settings → Report → Images) and each image can set 150/200/300/600 from its toolbar; a missing or unreadable file prints IMAGE MISSING with the reason, the caption and the hash, and the export's message counts them; `images_print_as_numbered_figures_at_their_resolution_or_as_image_missing` typesets twice and compares the bytes.)*
7. [x] Reload from file, with the path kept outside the document. *(2026-11-28: `image_sources.rs` keeps each imported image's full path and file SHA-256 in `image-sources.json` beside `preferences.json` (this computer only, never in the document; keyed by the stored image's hash rather than by document, so a copied block reloads from the same file, at most 20,000 entries); the toolbar's Reload names the file in its tooltip and is off for pasted, reduced or elsewhere-imported images; `reload_image` reads the file off the session lock: an unchanged file (or one giving the stored image again) is a no-op, said in the info strip; a changed one is stored as the first import was (reduced again or kept) and logged; the block keeps caption, alt, width, dpi, and the crop and turns at the same pixel size, and asks at another size (scale the crop, or show all of it); Replace… shares that path. `images_reload_from_their_file_kept_on_this_computer_only`.)*
8. [x] Agents: `view_image` (current, past and snapshot versions; image content through `cruncha-agent`'s providers); the mirror line; caption, width and crop through proposals; `skills/` updated. *(2026-11-28: `cruncha_mcp::mirror::image_line` (caption, format, turned size, turns, mirror, crop, width, dpi, alt, hash prefix; no pixels); the `view_image` tool (`Backend::view_image`, latest, `version` or `snapshot`) returns the line as text and the image as MCP image content: the app reads the cell at that version, renders it as shown through `Renditions` off the session lock at most `VIEW_IMAGE_EDGE` = 1568 px, logs it by cell and hash prefix; `propose_edit` gains `op: image` (caption, alt, width 0.1–1, crop checked against the turned size, `[]` for none), and Markdown can no longer add or swap a picture (insert, modify and so propose_copy of an image are refused); proposal cards sum an image up in one line; `cruncha-agent` passes images to Claude inside the tool result, to OpenAI-style providers marked `images` (OpenAI, Google) as a following user message, and gives others a note; `skills/cruncha-core` and the agent panel's AGENTS.md describe both. Tests: `mirror_has_ids_results_and_descriptions`, `tools_over_http`, `agents_see_images_and_propose_only_their_text_width_and_crop`, `agents_edit_an_images_text_width_and_crop_but_never_its_picture`, `claude_sees_the_image_view_image_returns`.)*
9. [x] Measure: open, scroll and memory with 300 images (mixed 1–15 MB) and a report with 100; record the numbers here. *(2026-11-28, spike S8 (`docs/spikes/S8-images.md`; `bench.rs`, `docs/spikes/s8/`), on the Intel i7 MacBook, 300 worst-case images of 1–15 MB (2.4 GB): open 35 ms + 9 ms for 600 cells; an edit commits in 40 ms; the real editor in WKWebView builds in ~50 ms, paints in ~130 ms, shows its first screen of images in under 0.4 s, and scrolls the 253,000 px page at 60 fps at 1500 and 6000 px/s with no image caught loading; a screen rendition takes 0.17 s (p95 0.3 s) uncached, 1.4 ms cached; import with Reduce automatically 0.33 s per image median and half the stored bytes of Keep original; the web process grows to ~900 MB once all 300 have been seen (WebKit's decoded images; dropping far-away images' `src` is the remedy if that ever matters); a 100-image report took 17.5 s cold, now 8.7 s with its print renditions made four at a time (`report::print_renditions`), 0.3 s warm.)*
10. [x] Later, on the v1 attributes (§11): annotation overlays (editor SVG, report shapes, `view_image`). *(2026-11-28: `overlay` shapes `{id, type, x1, y1, x2, y2, color, width, text, size}`: points 0–1 of the shown frame, stroke and text size as fractions of its width; arrow, line, box, ellipse, text (haloed), leader (an arrow to a point, with a label). One SVG, written by `app/src/lib/editor/overlay.ts` and `app/src-tauri/src/overlay.rs` and held equal by the shared fixture `editor/fixtures/overlay.json`: drawn over the frame in the editor, placed over the picture as vector in the report (`/img/<id>-overlay.svg`), drawn onto the pixels with `resvg` (Inter) for `view_image` and Copy image. The Annotate… dialog (`AnnotateDialog.svelte`) draws, selects, moves, restyles and deletes, with its own undo; Apply is one edit. Turns, mirrors, crops, Reset and Replace/Reload move the shapes with the picture (`withOverlay`, through stored-image coordinates), keeping their size on it; a reduce keeps them (the new image is the old frame). Unknown shape kinds are kept and counted ("needs a newer Cruncha", in the info strip and the report); the mirror line counts annotations; an agent's `op: image` crop of an annotated image is refused.)*
11. [x] Later: image rows (2–3 side by side). *(2026-11-28: an `image_row` prose block (one cell) holding 2–3 `image` nodes, each `width` its share of the row (0.49 for two, 0.32 for three; the rest is the gaps). `cruncha-prose`: JSON (children keep their overlays' exact text), Markdown as the images on one line, `assets` walks the row; the canonical fixture has one. Editor: the schema node, Side by side (joins the image or row below, the row keeping the first cell) and Out of row (a row of one becomes that image, in the row's cell) in the image toolbar, each one edit; a resize in a row sets the image's share, never more than the others leave; dialogs find an image in a row as `<row id>#<index>`. Report: `Block::ImageRow`, a grid of image blocks at their shares, each captioned one its own numbered figure, print renditions at the share's width. Agents: `read_doc` lists a row's images numbered; `view_image` returns all of them or `index`'s; `op: image` takes `index` (widths checked to fit the row); Markdown can't add a row.)*
12. [x] Later: free-angle rotation; brightness and contrast. *(2026-11-28: `angle` (degrees, clockwise, after the turns and mirror) turns the image on a canvas that holds all of it, white in the corners, and `crop` is in that canvas's pixels (so every crop made at angle 0 means what it did); `adjust` `{brightness, contrast}` (−1…1; brightness added, contrast scaled about mid-grey) applies last. `images::View` carries both (hundredths, so it stays hashable; the cache key changes only for views that use them), the rendition URL as `a=` and `adj=`; a screen copy of a large original is scaled before it is turned. The crop dialog has Straighten (±45°, 0.1° steps; the canvas turns live while dragging; on release the crop becomes the largest rectangle of the image's own shape with no corner showing, adjustable after); Adjust… sets brightness and contrast with a live preview. A flip negates the angle so the picture looks mirrored, quarter turns keep it; Reset clears both; Reduce stored size bakes both in; annotations follow a rotation; the info strip and the mirror line say so. Tests: `free_rotation_and_adjustments`, `rotatedSize`/`straightenCrop`, the overlay round trip under rotation.)*
13. [x] Later: SVG import (rasterized renditions only); "Keep as image" for Python figure outputs; images in templates. *(2026-11-28: **SVG**: an SVG file is stored as it arrived (`image/svg+xml`, its own size as `px`, never reduced on import) and only ever drawn by `resvg` into PNG renditions, at the width each view needs (so it prints sharp at any dpi): the page never loads it and no script in it runs; `<image>` may only embed `data:` URLs (no file or network loads); text is drawn with Inter and the system's fonts; crops, turns, straightening, adjustments and annotations apply as to any image; Insert, drop and paste take `.svg`; the info strip says "SVG (vector)" and never "may print soft". **Keep as image**: a matplotlib picture or a Plotly figure in a code cell's output has a Keep as image button that inserts it after the cell as an image block (a PNG as it is; a figure as its static SVG, so it stays vector). **Templates**: a template carries its images in its own file, as `[[asset]]` tables (`sha256`, `mime`, base64 `data`, at most 10 MB) last in the front matter, so save, duplicate, trash, import and export keep them; saving cells as a snippet writes them from the document; inserting stores them in the document first (each checked against its hash); validation reports a missing, damaged or unused one; agents can't insert a template with images. Tests: `svg_is_stored_as_it_is_and_shown_only_as_pixels`, the Keep as image button, `images_travel_in_the_template_file`, `a_snippet_carries_its_images_into_another_document`.)*
