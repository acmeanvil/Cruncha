# ADR-0035: How numbers are read: a sign, a name or a second number next to a number literal

**Status:** Proposed
**Date:** 2026-11-29
**Deciders:** acmeanvil

## Context

The design review (ADR-0032, pattern 1) found that Cruncha reads a number literal the way Hurmet's lexer does, and that this was ported, not audited for engineering use. The lexer decides a sign, a unit or a second number next to a number before the document's names or the usual precedence get a say:

- **EVAL-3 (critical).** `-` before a number literal is part of the number, so it binds tighter than `^`: `-2^2` is 4, `2 × -3^2` is 18, `10^-2^2` is 10,000. The same formula with a name, `-a^2`, is −4, and the typeset line `-2^{2} = 4` reads as −2² = 4.
- **EVAL-4 (critical).** Letters written straight after a number are a unit, even when the document defines that name: with `h = 3 m`, `2h` is 7,200 s (two hours), `2h/3d` is 0.0278, `2a` is two years. With a space, `2 h` is the variable (6 m). The skill already says that units inside an expression are quoted.
- **EVAL-5 (critical).** Two number literals separated by a space multiply: `12 500 × 2` is 12,000, `3 000` is 0, `1 234.5` is 234.5. ADR-0034's space-separated styles (`1 000 000,` and `1 000 000.`) show results exactly this way, so a number copied from a result and pasted back gives a different value without a word.
- **EVAL-9 (high).** A power after a quoted unit raises the whole quantity, `3 'm'^2` is 9 m², but it is typeset `3 m^2`, which reads as 3 m².
- **EVAL-14 (medium), ADR-0034-2.** `1,5` and `1.234,5` are a one-row table, not an error, also in a document whose results show decimal commas. ADR-0034 §3 says numbers are always typed with a dot; nothing enforces it.
- **EVAL-12 (medium).** `atan2(x, y)` takes x first (as Excel does), unlike C, Python and MATLAB; its reference example, `atan2(1 'm', 1 'm')`, can't show the order.

The owner accepted the report's proposals (ADR-0032, "The owner's decisions"). Where the report offered alternatives, this ADR takes the one that never gives a wrong number silently, and prefers an error that says what to write.

## Decision

Cruncha reads numbers as an engineer writes them. Each rule below is a deliberate difference from Hurmet, listed in `docs/design/03-hurmet-differences.md`; Hurmet goldens that change are in the tests' known-differences lists, citing this ADR. "In an expression" means a calc with a display selector (`x = … = ?`), a function body and an `@test`. A **literal assignment** (`L = 3 m`, `x = 2m`, `F = -5 kN`, without a selector) is a value written with its unit, not an expression; it never reads a document name.

### 1. A minus sign before a number binds as a minus sign (EVAL-3)

`-` before a number literal is the number's sign only when no power follows the number. When `^`, a superscript (`²`, `⁻¹`) or a factorial `!` follows, the `-` is the unary minus, which binds less tightly than the power, as for a name:

| Written | Value |
| --- | --- |
| `-2^2` | −4 |
| `2 × -3^2` | −18 |
| `10^-2^2` | 10^(−4) = 0.0001 |
| `-2.5^2`, `-2²` | −6.25, −4 |
| `(-2)^2` | 4 |
| `2^-1`, `-2 + 3`, `x = -5 m` | 0.5, 1, −5 m (unchanged) |

The typeset line is unchanged (`-2^{2}`) and now agrees with the value.

### 2. A number written against a name multiplies it, as with a space (EVAL-4)

