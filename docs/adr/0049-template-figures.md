# ADR-0049: Template figures: a labelled sketch in each template and table, drawn by Cruncha from a short spec, shown before insert and inserted as an image

**Status:** Accepted (2026-12-04)
**Date:** 2026-12-04
**Deciders:** acmeanvil

## Context

The owner asked (2026-12-04), as the next piece after differential equations, to "add descriptive graphics to the templates and tables to explain what each variable does similar to what Lacewing Lab has built in".

### What Lacewing Lab does

- **A shared sketch module** (`apps/lacewing_lab/lib/calculators/sketch.dart`, 181 lines) draws a list of shapes in a design space `width × 100` (y down), scaled to fit and coloured from the theme. It has seven shapes:
  - `Box` (a rectangle, `accent` for a second material);
  - `Disc` (a circle or ring);
  - `Poly` (a polygon or open polyline, optionally dashed for a hidden edge);
  - `Stroke` (a line: dashed for an axis, or in the "current" colour for a load);
  - `Dimension` (arrowheads and a label, offset from the part);
  - `Note` (a label);
  - `Marker` (a dot and a label where a value is taken).
- **73 calculator screens pass a `figure:`.** 72 of them are fixed drawings whose labels are the calculator's input symbols (the thread's `d`, `dr`, `p`). One, the bolt group, is drawn to scale from the inputs.
- **About 15 screens have their own painters**, and these are charts rather than sketches: the S–N and Goodman diagrams, Mohr's circle, beam diagrams, GD&T frames, G-code backplots and the frame analysis.
- **The figures are the owner's own work.** ADR-0014 §6 and item 8 license Lacewing's material under GPL-3.0-or-later, confirmed by the owner on 2026-11-22.

### What Cruncha has

- **378 templates; 373 come from Lacewing** (`from = "lacewing:…"`). 115 of them are table templates (ADR-0027): screws, nuts, washers, bolt grades, disc springs, pipe and the structural shapes.
- **No template has a figure.** A template *can* carry images: `[[asset]]` tables of base64 bytes (ADR-0031 item 13), inserted as image cells.
- **SVG images are stored as they arrive and only ever drawn by `resvg` into PNG renditions.** The page never loads an SVG, so nothing in one can run. Reports place renditions; `resvg` and Inter are already in the build.
- **The Templates and Tables tabs** list a template's inputs and outputs with their descriptions. Neither shows any picture.
- **The manifest denies unknown fields** (`#[serde(deny_unknown_fields)]`, `cruncha-template = 1`). A Cruncha that doesn't know a new section refuses the file and says which format it reads.

What a figure has to do:

- **Explain:** show which length is `b`, where `e_V` is measured from, which face is `t`.
- **Agree with the template:** a label that names no variable, or a variable renamed without its label, misleads more than having no figure.
- **Be seen before inserting, and kept after:** the figure is what tells the user they picked the right calculation, and it belongs in the printed report beside the numbers.
- **Look like one library.** About 450 figures should read as one set, not 450 drawings in different hands.

## Decision

### 1. A figure is a short spec in the template file, not a picture

A template gains an optional `[figure]` section in its front matter: the design-space width and a list of shapes. The shapes are Lacewing's seven, plus three that engineering figures need and Lacewing drew by hand:

- `arrow` (a load or a moment direction);
- `arc` (an angle, or a moment arrow);
- `ground` (a hatched support, fixed or pinned).

```toml
[figure]
width = 140
shapes = [
  { line = [[10, 50], [135, 50]], dashed = true },
  { poly = [[20, 20], [29, 35], [38, 20]], open = true },
  { dimension = [[126, 20], [126, 80]], label = "d" },
  { dimension = [[8, 35], [8, 65]], label = "d_r", offset = 8 },
  { dimension = [[20, 14], [38, 14]], label = "p" },
]
```

- **A label is a variable name**, written as in a calc (`τ_all`, `e_V`). It is drawn in the calc's own typography: italic, with the subscript set lower and smaller. Plain text that names no variable is written `text = "weld throat"`.
- **Validation checks the labels** (`cruncha-templates` `validate`):
  - a `label` must name one of the template's inputs or outputs (a table template: one of its column symbols);
  - a missing or misspelt one is a problem, as a missing test output is.
  - `library_problems` lists inputs that no figure shows, as information only: not every input is drawable (a factor of safety, a count).
