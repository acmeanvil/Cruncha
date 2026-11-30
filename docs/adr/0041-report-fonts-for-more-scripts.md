# ADR-0041: Report fonts for scripts the built-in fonts lack: Thai and emoji bundled, Chinese, Japanese and Korean downloaded on first need; fonts under the SIL OFL 1.1

**Status:** Accepted (2026-11-29, by the owner, as written; Simplified Chinese as the default CJK face confirmed)
**Date:** 2026-11-29
**Deciders:** the project owner (direction set in ADR-0032 package 12's follow-up); written by the package's fix agent

## Context

Since ADR-0032 package 12 (REP-3), a report uses only its built-in fonts (Inter, and Typst's
Libertinus Serif, New Computer Modern and DejaVu Sans Mono) plus the system families its house
style names, so the same version prints the same PDF on every computer. A character none of
them has prints as a box, and the export returns a warning. The test
`which_scripts_the_report_fonts_cover` measured the cost: Latin, Greek, Cyrillic, Hebrew,
Arabic, Devanagari, math and unit symbols, arrows and box shapes are covered; **Chinese,
Japanese, Korean, Thai and emoji print as boxes.** SVG images were drawn by resvg with the
system's fonts, so an SVG's text could differ from one computer to the next (left open under
REP-3).

The owner chose the direction: bundle the small fonts, download the large CJK font on first
need, never silently, and keep reports deterministic.

## Decision

### 1. Licence: the SIL Open Font License 1.1 is allowed for fonts

Fonts under the **SIL Open Font License 1.1** (OFL-1.1) are allowed, as fonts (not code).
Inter, bundled since spike S6, is already OFL-1.1; this makes the rule explicit. The line for
`CLAUDE.md`'s conventions (edited by the lead):

> - **Fonts** may also be under the **SIL Open Font License 1.1** (OFL-1.1), unmodified, each shipped with its copyright notice and licence beside it (`crates/cruncha-report/fonts/LICENSE-<family>-OFL.txt`) and pinned by SHA-256 in `fonts/SHA256SUMS`. Never a font with a non-commercial, no-embedding or proprietary licence.

What the OFL requires, from the licence text shipped with each font and the OFL FAQ
(openfontlicense.org/ofl-faq, read 2026-11-29):

- **Bundling** (condition 2): the fonts "may be bundled, redistributed and/or sold with any
  software, provided that each copy contains the above copyright notice and this license",
  as stand-alone text files or readable metadata. FAQ 1.20: "at a minimum you must include
  the copyright statement, the license notice and the license text". We ship
  `LICENSE-<family>-OFL.txt` beside each font in the repository and in the app bundle
  (`licenses/fonts/`).
- **Not sold by itself** (condition 1): the fonts ship inside Cruncha, never alone.
- **Reserved Font Names** (condition 3): a *Modified Version* may not use a Reserved Font
  Name. None of the three families declares one (their copyright lines have no "with
  Reserved Font Name"), and Cruncha **does not modify** the font files (no subsetting,
  instancing or renaming inside the file; the bundled emoji file is renamed on disk only,
  `NotoEmoji[wght].ttf` → `NotoEmoji-wght.ttf`).
- **Embedding in a PDF** (FAQ 1.12): "Can I embed OFL fonts in my document? Yes, either in
  full or a subset. The restrictions regarding font modification and redistribution do not
  apply". Typst embeds a subset of each font used; that is allowed and isn't a Modified
  Version of the font.
- **Documents** (condition 5, FAQ 1.13): the requirement that the font stay under the OFL
  "does not apply to any document created using the Font Software"; a report's licence is
  unaffected.
- **Beside GPL-3.0-or-later software** (FAQ 1.2, 1.3): OFL fonts "can be freely included
  alongside other software"; "only the portions based on the Font Software are required to be
  released under the OFL". The fonts are a separate work aggregated with Cruncha (GPL-3 §5's
  "aggregate"), under their own licence; Cruncha's code stays GPL-3.0-or-later. The FSF lists
  the OFL as a free licence, compatible for fonts.