In an expression, letters written straight after a number (`2h`, `3d`, `2π`, `2sin(x)`) are read exactly as if there were a space: the number times the name (or the function's value). The name is looked up like any other, so the calc reads it and recomputes when it changes. Implicit multiplication keeps Hurmet's precedence, that of `×` and `/`, left to right (`1/2 a` is a/2, `8/2(2+2)` is 16), so `2h` and `2 h` always mean the same. A unit inside an expression is quoted, as the skill already says; when the name isn't defined and is a unit name, the error says to quote it.

| Written, in an expression | `h`, `m`, `d` defined (h = 3 m, m = 5 kg, d = 0.5 m) | Not defined |
| --- | --- | --- |
| `2h`, `2 h` | 6 m | error: "Variable h not found. If you mean the unit, quote it: 'h' (as in 2 'h')." |
| `2m`, `2 m` | 10 kg | error: "Variable m not found. If you mean the unit, quote it: 'm' …" |
| `3d` | 1.5 m | error: "Variable d not found. If you mean the unit, quote it: 'd' …" |
| `2h/3d` | 2·(h/3)·d = 1 m², typeset `2 \dfrac{h}{3} d` | error |
| `2 'h'` | 7,200 s (two hours), always | 7,200 s |
| `2π`, `2sin(1)` | 2π, 2·sin 1 (Hurmet: an error) | |

- A number against a word operator or keyword (`2in`, `2to`, `2mod 3`, `2if`) is an error that says to quote the unit (`2 'in'`) or add a space.
- After a number, the symbols that can't be names stay units: `30°`, `5′`, `5″`, `Δ°C`, `Å`, `Ω` (the ohm sign, U+2126), currency signs. A Greek letter is a name (`ΔK`, `Ω` typed as U+03A9 are names); quote them as units.
- A **literal assignment** keeps its unit, whatever the document defines: `x = 2 m`, `x = 2m` and `t = 2 h` (no selector) are 2 m and 2 hours. The statement's form decides, not the names: such a line has no expression, reads nothing, and the typeset line shows the unit upright.

### 3. Two numbers in a row are an error, never a product (EVAL-5)

In an expression, a number literal followed by a space and another number literal is an error: "Two numbers in a row (12 500): write 12500, without thousands separators, or 12 × 500." So `12 500 × 2`, `3 000`, `1 234.5` and `2 5` are errors; `2 (3)` is 6 and `2 a` multiplies, as before. A literal assignment says the same (`F = 12 500 N` was "Unrecognized unit name: 500 N").

- The same holds for the other separators ADR-0034 shows: `1’234.56` (a digit, `’`, a digit) is an error with the same advice (it was "Variable ’ not found").
- A **mixed fraction** stays one number (`3 1/2` = 3.5, `5 15/16`), but only when it is one: the fraction is proper (numerator below the denominator) and the numerator has no leading zero and fewer than three digits. Otherwise it's an error: `12 500/2` was 262 (12 + 500/2), and is now "write 12500/2, or 12 + 500/2"; `3 000/7` was 3.
- So a number copied from a result in any of ADR-0034's styles and pasted into a calc is either the same number (the default style, with no thousands separator: `1234.5`) or an error that says how to write it; never a different number.

### 4. A power after a quoted unit is an error (EVAL-9)

`3 'm'^2` (and `3 'm'²`) is an error: "A power after a unit raises the whole quantity: write (3 'm')^2 to raise the quantity, or 3 'm^2' for a quantity in m²." What is typeset is then what is computed: `(3 'm')^2` is typeset with its parentheses. A unit with its own power, `3 'm^2'` or `3 'm²'`, is unchanged.

### 5. A comma between digits outside brackets is an error (EVAL-14, ADR-0034-2)

In an expression, a comma written directly between two digits outside any bracket (`1,5`, `1.234,5`, `12,34,567.89`) is an error: "A comma between digits (1,5): write numbers with a dot for the decimal point and no thousands separators (1.5, 1234.5). To list values, put them in brackets: [1, 5]." A literal assignment (`z = 1,5`) says the same; it had silently no value. A comma with a space after it is still a list, so a multiple assignment `a, b = 1, 2 = ?` is unchanged. Inside brackets and function arguments a comma separates, as before (`[1, 5]`, `max(1,5)`): there it can't be told from a decimal comma, and the skill's rule (a dot, no thousands separators) applies.

### 6. `atan2` keeps (x, y) and says so (EVAL-12)

`atan2(x, y)` keeps its documented order, x first (as Excel's `ATAN2`; Hurmet's order). The reference's example becomes asymmetric, `atan2(1, 0) = 0`, and its description says "x first, unlike C, Python and MATLAB". Changing the order would silently change every existing document that uses it.

### 7. User-function parameters keep the unit they were stated in (left by package 3)

A quantity passed to a user function keeps its stated unit (`value::Stated`) as a parameter, and a local assigned in the function keeps the one it was computed in, so `round`, `ceil`, `floor` and `roundn(x, "f…")` of a dimensioned argument inside a function round in that unit (`function r(x) return round(x) end`, `r(5.3 'in')` is 5 in), as at the top level.

## Options Considered

### Option A: The rules above (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Small: a lexer condition, four parser checks, a hint on the not-found error, a field carried into function scopes |
| Cost | Hurmet documents that wrote `2h` for two hours in an expression now get an error that says to quote the unit; none gives a different number silently |
| Scalability | n/a |
| Team familiarity | Ordinary mathematical reading |

**Pros:** every rule either gives the value an engineer would compute by hand or an error that says what to write; `2h` and `2 h` mean the same thing; a pasted result never changes value silently. **Cons:** departs from Hurmet in four places; a few spellings that worked (`2in` in an expression, `3 'm'^2`) now need quoting or parentheses.

### Option B: Keep Hurmet's readings and only typeset them honestly

`-2^2` typeset as `(-2)^2`, `2h` with an upright h (as now), `12 500` as `12 × 500`. **Rejected:** the formula then shows what is computed, but still not what the engineer wrote; a checker has to notice an upright letter or a pair of parentheses to catch a wrong number.

### Option C: `2h` is a unit unless the document defines h (decide by the document's names)

**Rejected:** the meaning of a calc would change when someone defines `h` elsewhere in the document (or deletes it), silently and without editing that calc. The lexer can't see the names, so it would also need a second resolution pass.

### Option D: A number written against a name binds tighter than `/` (`2h/3d` = (2h)/(3d), `1/2a` = 1/(2a))

**Rejected for now:** it makes `2h` and `2 h` differ, a meaning that depends on a space. The typeset fraction (`2 \dfrac{h}{3} d`) already shows the grouping Cruncha uses; write `(2h)/(3d)` for the other. Revisit with the owner if engineers' documents show the tighter reading is expected.

### Option E: Read `12 500` as one number (12500), since ADR-0034 displays it that way

**Rejected:** then `2 5` would be 25 and `F 12 500` ambiguous; whether a space joins or multiplies would depend on the group being three digits. An error is never wrong, and its message says what to write. It also keeps ADR-0034's rule that a source is written with a dot and no separators.

### Option F: A lint (warning) instead of an error for `2h` with h defined, and for `12 500`

**Rejected:** a lint beside a wrong number is still a wrong number in the report.

### Option G: A comma between any two numbers outside brackets is an error, with or without a space

**Rejected:** a multiple assignment `a, b = 1, 2 = ?` is a working Hurmet feature, and a list written with a comma and a space is deliberate; a decimal comma is typed without a space.

## Trade-off Analysis

The cost is compatibility with Hurmet's spellings in a handful of places; every such place now fails loudly, with the spelling to use, instead of computing something else. The built-in template library is the regression test (`cargo test -p cruncha-templates`), with Hurmet's goldens.

## Consequences

- `docs/design/03-hurmet-differences.md` lists each rule, and the skill `skills/cruncha-calc-authoring` states them.
- Hurmet goldens that encoded the old readings are listed in `crates/cruncha-lang/tests/golden.rs` and `crates/cruncha-eval/tests/golden.rs` as corrections citing this ADR.
- `cruncha_lang::Error` gains a `Syntax` variant whose message is shown as it is (no "malformed calculation" prefix).
- A calc that wrote `2h` now reads `h`, so the dependency graph sees it.

## Action Items

1. [x] The lexer and parser follow §1–§5; the evaluator's not-found error names the quoted unit (§2); literal assignments give §3 and §5's errors. (Package 5: `lexer.rs` `power_follows`, `name_start`; `parser.rs` `check_number_neighbours`, the unary minus after `^`, the power-after-unit check; `eval.rs` `Ctx::not_found`; `literal.rs` `number_spelling`.)
2. [x] User-function parameters and locals carry `Stated` (§7).
3. [x] The `atan2` reference example and description (§6).
4. [x] Tests with hand-worked values for every row above (`crates/cruncha-eval/tests/numbers.rs`); the differences doc; the skill.
