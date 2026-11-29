# A5 Reports (Reviewer A, ADR-0032 design review)

- Revision: 828c1cc. Machine: the owner's Mac (macOS 26, x86_64, 8 cores).
- Scope: `crates/cruncha-report` (`lib.rs`, `model.rs`, `templates/calc-package.typ`), `app/src-tauri/src/report.rs`, `Session::report_at` in `app/src-tauri/src/session.rs`.
- Method: **read only**, with one test written and (see REP-1) run or not as stated there. This area came last and the machine's builds took most of the session; no PDF was rendered by this reviewer, and `cargo test -p cruncha-report` was not run. Every finding below is a lead to reproduce, except where it says "reproduced".
- Files added to the copy: `app/src-tauri/src/review_a.rs` (test `a_calc_that_computed_nothing_is_not_ok_in_the_report`) and one line in `app/src-tauri/src/lib.rs` (`#[cfg(test)] mod review_a;`); the patch for the line is `review/a/work/review_a_lib.patch`.
- Counts: 0 critical, 0 high, 3 medium, 4 low.

## Findings

### REP-1 (medium) A calc that computed nothing prints as an ordinary calc

- Where: `app/src-tauri/src/report.rs:258-269` (`calc_status`: no error and no check is `Status::Ok`), `app/src-tauri/src/engine.rs` (`several_statements`, a warning only).
- What: a calc with two result placeholders (`b = a + 1 = ?, c = a + 2 = ?`) calculates nothing and carries only a warning; a calc with no selector (`d = a / 4`) defines nothing and carries only a lint. Neither has an error, so the report gives them status `ok`: the formula is printed with no badge and they are not in the summary's "cells with problems". CLAUDE.md says "cells without a usable result print as NOT CALCULATED (with the reason), never as a pass". They are not printed as a pass either: a `@test` without a check counts as "not calculated" in the summary.
- Failure: a reviewer reading the PDF sees `d = a / 4` among the calcs and takes `d` as defined; calcs further down that read `d` are errors, but this one shows nothing.
- Confidence: read only. The test `a_calc_that_computed_nothing_is_not_ok_in_the_report` in `review_a.rs` asserts the promised behaviour: `CARGO_TARGET_DIR=<work>/target cargo test -p cruncha-app review_a::a_calc_that_computed -- --nocapture` (see the A3 report for whether the app tests could be built in this session).
- Fix: in `calc_status`, a result with warnings from `several_statements` or the "defines nothing" lint is `NotCalculated { reason: <the warning> }`; or carry a `computed: bool` on `CellResult`.
- Test: the test named above.

### REP-2 (medium) Inputs from a Rust cell that hasn't run print ERROR, not NOT CALCULATED

- Where: `app/src-tauri/src/report.rs:254-256` (`not_calculated`: `error.contains("comes from a Python cell")`); the messages are built in `app/src-tauri/src/engine.rs` (`unavailable`: "{name} comes from a {lang} cell; …", "{name} is a {lang} {what}; …", "{name} comes from a cell that can't run yet").
- What: only the Python wording is recognised. A calc that reads a value from a Rust cell that has not run ("M comes from a Rust cell; Rust isn't set up yet"), or from a cell kind that can't run, is printed as ERROR.
- Failure: on a computer without the Rust toolchain a report lists every calc downstream of a Rust cell as ERROR, where the same document with Python cells says NOT CALCULATED with the reason. Never a pass, so nothing wrong is shown as right.
- Confidence: read only.
- Fix: have the engine mark the result (`CellResult.blocked: Option<String>`) instead of matching message text.
- Test: a report test with a Rust cell and `rust_available = false`: the downstream calc's status is `NotCalculated`.

### REP-3 (medium) "Same version, same bytes" holds only on one computer with unchanged settings

