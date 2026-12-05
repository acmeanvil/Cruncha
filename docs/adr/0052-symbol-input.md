# ADR-0052: Typing symbols: Julia/Jupyter backslash completion, ASCII unit names shown as symbols, and a Symbols palette

**Status:** Accepted (2026-12-05)
**Date:** 2026-12-05
**Deciders:** acmeanvil

## Context

The owner (2026-12-05) found no ordinary way to type the degree sign in `°C`, Greek letters or
other everyday engineering symbols. Character codes (Alt+0176) are "a non-starter": **anything
a user needs often in Cruncha has to be reachable in a conventional way.** The owner chose to
follow **Julia and Jupyter**, "two of my favorites".

What Cruncha does today is measured in `docs/research/03-symbol-and-unit-input.md`. In short:

- **The language already reads the characters.** `α`, `θ_1`, `°C`, `℃`, `Ω`, `µm`, `μm`,
  `m²` and `kN·m` all parse and evaluate.
- **Greek by name works only after a backslash.** `\alpha` shows α (the lexer's `greek()`, 36
  names). A bare `alpha` shows the word, and nothing in the app says so.
- **ASCII names for units are patchy.**
  - Accepted: `Celsius`, `Fahrenheit`, `ohm`, `micron`, `deg` (the angle).
  - Not accepted: `degC`, `degF`, `um`, `kohm`.
  - A unit is shown as typed.
- **A calc is edited in a plain `<textarea>`** (`calcView.ts`). ProseMirror's input rules and
  keymaps never see its keys, and Tab there moves to the description field.
- **The reference panel already inserts text into the open calc.** Its Units tab calls
  `oninsert` → `editor.insertInCalc` with buttons that don't take focus. A Symbols tab can
  use the same path.
- **The OS's own ways differ by platform and layout:** ⌥⇧8 on a Mac, Alt codes or Win+. on
  Windows, Compose on Linux. Few users know them.

### Forces

- **Familiar:** Julia, IPython and Jupyter users already type `\alpha⇥`. LaTeX names are what
  engineers have seen.
- **Discoverable:** a user who doesn't know a name must be able to find it, both by browsing
  and by partial typing.
- **The document doesn't change meaning.** What's stored is ordinary text the language already
  reads. Nothing is rewritten silently, and reports stay byte-identical for the same source.
- **The same everywhere:** in the calc source, the calc's description, prose and inline calcs.
  It must work on macOS, Windows and Linux without OS setup.
- **Every shortcut must produce something valid.** Julia's `\cdot` is `⋅` (U+22C5), which
  `unit_from_name` rejects. Cruncha's must be `·` (U+00B7).

## Decision

### 1. Backslash completion, as in Julia and Jupyter

