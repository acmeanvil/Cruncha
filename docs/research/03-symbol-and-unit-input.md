# Research 03: typing symbols and units (°C, Greek, Ω, µ)

**Date:** 2026-12-05. **Why:** the owner found no ordinary way to type the degree sign in `°C`,
Greek letters or other symbols an engineer uses daily. The only route was the OS's character
codes (Alt+0176 and the like), which is "a non-starter". Anything a user needs often in Cruncha
must be reachable in a conventional way. This note records what Cruncha does today. ADR-0052 is
the decision.

## What happens today

### Greek letters in a calc

Checked with `cruncha_lang::parse_tex` and `Options::default()`:

| Typed in a calc | Preview (TeX) | Shows |
|---|---|---|
| `alpha = 2` | `\mathrm{alpha} = 2` | the word "alpha" |
| `\alpha = 2` | `α = 2` | α |
| `α = 2` | `α = 2` | α |
| `\theta_1 = 2` | `θ_{1}= 2` | θ₁ |
| `θ_1 = 2` | `θ_\text{1} = 2` | θ₁ |
| `\Omega = 1` | `Ω = 1` | Ω |

- The lexer maps names to Greek **only after a backslash**. In `crates/cruncha-lang/src/lexer.rs`,
  `greek()` (36 names, alpha…Omega, var-forms included) is called from the TeX control-word
  branch (`TEX_FUNCTION_RE`). A bare word `alpha` is an ordinary identifier and shows as the word.
- So `\alpha` works today, but nothing tells the user. It also leaves `\alpha` in the source,
  not `α`.
- The owner's screenshot showed exactly this: a calc `alpha` previewing as "alpha".

### The degree sign and other unit symbols

Checked with `cruncha_units::unit_from_name` and `Currencies::default()`:

| Name | Result | | Name | Result |
|---|---|---|---|---|
| `°C` | ok | | `°F` | ok |
| `℃` (U+2103) | ok | | `Fahrenheit` | ok |
| `Celsius` | ok | | `degF` | **unknown** |
| `degC` | **unknown** | | `°` | ok |
| `deg`, `degree`, `degrees` | ok (angle) | | `Å`, `angstrom` | ok |
| `μm` (Greek mu) | ok | | `µm` (micro sign) | ok |
| `micron` | ok | | `um` | **unknown** |
| `Ω` (U+03A9), `Ω` (U+2126) | ok | | `ohm`, `ohms` | ok |
| `kΩ` | ok | | `kohm` | **unknown** |
| `m²`, `m^2` | ok | | `kN·m` (U+00B7), `kN*m` | ok |
| `kN⋅m` (U+22C5, dot operator) | **unknown** | | | |

- **Temperature:** the only ASCII spellings are the full words `Celsius` and `Fahrenheit`.
  `deg` is the angle degree (π/180, `units.rs` table row "deg"), so a bare `deg` can never
  mean °C.
- **Ohms:** the word `ohm` works but takes no SI prefix. `units.rs` gives prefixes to the
  symbol only (around line 99: "The ohm by its symbol … with SI prefixes: `kΩ`").
- **The multiplication dot:** units accept the middle dot `·` (U+00B7) and `*`, but not the
  dot operator `⋅` (U+22C5). That matters below: Julia's `\cdot` inserts U+22C5.
- **Display:** a unit shows as typed. `'degC'` would preview as "degC" even if it were
  accepted, because `unit_tex_from_string` doesn't rename units.

### How text is typed

- **Calc source is a plain `<textarea>`.** `app/src/lib/editor/calcView.ts`, around line 209,
  opens a textarea and a description `<input>` under a live preview. Its `keydown` handler
  takes ⌘S, Enter, Esc, and ↑/↓ at the ends. As the code says, "the keymap never sees keys
  here", so ProseMirror's input rules and keymaps don't apply inside a calc.
- **Tab** in the calc textarea moves to the description. The hint line says "Tab to the
  description".
- **Prose** is ProseMirror. `app/src/lib/editor/plugins.ts` has input rules (Markdown
  shortcuts, `\pagebreak`, `---`) and a keymap. Nothing there produces symbols.
- **The reference panel** (`FunctionReference.svelte`) has the tabs Functions, Units,
  Templates, Tables, Constants and Materials. The Units tab (`UnitReference.svelte`) inserts
  a quoted unit with `oninsert(text, back)`, which App wires to `editor.insertInCalc`. That
  types into the open calc, or a new one, and its buttons don't take focus. It is the
  existing path for "insert this text" from a panel.
- **Mac shortcuts:** `keys.ts` writes them the Mac way (⌘⇧F) and turns them into Ctrl+… on
  Windows and Linux.

### The OS's own ways (not enough on their own)

- macOS: ⌥⇧8 gives °, ⌥M gives µ, ⌥Z gives Ω; the Character Viewer is ⌃⌘Space.
- Windows: Alt+0176 or the emoji/symbol panel (Win+.).
- Linux: the Compose key, if it is set up.

These differ by platform and keyboard layout, and most users don't know them. They can go in the
help, but Cruncha shouldn't rely on them.

## Conventions worth following

The owner named **Jupyter** and **Julia** as favourites. Both use the same convention:

- In the Julia REPL, editors with the Julia extension, and IPython/Jupyter (whose table comes
  from Julia's), typing a LaTeX-like name after a backslash and pressing **Tab** replaces it
  with the character: `\alpha⇥` gives α, `\^2⇥` gives ², `\_1⇥` gives ₁, `\pm⇥` gives ±,
  `\le⇥` gives ≤, `\degree⇥` gives °. Partial names list the matches.
- Both also complete the other way: `\α⇥` gives `\alpha`, so you can find out how to type
  something you see.
- Mathcad's habit is different: type a Latin letter and press Ctrl+G to turn it into the Greek
  letter (a → α, q → θ, w → ω). It is familiar to Mathcad users and is kept as a later option.

## Conclusions

1. The calc language already reads the Unicode characters (`α`, `°C`, `Ω`, `µm`, `·`, `²`).
   What's missing is a way to **type** them. The fix belongs mainly in the editor, not the
   language.
2. The textarea needs its own completion: ProseMirror's input rules can't reach it. Prose can
   use a ProseMirror plugin over the same table.
3. A few **ASCII unit names** are missing: `degC`, `degF`, `um`, and prefixes on `ohm`. They
   would let a user type units with no special characters at all. Their display should be the
   symbol (`°C`, `Ω`).
4. Any shortcut table must insert characters the language accepts. In particular `\cdot` must
   insert `·` (U+00B7), not Julia's `⋅` (U+22C5). Tests should check every entry against the
   lexer and `unit_from_name`.