- Where: `crates/cruncha-report/src/world.rs` (system fonts are scanned and used after the bundled ones), `app/src-tauri/src/images.rs:104-118` (SVG images are drawn with the system font database), `Session::report_at` (`self.prefs.report_style`, the app-wide number format through `Engine::for_past`, `python::env_label`, `stored_note`'s "computed on another computer").
- What: the PDF of a version depends on things outside the version: fonts installed on the computer (any glyph Inter and New Computer Modern Math lack, and text inside SVG images), the house style and logo in Preferences, the app's number format when the document has none of its own (ADR-0034 §4), the Python environment label, and whether stored results were computed on this host. A calc using `rand()` is evaluated afresh for every report of a past version.
- Failure: a snapshot's report exported again after the user changes Settings → Numbers, or on a colleague's computer, differs from the issued PDF, although CLAUDE.md says "Same version → byte-identical PDF".
- Confidence: read only.
- Fix: say in CLAUDE.md and ADR-0015 what the promise covers (same version, same computer, same preferences); print the number format and house style in the provenance block; store the number format in the meta cell when a snapshot is taken, so a snapshot carries it.
- Test: `report_demo`'s determinism check repeated with a changed `Prefs.numbers` on a document without its own setting: the bytes differ today.

### REP-4 (low) A TeX line the converter can't translate is printed as plain text, with only a log line

- Where: `app/src-tauri/src/report.rs` (`to_typst(&tex).unwrap_or_else(|e| { applog::warn(…); String::new() })`), `crates/cruncha-report/templates/calc-package.typ:133-137` (`raw(b.text)` when `math` is empty).
- What: the converter returns an error for an unknown command, as promised; the app turns it into an empty string and the template prints the calc's plain-text line. The result is still shown, so nothing is dropped, but the export does not tell the user.
- Confidence: read only.
- Fix: return the count of unconverted calcs with the export, and show it.
- Test: a report with a calc whose TeX holds an unknown command: the export reports one warning.

### REP-5 (low) The content hash in the provenance block covers id, kind and source only

- Where: `app/src-tauri/src/report.rs` (`content_hash`).
- What: a change to a calc's description, to the report's title block or number settings (the meta cell's `attrs`), or to a cell's order leaves the hash unchanged.
- Confidence: read only.
- Fix: hash `attrs` (canonical JSON) and `order_key` too, or name it "source hash".
- Test: two versions that differ only in a description have different hashes.

### REP-6 (low) An image's rendition is named `.jpg` for every type but PNG

- Where: `app/src-tauri/src/report.rs` (`image_block`: `if mime == "image/png" { "png" } else { "jpg" }`).
- What: correct while renditions are only PNG or JPEG; a WebP or other rendition type added later would be handed to Typst under the wrong extension.
- Confidence: read only.
- Fix: match the MIME type and fail to IMAGE MISSING for an unknown one.
- Test: a rendition source returning `image/webp` gives IMAGE MISSING with a reason.

### REP-7 (low) The summary's "not calculated" count includes `@test` calcs that are not comparisons

- Where: `crates/cruncha-report/templates/calc-package.typ:262-264` (`open = checks − passed − failed`), `report.rs` (`check: r.check.is_some() || source starts with @test`).
- What: `@test 5` or `@test "abc"` evaluates without a check and without an error; it is counted as "not calculated" in the summary, and its row has no badge.
- Confidence: read only (the engine side is reproduced in A2: `@test 5` gives no check).
- Fix: an `@test` that doesn't yield a boolean is an error in the engine ("a test needs a comparison").
- Test: `@test 5` has an error.

## What held (by reading)

- A `@test`'s pass or fail comes from `CellResult.check` (`Outcome::check`), never from the display text; an errored test is ERROR, a pending one NOT CALCULATED.
- A code cell prints OK only in state `Done`; every other state has its own NOT CALCULATED reason; stored results from another host or environment carry a note and are counted on the cover.
- A figure with no static rendering prints FIGURE NOT RENDERED with a reason; an image whose file can't be had prints IMAGE MISSING.
- A report of a past version or snapshot lists only the snapshots taken up to it, uses that version's meta cell, and reads a pinned snapshot's images from the container.
- The PDF's identifier and timestamp come from the document id, version and commit date, not from the clock.

## Not reached

- Rendering anything: no PDF or PNG was produced or compared; `tests/tex_corpus.rs`, `tests/figures.rs`, `tests/prose.rs` and `examples/report_demo.rs` were not run.
- `crates/cruncha-report/src/tex.rs` (1,203 lines) and `world.rs` were not read beyond their entry points.
- `app/src-tauri/src/overlay.rs` (annotations), image rows, captions and figure numbering, SVG images in a report.
- Revisions on the cover, page breaks, the table of contents, the logo.
- Determinism measured on this machine (two exports compared byte for byte).

## Second pass (rendered)

Added by the package 12 fix agent, 2026-11-29, on `29e4f05` plus the package's changes. The text above is reviewer A's and is unchanged.

### What was rendered

`app/src-tauri/src/report_tests.rs` `every_block_kind_and_state_prints_as_it_should` builds one document in a real `Session`, with the real Python worker (`env-efdb5a1c95e9`) and Cruncha's Rust toolchain. Without either, the code cells print as NOT CALCULATED and the test checks that instead. The document holds:

- **Prose:** a heading of each level, a paragraph with bold, italic, code, a link, a subscript and a superscript, a bulleted list, an ordered list starting at 3, a quote, a rule and a page break.
- **Images:**
  - a plain one, a captioned one, a cropped one, one turned a quarter, one rotated freely by 12°, an adjusted one and an annotated one;
  - an image row of 2 (PNG and SVG) and a row of 3 (one of them turned);
  - an SVG, and one whose asset file was deleted.
- **Calcs:**
  - literals, an echoed result, a unit conversion, a long expression, a matrix and a data frame;
  - a `format` statement in each of `f2`, `e3`, `r3` and `h15`;
  - `@test` passing and failing, `@test 5`, an undefined name;
  - two results in one calc, a calc with no selector;
  - calcs reading a Python, a Rust and a failed cell.
- **Python cells:** done with stdout and a value, a Polars table, a matplotlib PNG, a Plotly figure the app had drawn and one it hadn't; an error, blocked, and edited but not run.
- **Rust cells:** done, and a compile error.
- **Settings in the meta cell:** the document's own separators `1.000.000,`; a title block with every field; image dpi 150.
- **History:** snapshot A, an edit (a heavier load), then snapshot B.

Four reports were made and each was rendered to PDF and to PNG at 110 ppi:

| Report | Pages |
|---|---|
| The latest version (= B) | 11 |
| Snapshot A | 10 |
| A past version between A and B | 11 |
| The same file reopened on "another computer" (a fresh preferences folder: untrusted, its stored results not stored there) | 11 |

`each_number_style_prints_as_the_document_says` renders one calc in each of ADR-0034's six separator styles.

Every page of all four reports was looked at (43 pages). The text layer (`cruncha_report::text_layer`, new) was read as well.

### What was checked

- Every block is present and in document order.
- Headings are numbered 1, 1.1, 2, 3, and the table of contents gives the right sheets.
- Figures are numbered 1–10, captioned images only. An image row's captioned images are numbered left to right.
- Crop, turn, rotation, adjustment and annotation print as in the editor. IMAGE MISSING prints with its reason and hash.
- Numbers follow the document's separators: `70,3125 kN·m`, `1.234.567,891`, `0,33`.
- Statuses:
  - OK only for a check that holds, and NOT OK for one that fails;
  - ERROR with the message for an error;
  - NOT CALCULATED with the reason for everything that didn't compute;
  - nothing that isn't a pass prints as one.
- The summary counts match the badges, and the summary gives each problem's sheet.
- Revisions: A only in A's report; A and B in B's.
- The provenance block gives the snapshot name, the content hash and the number display.
- On the other computer, every stored output says "Not run on this computer" with the row's own claim, and edited cells say untrusted.
- Determinism: the same `Report` rendered twice, and the same version reported twice through `report_at`, give identical PDF bytes (asserted).

### New findings

#### REP-8 (medium, fixed) The space separator styles print no thousands separator

- Where: `crates/cruncha-report/src/tex.rs`, the lexer. The engine's group separator for `1 000 000,` and `1 000 000.` is U+2008, a white-space character, so the lexer dropped it as TeX space.
- What: `1234567.891` printed as `1234567,891` under `1 000 000,`, where the editor shows `1 234 567,891`.
- Reproduction: `each_number_style_prints_as_the_document_says` (failed before the fix).
- Fix: U+2008 is a character of the number and prints as a thin space. Tested in `tex::tests::letters_are_separate_and_specials_escaped`.

#### REP-9 (medium, fixed) A long calc runs off the page and under its description

- Where: `crates/cruncha-report/templates/calc-package.typ`, `calc-block`: a two-column grid with the math in `1fr`, and math doesn't wrap.
- What: a calc with a long echo printed past the right margin, cut off at the page edge. Its echo overlapped the description and the status badge.
- Fix:
  - A line too wide for the description beside it puts the description above it.
  - A line wider than the text prints without its substituted values (`math_short`, the engine's TeX without its `\textcolor{#0000ff}{…}` echo), with the note "Substituted values not printed: the line is wider than the page."
  - If that is still too wide, it is scaled to the text width.
- Test: the every-block test (`LONG`).

#### REP-10 (medium, fixed) An errored calc prints the engine's placeholders, and the reason only on the cover

- Where: `app/src-tauri/src/report.rs` used the engine's TeX for every calc. `calc-package.typ` printed a reason only under NOT CALCULATED.
- What: an error printed Hurmet's internal markup, e.g. `y = nowhere *2 = 〖nowhere〗*(2) = Error. Variable $nowhere$ not found.`; a two-result calc printed `Error. Variable $?$ not found., c = L + 2 = 〖L〗 + 1 = 〖?〗…` over its description. A `@test 5` printed ERROR with no reason in the body.
- Fix: a calc with an error, or one whose TeX holds a placeholder, prints its formula, or its source when there is no formula; the reason goes under it, as for NOT CALCULATED.
- Test: the every-block test asserts no `〖` or `$name$` anywhere in the text.

#### REP-11 (low, not fixed) Contents spill a few lines onto a page of their own

- What: with a long check summary, the table of contents continues onto page 2 with two to four lines, and the rest of that page is blank.
- Cosmetic. A choice for the owner: contents on their own page, or before the summary.

#### REP-12 (low, not fixed) Annotation text is cut at the picture's edge

- What: a leader's label that runs past the right edge of the image is clipped ("Peak 212 MP"). The overlay is drawn in the picture's frame.
- Not checked: whether the editor clips the same way. If it does, the report is faithful.

#### REP-13 (medium, fixed) A version edited since its last snapshot prints as that revision

- Where: `app/src-tauri/src/report.rs`, revisions. The cover's "Revision" and the footer's "Rev" are the last snapshot's label. `model.rs` promised "plus the current state if it has edits since", which was never built.
- What: a past version after A (or the latest, after edits) printed "Revision A" although its content differs from A.
- Fix: such a version gets a last revision row, `Draft` ("Version N: edited since A"), so the cover and footer say Draft.
- Test: the every-block test's past-version report.

#### REP-14 (low, not fixed) Engineering format prints as `1,23 e 4`

- What: the engine's `\text{e}` between mantissa and exponent is set with space around it.
- Legible, but not how the editor shows it.

#### REP-15 (low, not fixed) A past version's reasons are less precise than the latest's

- What: a cell blocked by a failed upstream cell says "no stored result for this version". A calc reading that cell says "its cell has no stored result for this version", although the upstream cell's error is stored and printed.
- Never a pass. The wording comes from the engine's past-version path.

### REP-3's font change, measured

A report now uses the built-in fonts (Inter, Libertinus Serif, New Computer Modern, DejaVu Sans Mono), plus only the system families its house style names. A character none of them has prints as a box, and the render reports it as a warning; the export now returns `warnings`.

`which_scripts_the_report_fonts_cover` measures which scripts are covered:

| Script | Result |
|---|---|
| Latin with accents, Greek, Cyrillic, Hebrew, Arabic, Devanagari, math and unit symbols, arrows and box shapes | Covered |
| Chinese, Japanese, Korean, Thai, emoji | Boxes |

## Third pass: fonts (ADR-0041) and package 12's leftovers

Added by the fonts fix agent, 2026-11-29.

### Fonts

ADR-0041 (Proposed) bundles Noto Sans Thai and the monochrome Noto Emoji and downloads Noto Sans
CJK on first need, asked. `which_scripts_the_report_fonts_cover` now says:

| Script | Result |
|---|---|
| Latin with accents, Greek, Cyrillic, Hebrew, Arabic, Devanagari, math and unit symbols, arrows and box shapes | Covered (unchanged, byte for byte) |
| Thai, emoji | Covered (bundled) |
| Chinese, Japanese, Korean | Covered with the downloaded font (a fixture font in tests); without it boxes, a warning and `fontNeeded` |

### The leftovers

- **REP-11 (fixed).** The contents now measure themselves against the room left on the cover
  (`calc-package.typ`, a `context` block): if they don't fit there but fit a sheet, they start the
  next sheet whole. Contents that fit are laid out exactly as before (the PDF bytes of
  `a_report_without_new_scripts_is_unchanged`, which has contents, didn't change); contents longer
  than a sheet still flow. Chosen over "contents always on their own page", which adds a page to
  every short report.
- **REP-12 (fixed).** The editor clipped too (`overflow="hidden"`), so the report was faithful;
  the fix is in both `overlay.ts` and `overlay.rs`. A label is moved in from any edge it would
  run past, using an estimate of its width that both sides compute the same way (Inter's
  advance widths for ASCII, 1 em for wide characters, 0.6 em for the rest), so editor, report,
  `view_image` and Copy image stay identical (the shared fixture gained a leader at the right
  edge). A label larger than the picture starts at its top left and is clipped everywhere; the
  annotate dialog says which. Tests: `overlay.test.ts` "a label that would run past an edge is
  moved inside the frame", `overlay.rs` `a_label_is_kept_inside_the_frame` (hand-computed
  positions).
- **REP-14 (fixed).** The cause was the converter (`tex.rs`): the engine's `\text{e}` became a
  quoted `"e"`, which Typst sets as a word with space around it. A number followed by
  `\text{e}` (or `\text{e-}`) and digits is now one number, `1,23upright(e)4`, printed
  `1,23e4` as the app shows it. Test: `tex::tests::e_notation_is_one_number`, and the
  every-block test.
- **REP-15 (fixed).** Two places in `engine.rs`: a calc reading a code cell that ran and failed
  now says "it hasn't run successfully" for a past version too (the upstream cell's state is
  known, it is printed above), and a past version's code cell whose input never had a value
  says why (`Blocked`) instead of "no stored result for this version". Test: the every-block
  test asserts the past version's reasons for `P_BLOCKED` and `FROMBAD` equal the latest's.
- **The export's fields (done).** After an export the page says "N calcs printed as text" and
  "characters the report's fonts lack (printed as boxes): …", and offers the CJK download when
  the report needs it.
- **The Plotly figure (not covered by a test; manual check below).** Drawing a figure needs
  Plotly in a browser engine: `drawForReport` (`editor/figures.ts`) draws it in a sandboxed
  `cruncha-figure` frame and hands the SVG to `put_figure`. jsdom can't lay out SVG text
  (`getBBox`), and the S7 harness (`docs/spikes/s7/`) needs WKWebView and a window, so no test
  here can produce a real rendering. Covered: the spec → `figures_to_render` → `put_figure` →
  report path with a real Plotly SVG export (`tests/fixtures/plotly-line.svg`, from S7) standing
  in for the frame's output; FIGURE NOT RENDERED for a figure not drawn. **Uncovered:** the
  frame's drawing itself (sanitizer → Plotly in the frame → `toSvg` → `put_figure` from the page)
  and whether the SVG it returns typesets.

### Manual check for the owner

1. Open a document with a Python cell `show(go.Figure(go.Scatter(x=[0,1,2], y=[0,1,4])))`, run it,
   Export report. The figure prints as a line chart (not FIGURE NOT RENDERED), with the axes'
   text in the report's font.
2. In a document, write a paragraph `钢结构 鉄骨かな 강구조`, Export report: the page offers "Download
   the font (Noto Sans CJK, 40 MB)". Download: progress shows, the report is exported again and
   the characters print. Settings → Reports now says the font is on this computer.
3. Annotate an image with a leader whose label runs past the right edge: the label sits inside
   the picture in the dialog, the editor and the report alike.
