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