- **The format:** a file with a `[figure]` is `cruncha-template = 2`, and one without stays at 1. A Cruncha that reads only format 1 refuses a format 2 file and says it needs a newer Cruncha; nothing is half-read.

### 2. One renderer, in Rust, to SVG

`cruncha-templates` gains `figure.rs`: the spec in, an SVG document out.

- **Its SVG uses a closed set of elements** (`svg`, `g`, `path`, `rect`, `circle`, `line`, `text`, `tspan`), with every text escaped and no `href`, `style` attribute or script. A template from anywhere can therefore only produce a drawing.
- **It is deterministic:** the same spec and the same Cruncha give the same bytes (`jsmath` for any trigonometry). A golden test per shape holds it.
- **It has two palettes:**
  - *screen:* the app theme's colours, light or dark;
  - *print:* black lines, a grey fill and one accent, on white, for a document and a report.
- **One label can be highlighted:** a variable's dimension, note or marker is drawn in the accent colour and heavier.

### 3. Shown before inserting

- **The Templates tab** shows the figure above the template's inputs and outputs. Hovering over a variable (or tabbing to it) highlights its label in the figure, and hovering over a label highlights the variable's row. The figure comes from the backend as a rendered image, through the `resvg` path SVG images already take. The page never builds SVG from template data.
- **The Tables tab** shows the table's figure (a hex screw with `F`, `k`, `d_s` marked) beside the column headers, with the same highlighting.
- **A template without a figure** shows its inputs and outputs as it does today.

### 4. Inserted as an image the document keeps

- **Insert puts the figure in the document** as an image block (ADR-0031) above the template's cells:
  - it is the print palette's SVG, stored as an asset when it is inserted;
  - its caption is the template's title, and its alt text lists the labelled variables.