### 2. Bundled: Noto Sans Thai and the monochrome Noto Emoji

| Font | Upstream (pinned) | File | Size | SHA-256 |
| --- | --- | --- | --- | --- |
| Noto Sans Thai 2.002, Regular | `notofonts/thai` release `NotoSansThai-v2.002`, `NotoSansThai-v2.002.zip` → `NotoSansThai/unhinted/ttf/NotoSansThai-Regular.ttf` | `NotoSansThai-Regular.ttf` | 20,960 B | `d4303fe9c63ebb72759ca8b6d2040c8ae81689f7d08d7b91c656154382b49313` |
| Noto Sans Thai 2.002, Bold | same zip, `…/NotoSansThai-Bold.ttf` | `NotoSansThai-Bold.ttf` | 20,600 B | `5227602d7f9108252cfb7d75d6f7b2a26bdb2fc2fa89a702f9063758fb2f86c7` |
| Noto Emoji 3.002 (monochrome, variable weight 300–700) | `google/fonts` at commit `b979dba422e445492b0eb9951ac52ee0b4d648c3`, `ofl/notoemoji/NotoEmoji[wght].ttf` | `NotoEmoji-wght.ttf` | 1,982,596 B | `de6c18832938afc99caf132b39d6a30a19bac7f2e812e28db2535b4608d27551` |