- **Trigger.** Type `\` and a name, then press **Tab** to replace it with its character:
  - `\alpha⇥` gives α and `\Delta⇥` gives Δ;
  - `\degree⇥` and `\deg⇥` give °, and `\degC⇥` gives °C;
  - `\ohm⇥` gives Ω and `\micro⇥` gives µ;
  - `\^2⇥` gives ² and `\_1⇥` gives ₁;
  - `\pm⇥` gives ±, `\le⇥` gives ≤ and `\cdot⇥` gives ·.
- **Popup.** After `\` and one letter, a small popup under the caret lists the matching names
  with their characters, prefix matches first.
  - ↑/↓ move through the list, Tab or a click takes the highlighted entry, and Esc closes it.
  - While the popup is open, these keys belong to it. Esc closes the popup rather than the calc
    editor, and ↑/↓ no longer leave the calc.
  - Without a backslash name before the caret, Tab, Esc and the arrows keep their current
    meanings. In particular, Tab still moves to the description.
- **Space doesn't convert.** As in Julia, only Tab does, so `\alpha` followed by a space stays
  as typed (the calc language reads it as α anyway). Nothing changes behind the user's back.
- **Reverse lookup, also from Julia:** `\α⇥` gives `\alpha`, so a user can learn the name of a
  character they see.
- **Where it works:**
  - the calc textarea and the description `<input>`, through a small controller on
    `calcView.ts`'s fields;
  - prose and inline calcs, through a ProseMirror plugin in `plugins.ts`;
  - Settings' text fields don't need it.
- **The table.** Julia's names wherever Julia has the character, plus Cruncha's additions for
  units: `\deg`, `\degC`, `\degF`, `\ohm`, `\micro` and `\angstrom`. It covers:
  - Greek, lower and upper case, with var-forms;
  - superscripts and subscripts (digits, signs and parentheses);
  - math: `± × ÷ · ≤ ≥ ≠ ≈ ≡ ∝ √ ∞ ∂ ∇ ∑ ∏ ∫ → ⇒ ∈ ∉`;
  - units: `° °C °F Ω µ Å ‰`.

  Where Julia's character isn't what Cruncha reads, Cruncha's wins. `\cdot` gives `·`, and
  `\mu` gives the Greek μ, which units accept as micro, while `\micro` gives µ.
- **One source for the table.** It lives in Rust, as `crates/cruncha-lang/src/symbols.rs`
  (name, character, group, note), and reaches the app through a Tauri command, like
  `unitCatalog`. Tests check that:
  - every Greek entry agrees with the lexer's `greek()`;
  - every unit entry resolves through `unit_from_name` (`'20 °C'`, `'5 µm'`, `'kΩ'`);
  - every entry lexes as what its group says;
  - names are unique.

### 2. ASCII unit names, shown as their symbols

- **New names in the unit table:**
  - `degC` and `degF`, the same units as `°C` and `°F`;
  - `um` for the micrometre;
  - SI prefixes on the word `ohm` (`kohm`, `Mohm`).

  They are Cruncha's added rows: documented in `docs/design/03-hurmet-differences.md`, with
  sources in `tools/gen_table.py`'s CORRECTIONS or the added rows, and listed in the Units
  palette as aliases (`tests/catalog.rs`).
- **Display.** The preview and the report show the symbol: `'20 degC'` shows 20 °C and
  `'4.7 kohm'` shows 4.7 kΩ. The source keeps what the user typed, and `unit_tex_from_string`
  renders the canonical symbol for these names only. Results in a chosen unit (`= ?? degC`)
  show °C too.
- **`deg` stays the angle.** It already means π/180 and changing it would break documents. The
  Units palette and the popup say "°C: `degC` or `\degC`", so users aren't left guessing.

### 3. A Symbols palette

- **Where:** a **Symbols** tab in the reference panel, between Units and Templates.
- **Groups:** Greek (lower, upper), Units (`° °C °F Ω µ Å`), Operators and relations,
  Superscripts and subscripts, and Arrows.
- **Each symbol** shows its character, its name, and its **shortcut** (`\alpha ⇥`), so the
  palette teaches the shortcut. The table is the one from §1.
- **Insert and Copy work as on the Units tab:** `oninsert` → `insertInCalc` for a calc. A
  palette insert while prose has focus goes to the prose caret. The buttons don't take focus.
- **Recently used:** a row at the top of the palette, kept in local storage (an app
  preference, not the document).
- **Search** by name, character or group: "deg", "°", "omega" and "Ω" all find Ω.
- **Shortcut:** none for now. It opens with the reference panel's existing toggle.

### 4. Later, optional: Mathcad's Ctrl+G

Ctrl+G turns the Latin letter before the caret into its Greek letter, and back again. It uses
Mathcad's Symbol-font pairs: a→α, b→β, c→χ, d→δ, e→ε, f→φ, g→γ, h→η, i→ι, j→ϕ, k→κ, l→λ, m→μ,
n→ν, p→π, q→θ, r→ρ, s→σ, t→τ, u→υ, w→ω, x→ξ, y→ψ, z→ζ, and capitals likewise.

- It is for users coming from Mathcad.
- On macOS it is the Control key, not ⌘: ⌘G is Find next. On Windows and Linux, Ctrl+G must
  not clash with Find next. Check `keys.ts` and the keymap when this is picked up.
- It is listed under "Later" in `docs/TODO.md`.

## Options Considered

### Option A: Julia/Jupyter Tab completion, ASCII unit names, Symbols palette (chosen)

| Dimension | Assessment |
|---|---|
| Complexity | Medium: a completion controller for two kinds of field, one table, a palette tab |
| Familiarity | High for Julia, Jupyter and LaTeX users; the palette covers everyone else |
| Document impact | None: stored text is ordinary characters the language already reads |
| Platforms | The same on macOS, Windows and Linux; no OS setup |

**Pros:** the owner's preferred convention; discoverable through the popup and the palette;
nothing about documents or reports changes.
**Cons:** Tab is overloaded in the calc editor (completion versus going to the description).
That is resolved by context, a backslash name before the caret, which is the rule Julia's REPL
uses for its own Tab.

### Option B: Autocorrect as you type (`alpha` + Space gives α, `degC` gives °C)

**Pros:** no key to learn.
**Cons:** it fires on words the user meant (a variable named `beta`, `pi`, the word "mu" in
prose). Undoing autocorrect is a known annoyance. It isn't the owner's chosen convention.

### Option C: Only a palette

**Pros:** simplest, and fully discoverable.
**Cons:** slow for frequent symbols, and it needs the mouse. It doesn't meet "conventional
for daily use" on its own.

### Option D: Rely on OS input methods (⌥ keys, Character Viewer, Win+., Compose)

**Pros:** no work.
**Cons:** that is today's situation, which the owner rejected. It differs by platform and
layout, and Compose is often not set up on Linux.

## Trade-off Analysis

**A over B.** A converts only when asked (Tab), so it never changes what the user meant to type.
B saves a keystroke but guesses wrong on names that are also words.

**A includes C.** The palette is part of A, for discovery. On its own it's too slow.

**§2 complements §1.** Engineers coming from Jupyter type `degC` from habit: Python's Pint,
the usual units package in notebooks, spells them `degC`, `degF`, `um` and `kohm`. Accepting it means the common units need no special characters at all,
and the display still reads like a textbook.

## Consequences

- **Easier:**
  - Greek variable names, temperatures and unit symbols are a Tab away.
  - Users can find any supported symbol without leaving the keyboard, or browse for it.
  - Templates and snippets can be written in plain ASCII (`degC`) and still read well.
- **Harder:**
  - The calc editor's key handling grows a mode (popup open), which needs tests for Tab, Esc,
    Enter and ↑/↓ with and without the popup.
  - One more table to keep consistent with the lexer and the unit table. The tests in §1 guard
    it.
- **To revisit:**
  - Space-to-convert for exact matches, if users ask for it.
  - Mathcad's Ctrl+G (§4).
  - Whether agents' proposals should prefer `°C` or `degC`. Both evaluate the same; the
    calc-authoring skill should say which.

## Action Items

1. [x] `crates/cruncha-lang/src/symbols.rs`: the table (Julia names plus Cruncha's unit
   additions), its tests against `greek()`, the lexer and `unit_from_name`, and a Tauri
   command serving it.
   *Done 2026-12-05:* 115 names (`symbols.rs`, `symbol_table`); each entry carries a calc that
   uses it, evaluated by `cruncha-eval/tests/symbols.rs`, and entries calcs don't read (±, ÷, ≈,
   ∞, ∂, ∫, arrows) say "text only". The test found that `\varepsilon` and `\vartheta` gave
   names nothing could read: the identifier pattern now takes ɛ ϑ ϖ ϱ ϵ (03-hurmet-differences).
2. [x] Backslash completion in the calc editor (`calcView.ts`: textarea and description). The
   popup, Tab, ↑/↓ and Esc rules, and reverse lookup. Vitest tests for each key with and
   without a match, including Tab still moving to the description.
   *Done 2026-12-05:* `app/src/lib/editor/symbols.ts` (`FieldCompletion`); tests in
   `calcView.test.ts`.
3. [x] The same completion in prose and inline calcs (a ProseMirror plugin in `plugins.ts`),
   with tests.
   *Done 2026-12-05:* `symbolPlugin` in prose textblocks; code blocks are left out (Tab indents
   there, and `\t` in a Python string must stay). The editor has no inline calc node yet.
4. [x] Units: `degC`, `degF`, `um` and prefixed `ohm` in the unit table, displayed as `°C`,
   `°F`, `µm` and `kΩ`. Update `03-hurmet-differences.md`, `tests/catalog.rs` and
   `tests/conversions.rs`.
   *Done 2026-12-05:* rows in `units.rs` `CRUNCHA_UNITS`, `ohm` takes short prefixes, shown by
   `cruncha_lang::hurmet::unit_display` (previews, results, tables, chart axes and probes);
   `tests/conversions.rs` `ascii_spellings_are_the_units_they_spell`, `cruncha-eval/tests/unit_spellings.rs`.
5. [x] The Symbols tab in the reference panel: groups, search, shortcut shown, Insert and Copy,
   and recently used.
   *Done 2026-12-05:* `SymbolReference.svelte`, `symbolRef.ts` (tests), `Editor.insertSymbol`.
6. [ ] The calc editor's hint line mentions `\name ⇥` for symbols. The help says how to type
   symbols, and notes the OS ways (⌥⇧8 and so on) as alternatives.
   *In part 2026-12-05:* the hint line and the Symbols tab say it; Cruncha has no help system
   yet, so that part waits for it (`docs/TODO.md`).
7. [x] `docs/CHANGES.md`, `docs/TODO.md`, `docs/adr/README.md`, the calc-authoring skill
   (which spelling agents should write), and `CLAUDE.md`.
   *Done 2026-12-05:* the skill says to write the symbols (`°C`, `µm`, `kΩ`, `α`).
8. [ ] Later, optional: Mathcad's Ctrl+G (§4).
