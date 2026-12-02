# ADR-0044: A fuller formatting toolbar: more text formats, and where the toolbar's commands come from

**Status:** Proposed
**Date:** 2026-12-01
**Deciders:** acmeanvil

## Context

Prose in a Cruncha document is formatted by typing Markdown (`**bold**`, `# `, `- `) or by shortcuts. A user who doesn't know Markdown couldn't find any of it. The owner asked (2026-12-01) for "a text and markdown formatting bar for the users that don't know markdown", in two steps: a simple bar first, then this ADR "for a more comprehensive tool bar".

**The simple bar is built** (2026-12-01, `app/src/lib/editor/format.ts`, the toolbar's Format row). It adds no format: every control runs something the editor already had.

| Control | Format | Already reachable by |
| --- | --- | --- |
| Style menu | Text, Heading 1–6 | `# ` + space, ⌘⌥0–6 |
| B, I, `<>` | Bold, italic, code | `**…**`, `*…*`, `` `…` ``, ⌘B, ⌘I, ⌘` |
| x₂, x² | Subscript, superscript | nothing in the editor (Markdown in and out writes `<sub>` and `<sup>`) |
| Link | http, https, mailto | `[text](url)` |
| Lists | Bulleted, numbered | `- `, `1. `, ⌘⇧8, ⌘⇧7 |
| Quote, rule | Block quote, horizontal rule | `> `, `---` |

What users of a word processor will look for and not find:

- underline, strikethrough, highlight, text colour;
- alignment (centre, right) and indent;
- tables in prose;
- check-box lists;
- clear formatting; undo and redo buttons;
- font and size per run of text.

Three facts decide what a fuller bar costs:

- **A format is five changes, not one** (CLAUDE.md, "A prose cell is one top-level block"): the editor's schema, `cruncha-prose` (the stored JSON, Markdown in and out), the report template, and the canonical fixture, together. A format the report can't print, or that a template's Markdown can't carry, is a format that silently disappears.
- **Markdown is the interchange format.** Templates (`.cruncha.md`), pasted text, agents' edits and the text mirror agents read are Markdown. CommonMark has no underline, colour or alignment. `cruncha-prose` already carries subscript and superscript as the HTML tags `<sub>` and `<sup>`; anything further needs a tag or a syntax of our own.
- **ADR-0033 §8 already decided where commands live:** one table (`commands.ts`) feeding menus, shortcuts, context menus and help, with a test that every command has a help id and no shortcut is taken twice. The simple bar's buttons are written by hand in `Editor.svelte`. A fuller bar written the same way would be a second list to keep in step.

## Decision

### 1. Formats are added in tiers, each complete end to end

A tier ships when every format in it is in the schema, `cruncha-prose`, the Markdown reader and writer, the report and the fixture.

- **Tier 1 (text marks):** underline, strikethrough, highlight.
  - Markdown: strikethrough is `~~text~~` (GFM, which pulldown-cmark reads). Underline and highlight are written as `<u>text</u>` and `<mark>text</mark>`, as subscript and superscript already are (`<sub>`, `<sup>`): the only raw HTML `cruncha-prose` reads as formatting.
  - Also: a **Clear formatting** button (removes every mark from the selection), and **Undo** and **Redo** buttons.
- **Tier 2 (check-box lists):** `- [ ]` and `- [x]` (GFM task lists). A box is ticked by clicking it; the report prints ☐ and ☑.
- **Tier 3 (prose tables):** a GFM pipe table as one prose cell: rows and columns added and removed from the bar, a header row, column alignment, inline marks in cells, no merged cells and no blocks inside cells. This is the largest piece; it gets its own work package and its own check that a table of calc results is still better written as calcs.

### 2. What stays out

- **Text colour, fonts and sizes per run.** A report's look is its house style (ADR-0015, ADR-0041), and type sizes are a document setting. Per-run styling would let two documents of the same style print differently and has no Markdown form.
- **Alignment and indent of paragraphs.** The report template sets them. (Table columns align: tier 3.)
- **Anything in calcs or code cells.** The Format row stays off there.

### 3. The bar is drawn from the command table

When ADR-0033 item 2 builds `commands.ts`, the toolbar's three rows are generated from it: each button's label, tooltip, shortcut, help id and whether it is on or available. Until then, new buttons are added to the Format row by hand as the simple bar's are, and they move to the table with the rest.

### 4. Layout

- **The grid stays:** a label and six equal cells per row. The Format row's cells hold pairs of half-width buttons; tier 1 adds one cell's worth (underline and strikethrough), and highlight, clear, undo and redo go in a fourth row, "Edit", with the move arrows.
- **A narrow window** hides whole rows behind a "More" button in this order: Edit, Format, Reference. Insert always shows.
- **No floating bubble on selection** in this ADR: it covers the text being read, and the sticky bar is always in the same place. It can be revisited after testers have used the bar.

## Options Considered

### Option A: Tiers of formats, each end to end, on the existing grid (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Medium per tier; tier 3 (tables) is high |
| Cost | Each mark: schema, `cruncha-prose` both ways, the report, the fixture, a button |
| Scalability | New formats follow the same five steps; the command table removes the second list |
| Team familiarity | The same path as page breaks (ADR-0028) and images (ADR-0031) |

**Pros:** nothing is offered that the report or a template can't carry; the work can stop after any tier.
**Cons:** slower than adding buttons; underline and highlight travel as HTML tags inside Markdown.

### Option B: A word-processor bar (fonts, sizes, colours, alignment)

**Pros:** what users of Word expect to see.
**Cons:**
- reports stop being the house style's;
- none of it survives Markdown, so templates, agents and paste lose it;
- "same version, same PDF" then depends on fonts a run of text names.

### Option C: Editor-only formats (shown on screen, not stored in Markdown or printed)

**Pros:** cheap: schema and a button.
**Cons:** the document shows what the report doesn't print, and a template round trip drops it. Rejected: it breaks "nothing is saved that the user didn't change" in reverse.

### Option D: Stop at the simple bar

**Pros:** nothing to build; every existing format is now findable.
**Cons:** no underline, strikethrough, check boxes or tables, which engineering notes do use.

## Trade-off Analysis

The bar is the visible part; the format behind each button is the cost. Option A spends that cost only where a format can travel the whole way (editor, storage, Markdown, report). Tables are the one item whose value is high enough to justify a large piece of work, and the one most likely to be misused for numbers that should be calcs, so they come last and separately.

## Consequences

- Tier 1 and 2 are small and can follow the test build; tier 3 is a work package of its own.
- `cruncha-prose` reads and writes two more tags (`<u>`, `<mark>`), which most Markdown tools render and the rest show as text.
- The toolbar grows a fourth row; narrow windows need the "More" overflow.
- The toolbar depends on ADR-0033's command table for its final form.

## Action Items

1. [ ] The owner decides the tiers: which of 1, 2 and 3 to build, and in what order against ADR-0033's help.
2. [ ] Tier 1: underline, strikethrough, highlight in the schema, `cruncha-prose` (JSON, Markdown both ways), the report template and the canonical fixture; Clear formatting, Undo and Redo; the Edit row.
3. [ ] Tier 2: check-box lists, the same five places; ticking by click.
4. [ ] Tier 3: prose tables (a work package: schema, table editing commands, `cruncha-prose`, the report, agents' text mirror).
5. [ ] The toolbar drawn from `commands.ts` once ADR-0033 item 2 has built it; the narrow-window overflow.
6. [ ] The skills (`cruncha-calc-authoring`: what prose can hold) and `docs/CHANGES.md` with each tier.