The Thai zip's SHA-256 is `af889cc673fc714060ce5e4e088fbad32aa4c0571a19958efeaff128a22da485`.
Together they add 2.0 MB to the app (the emoji font is nearly all of it). Copyright: "Copyright
2022 The Noto Project Authors (https://github.com/notofonts/thai)" and "Copyright 2013 Google
LLC" (each font's name table and its OFL.txt agree).

- **Thai: static instances**, regular and bold, the weights the template uses (body text,
  headings, `strong`). Thai has no italic; italic Thai is set upright.
- **Emoji: the variable font.** Upstream publishes only the variable file (the static
  instances on the Google Fonts site are generated, not released), and making instances
  ourselves would modify the font. Typst 0.15.1 (the version in `Cargo.lock`) handles
  variable fonts: its font book picks the closest instance on the `wght` axis
  (`typst-library` `book.rs` `distance`), and `typst-pdf` embeds it through krilla's
  `Font::new_variable` (krilla 0.8.2). Checked by rendering regular and bold emoji
  (`thai_and_emoji_print_with_the_bundled_fonts`). The colour Noto Color Emoji (about 10 MB,
  CBDT/COLRv1) is not used: a calc package is printed, often in black and white, and colour
  emoji in PDFs are poorly supported by viewers.

### 3. Downloaded on first need: Noto Sans CJK 2.004

| File | URL | Size | SHA-256 |
| --- | --- | --- | --- |
| `NotoSansCJK-Regular.ttc` | `https://raw.githubusercontent.com/notofonts/noto-cjk/Sans2.004/Sans/OTC/NotoSansCJK-Regular.ttc` | 19,484,784 B | `b76b0433203017ca80401b2ee0dd69350349871c4b19d504c34dbdd80541690a` |
| `NotoSansCJK-Bold.ttc` | `https://raw.githubusercontent.com/notofonts/noto-cjk/Sans2.004/Sans/OTC/NotoSansCJK-Bold.ttc` | 20,050,760 B | `faa5f3656a78b2e2d450d27fe8382c778bc2b6bb5ea29c986664a6a435056ceb` |

39,535,544 bytes in all ("40 MB" in the app, decimal megabytes). Tag `Sans2.004` is the upstream's Noto Sans CJK
2.004 release (2022-01-27); the files are fetched from the tag's tree, not from a branch. The
release's own assets are zips (95–473 MB); the tree has the two collections we need as plain
files. Both URLs and hashes are constants in `app/src-tauri/src/report_fonts.rs`; a file that
doesn't match its hash is not kept. Copyright "© 2014-2021 Adobe (http://www.adobe.com/)"
(the fonts' name table), licence: the repository's `LICENSE` (OFL 1.1), unchanged, in
`crates/cruncha-report/fonts/LICENSE-NotoSansCJK-OFL.txt` and written beside the downloaded
files.

- **Which files: the OpenType collections (OTC), regular and bold.** Each holds ten faces
  sharing one glyph set: Noto Sans CJK JP, KR, SC, TC, HK and their Sans Mono. Rejected: the
  per-language OTFs (16–17 MB each; one region per download, a second region would be another
  33 MB); the variable OTC (`NotoSansCJK-VF.otf.ttc`, 32.7 MB, CFF2: smaller, but CFF2
  variable outlines in krilla's subsetter are not something we have exercised, and a
  regression would be a broken PDF); the region subsets (`SubsetOTF`, missing the other
  regions' characters: a Japanese kana in a "Chinese" subset would be a box).
- **Han unification: Simplified Chinese forms by default.** A Han character with no other
  choice is set in **Noto Sans CJK SC** (`report_fonts::CJK_FALLBACK`). Kana and Hangul are in
  every face, so Japanese and Korean text prints, with Chinese forms for the Han characters
  they share. The other faces are loaded but cover nothing on their own (`ExtraFonts`): a
  house style that names `Noto Sans CJK JP` (or `KR`, `TC`, `HK`) in its fonts gets that
  region's forms today, because named families come before fallback. Later, a document
  language (`attrs.report.lang`) or a house-style setting could pick the face; Typst's
  `text(lang:)` doesn't choose a font by itself.
- **Where:** `<app data>/fonts/noto-sans-cjk-2.004/` (Tauri's `app_data_dir()`, the folder that
  holds `python/` and `rust/`; on macOS `~/Library/Application Support/io.github.acmeanvil.cruncha/`),
  with `LICENSE-NotoSansCJK-OFL.txt`. Downloaded with `curl` like rustup-init (ADR-0006's
  setup; `https` only, TLS 1.2+, `no_window` on Windows), to a `.part` file renamed after the
  hash matches.
- **Asking, never silent.** An export whose missing characters include CJK, without the font,
  returns `fontNeeded` (name, scripts, bytes). The page shows, under the export's result: "This
  report has Chinese, Japanese or Korean text, printed as boxes. Download the font (Noto Sans
  CJK, 40 MB) and export again?" with **Download** and **Not now**. Download shows progress
  (`report-fonts` events), checks the hash, and exports to the same file again. Settings →
  Reports has the same download ("Chinese, Japanese, Korean"), and says when it's there.
- **Offline or refused:** the report still exports, with boxes and the existing warning; a
  failed or mismatched download is an error message, and nothing is kept.
- **Determinism:** a verified download is the same bytes everywhere, so two computers that
  both have it print the same PDF. A computer without it prints boxes (and says so), as today.
- **Logging (ADR-0029):** the download and the load are `applog` operations; no document text
  is logged.

### 4. Fallback order: the new fonts never take a character the old ones had

Typst picks fonts per character: first the families the text names, in order (the house style's
`fonts`, by default `Inter, Libertinus Serif`; `New Computer Modern Math` in math; `DejaVu Sans
Mono` in code), then — fallback — the font in its book that covers the character and is most
like the first one (`FontBook::select_fallback`: same monospace and serif flags, shared family
words, then weight and style).

Adding a font that covers, say, `↔` or `©` could change which font a fallback picks for a
character that printed before. So `cruncha-report` lists each new font in the report's font
book as covering **only the characters no built-in font has** (`world.rs` `fallback_info`: the
font's own coverage minus Inter's and Typst's); the font file itself is untouched. Thai and
emoji are subtracted from the base fonts; the downloaded CJK faces from the base fonts and the
script fonts. Text the old fonts could set is set exactly as before, byte for byte, in body,
code and math (the math font list is unchanged), and the new fonts are used only for characters
that were boxes. `a_report_without_new_scripts_is_unchanged` (`crates/cruncha-report/tests/fonts.rs`)
pins the PDF bytes of a report with Latin, Greek, Cyrillic, Hebrew, Arabic, Devanagari, symbols,
math and code, taken from the code before this change, and checks that the downloaded fonts,
present, change nothing either; `which_scripts_the_report_fonts_cover` checks the same for each
script sample. (Measured with the fonts change alone, a report with contents was identical too;
REP-11, fixed in the same package, changed how contents are laid out, so the pinned report has
none.)

### 5. SVG images and annotations use the same fonts

resvg draws SVG images (`images.rs`) and annotations (`overlay.rs`, for `view_image` and Copy
image) with **only** the report's fonts: Inter, Noto Sans Thai, Noto Emoji, and the downloaded
CJK collections when they are here (`report_fonts::svg_fontdb`). System fonts are no longer
loaded. Every generic family (`serif`, `sans-serif`, `monospace`, `cursive`, `fantasy`) is
Inter, so **an SVG that names a font the set lacks is drawn in Inter** (resvg's default
selector falls back to the generic serif family, which is Inter), the same on every computer;
a character none of the fonts has is drawn as Inter's missing-glyph box, as in the report. The rendition cache key includes the font set
(`images::RENDER_VERSION` 2, plus `report_fonts::label()`), so downloading the CJK fonts
redraws SVGs that need them.

## Options Considered

### Option A: bundle Thai and emoji; download CJK on first need, pinned (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Medium: a fallback-only font book, a pinned download with progress, one prompt |
| Cost | +2.0 MB in the app; 40 MB once, only for people who need it |
| Scalability | Another script is a row in `SCRIPT_FONTS` (small) or a pinned download (large) |
| Team familiarity | Same pattern as the Python and Rust setups (pinned, checked, asked) |

**Pros:** every report with these scripts prints; reports stay deterministic; Latin reports are
unchanged. **Cons:** CJK needs one download; one region's Han forms by default.

### Option B: bundle everything, CJK included

**Pros:** no download, works offline from the first run. **Cons:** +40 MB (the app is far
smaller today) for every user, most of whom never print CJK.

### Option C: use the system's fonts for scripts the built-in fonts lack

**Pros:** no download or bundle. **Cons:** the same version prints differently on another
computer (or not at all), which REP-3 removed; the font in the PDF is whatever happens to be
installed, with whatever licence it has.

### Option D: per-language CJK files, chosen by the document's language

**Pros:** right Han forms per document. **Cons:** one download per region (33 MB each);
needs a language setting that doesn't exist yet. Kept possible: §3's collections already hold
every region's face.

## Trade-off Analysis

The costs fall on the rare case (a CJK report: one 40 MB download, asked for) instead of on
every installation (Option B) or on reproducibility (Option C). Limiting the new fonts'
coverage in the book, rather than ordering family lists, is what keeps existing reports
byte-identical: Typst's fallback scoring would otherwise prefer a sans CJK face over
DejaVu Sans Mono for a symbol Inter lacks.

## Consequences

- Thai and emoji print in every report; CJK prints once the font is downloaded, and is a
  warning and an offer until then.
- The app's bundle carries `licenses/fonts/LICENSE-*-OFL.txt`; CI's `licenses` job checks
  every font in `crates/cruncha-report/fonts/` against `SHA256SUMS` and that each family has
  its OFL licence.
- SVG text no longer varies by computer; an SVG relying on a system font is drawn in Inter.
- A house style naming a CJK face changes fonts for characters Inter lacks (the user's choice).

## Action Items

1. [x] Bundle Noto Sans Thai (regular, bold) and Noto Emoji, pinned, with their licences
   (`crates/cruncha-report/fonts/`, `SCRIPT_FONTS`).
2. [x] Fallback-only coverage for the new fonts (`world.rs`), Latin reports byte-identical
   (`tests/fonts.rs`).
3. [x] Pinned CJK download with progress and checksum; `fontNeeded` on export; Settings →
   Reports entry (`report_fonts.rs`, `App.svelte`, `SettingsPage.svelte`); tests with a local
   fixture font, never the network.
4. [x] resvg draws SVG images and annotations with the same fonts (`report_fonts::svg_fontdb`).
5. [ ] The owner checks the download and a CJK report in the running app (not done by tests:
   they never fetch the real file).
6. [ ] Later: a document or house-style language picking the CJK face (§3).