- **The document keeps the picture as it was drawn.** A later Cruncha that draws figures differently changes no document. The figure prints in reports, numbered when captioned, as any image does. It can be cropped, resized, annotated or deleted like one.
- **One option, "Insert the figure", on by default, remembered by the app.** A table row inserts its table's figure only when the option is on and the figure isn't already in the document (the same asset hash).
- **Agents:**
  - `templates` reports whether a template has a figure;
  - `propose_template` inserts it as ADR-0031 inserts any image (agents may propose image cells from a template's own assets);
  - `view_image` shows it.

### 5. Figures come from Lacewing first, then by section

- **Lacewing's figures are carried over by a dump, not by hand.** A Dart test in Lacewing evaluates each calculator's figure function and writes its shapes as JSON, as `scripts/lacewing-tables/dump.dart` does for the tables. A script (`scripts/gen-template-figures.py`) writes them into the templates whose `from` names that calculator, mapping each Lacewing input key to the template's variable name. Validation then catches every label that didn't map.
- **The ~300 templates and ~10 table families without a Lacewing figure** are drawn section by section. The order is by where a picture matters most:
  1. geometry and sections;
  2. fastening and welds;
  3. table families (screws, nuts, washers, pipe, W/C/L/HSS shapes);
  4. beams and columns;
  5. springs;
  6. pressure vessels;
  7. the rest.

  Formula-only templates (unit conversions, psychrometrics, uncertainty) may have none.
- **Authoring help:**
  - `cargo run -p cruncha-templates --example figure -- <template>` writes the figure to PNG with every label highlighted in turn, for checking by eye;
  - the `cruncha-templates` skill documents the spec, so an agent can draw a figure and check it the same way.
- **Copyrighted drawings aren't traced.** A figure is drawn fresh, and a template's `references` cite where its geometry comes from.

### 6. Not in this ADR

- **Figures drawn to scale from the inputs** (Lacewing's bolt group): a figure whose coordinates are expressions of the inputs is a later step on the same spec.
- **Charts that depend on results** (S–N, Goodman, Mohr's circle, beam shear and moment): these are plots from calcs, the separate decision ADR-0048 §5 raised.
- **Figures in documents outside templates**, such as a user drawing a sketch from the spec: the Annotate dialog (ADR-0031) and SVG import cover pictures the user makes.

## Options Considered

### Option A: A sketch spec in the template, drawn by Cruncha (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Medium: a renderer of ten shapes, validation, two panes, insert as image |
| Cost | The renderer and panes are small. The work is the figures: ~70 carried over, ~300 to draw |
| Scalability | A figure is ~5–20 lines of TOML that a person or an agent can write and review in a diff |
| Team familiarity | Lacewing's own model; ADR-0031's image path for insert and print |

**Pros:**
- Labels are checked against the variables.
- Hover highlighting.
- One style across the library; light and dark.
- Reviewable diffs; Lacewing's figures carried over mechanically.
- The document keeps a fixed picture.

**Cons:**
- A new format version.
- A drawing vocabulary to maintain.
- No freehand art.

### Option B: Hand-drawn SVG files as template assets (possible today)

**Pros:**
- No new code.
- Any drawing tool.
- Any level of detail.

**Cons:**
- Base64 in the front matter: unreadable in review, and every change is a new blob.
- Labels aren't checked, and a renamed variable leaves a wrong figure.
- No highlighting; a style that drifts across 450 drawings.
- Lacewing's figures would have to be redrawn by hand.

### Option C: Screenshots of Lacewing's figures as PNG assets

**Pros:** quickest for the ~70 that exist.
**Cons:**
- Lacewing's theme and resolution, soft in print, wrong in dark mode.
- Labels unchecked, nothing for the other ~300.
- Bytes in every template.

### Option D: A Python cell in the template that draws the figure (matplotlib)

**Pros:** full plotting power; drawn from the inputs.
**Cons:**
- Needs Python, approval and Run (ADR-0038) just to see what a template is.
- No figure before insert, or in a document that hasn't run.

## Trade-off Analysis

The figure's job is to tie a picture to the template's variables. Only a spec Cruncha reads can check that tie (§1) and highlight it (§3); pictures can't. Option A also matches how Lacewing already draws, so its ~70 figures carry over by a dump rather than by hand, and the remaining ~300 are short text that an agent can draft and a person can review.

Inserting the rendered picture rather than the spec (§4) keeps the document format unchanged: no new prose node, editor schema, Markdown form or report path. A document's figure also stays as it was inserted when the renderer improves.

The cost is a template format version and a drawing vocabulary. The vocabulary is deliberately small (ten shapes), and anything it can't draw is still possible as an ordinary image asset (Option B), which stays allowed.

## Consequences

- Template format 2 (only for files with a figure). Templates exported from a newer Cruncha with a figure are refused by an older one, with a message.
- The Templates and Tables tabs gain a figure pane and highlighting.
- Inserting a template can add an image cell, so the inserted cells' order and the report's figure numbers change.
- Lacewing needs a figure dump (Dart) beside its table dump; the mapping from Lacewing input keys to template names is checked by validation.
- Drawing ~300 figures is the bulk of the work. It goes section by section, tracked in research 02 §5 (a "figure" column from `scripts/lacewing-status.py`).
- A later ADR can let coordinates be expressions of the inputs (to scale), and plots from calcs can reuse the renderer's text and palettes.

## Action Items

1. [x] The owner decides:
   - Option A or another;
   - the extra shapes (`arrow`, `arc`, `ground`);
   - whether "Insert the figure" is on by default;
   - the section order in §5.

   *(Decided 2026-12-04: Option A; `arrow`, `arc` and `ground` added; "Insert the figure" on by default; the section order as proposed in §5.)*
2. [x] `figure.rs`: the spec, validation against the template's names, the SVG renderer (closed element set, two palettes, highlight), golden tests per shape, `cruncha-template = 2`. *(Done 2026-12-04: `crates/cruncha-templates/src/figure.rs`: the ten shapes, plus `inner` (a disc's hole: a ring) and `hole` (a poly's hole: a hollow section), which the shape families needed; `label` checked against the inputs and outputs (a table's column symbols and names; `x_1` is `x₁`), `text` unchecked; the SVG fitted to everything drawn, labels included; numbers to two decimals; light, dark and print palettes; `label_boxes`, `aspect`, `pixel_size`. A file with a figure must say format 2 and one without must say 1; `write` sets it. Tests: `tests/figure.rs` (the golden `fixtures/figure-every-shape.svg`, the closed element set and escaping, the format, the label checks).)*
3. [x] The Templates and Tables tabs: the figure pane and two-way highlighting; a template without a figure unchanged. *(Done 2026-12-04: `TemplateFigure.svelte` shows the backend's PNG (`template_figure`: `resvg`, the theme's palette, one label highlighted; cached per theme and name) with hover targets over the labels; the inputs and outputs it draws are buttons that mark it, and a table's column headers do the same (`TablePicker`). Tests: `TemplateFigure.svelte.test.ts`; `library.rs` `a_templates_figure_is_placed_and_drawn_in_the_themes_colours`.)*
4. [x] Insert: the print figure as an image block with caption and alt text; the option; the table figure once per document; `propose_template` and `templates` for agents; tests in `session.rs` and `agents.rs`. *(Done 2026-12-04: the print SVG stored as an asset and inserted first, 60 % of the text width, captioned with the title, alt text "Figure: …", `templateFigure` among the cell's attributes; "Insert the figure" in both tabs, remembered in `preferences.json` as `leaveOutTemplateFigures`; a table's once per document. Drawn with the insert's renames (a binding, a suffix, a clash's rename), so its labels name what the document defines (`figure_image_with`, `template_figure_cell`). Agents: `templates` lists a figure's names; `propose_template` inserts it, the one image an agent's proposal may add (`proposals::prose_source_with`). Tests: `session.rs` `a_templates_figure_inserts_first_once_per_table_and_not_when_left_out`, `agents.rs` `agents_see_a_templates_figure_and_insert_it_first`.)*
5. [x] Lacewing's figures: the Dart dump, `scripts/gen-template-figures.py`, the ~70 carried over and validated. *(Done 2026-12-04: `scripts/lacewing-figures/dump_test.dart` opens all 286 calculators as Lacewing's screen tests do and reads back every Sketch (125 calculators draw one); the generator picks the sketch whose labels best match each template and maps Lacewing's spellings (`ri` → `r_i`, `h0` → `h₀`). 122 figures carried over (371 of 526 labels checked names, the rest words); left out: 18 drawn from values (§6) and 56 that name symbols the template lacks (ASME letters over an ISO table, a shaft shoulder over a moments template), listed by `--report` for drawing. `gen-table-templates.py` keeps a table's figure when it rewrites the table.)*
6. [x] New figures by section, in the order the owner sets; research 02 §5's figure column; the `--example figure` preview; the `cruncha-templates` skill's figure section, with an example `skill_example.rs` checks. *(Partial, 2026-12-04: `scripts/draw-figures.py` draws by shape family, each dimension only where the template names it; sections 1–3 done: geometry and the 59 shape tables (I-sections, channels, angles, tees, double angles, tubes, pipe, zees, cold-formed), fastening and welds (bolted joints, bolt and weld groups, fillet, groove and intermittent welds, base plates, bolted plates), and the ISO and DIN screw, nut, washer and pipe tables. 215 of 373 templates have a figure. The preview example, research 02 §5's figure column and the skill's section with its checked example are done. 2026-12-05: sections 4–7 drawn, one module per area in `scripts/figures/` (`structures.py`: beams, columns, plates, frames, tension members, seismic, snow and wind; `stress.py`: disc springs, pressure heads, shells and cones, seals, stress elements, cracks, bridges, rosettes and fits; `machine_elements.py`: bearings, shafts, couplings, splines, gears and trains, brakes and clutches; `general.py`: vibrations, balancing, GD&T, kinematics, fluids). 352 of the 377 templates have a figure (not counting the constants set). The 25 without have no geometry to draw: the 8 ASCE 7 coefficient tables, load combinations, viscosity fits, reliability statistics, Marin factors, general tolerances, psychrometrics, combustion, the materials table, two interpolation and ratio templates, and `gdtFrame.virtualSize` (which boundary is inner depends on an input, so a fixed sketch would mislabel one case).)*
7. [x] CHANGES, CLAUDE.md (layout, invariants with their tests), docs/TODO.md. *(Done 2026-12-05: CHANGES' "Template figures"; CLAUDE.md's layout, commands and the figure invariant with its tests; research 02 §5's figure column. §1's list of inputs a figure doesn't show is `figure::undrawn`, printed as information by the `check` and `figure` examples rather than by `library_problems`, whose findings fail the library test (`tests/figure.rs` `inputs_a_figure_does_not_show_are_listed_not_refused`). A figure that depends on an input says which case it draws (the radial glands' `side`). Figures drawn to scale from the inputs and charts of results stay with §6's later decisions.)*
