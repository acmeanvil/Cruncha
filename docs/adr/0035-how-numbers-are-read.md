# ADR-0035: How a calc is read: no implied multiplication, and numbers as an engineer writes them

**Status:** Accepted (2026-11-30, by the owner, as written)
**Date:** 2026-11-29
**Deciders:** acmeanvil

## Context

The design review (ADR-0032, pattern 1) found that Cruncha reads a calc the way Hurmet's lexer does, and that this was ported, not audited for engineering use. The lexer decides a sign, a unit or a second number next to a number before the document's names or the usual precedence get a say:

- **EVAL-3 (critical).** `-` before a number literal is part of the number, so it binds tighter than `^`: `-2^2` is 4, `2 × -3^2` is 18, `10^-2^2` is 10,000. The same formula with a name, `-a^2`, is −4, and the typeset line `-2^{2} = 4` reads as −2² = 4.
- **EVAL-4 (critical).** Letters written straight after a number are a unit, even when the document defines that name: with `h = 3 m`, `2h` is 7,200 s (two hours), `2h/3d` is 0.0278, `2a` is two years. With a space, `2 h` is the variable (6 m).
- **EVAL-5 (critical).** Two number literals separated by a space multiply: `12 500 × 2` is 12,000, `3 000` is 0, `1 234.5` is 234.5. ADR-0034's space-separated styles (`1 000 000,` and `1 000 000.`) show results exactly this way, so a number copied from a result and pasted back gives a different value without a word.
- **EVAL-9 (high).** A power after a quoted unit raises the whole quantity, `3 'm'^2` is 9 m², but it is typeset `3 m^2`, which reads as 3 m².
- **EVAL-14 (medium), ADR-0034-2.** `1,5` and `1.234,5` are a one-row table, not an error, also in a document whose results show decimal commas.
- **EVAL-12 (medium).** `atan2(x, y)` takes x first (as Excel does), unlike C, Python and MATLAB; its reference example, `atan2(1 'm', 1 'm')`, can't show the order.

Behind EVAL-4 and EVAL-5 is Hurmet's **implied multiplication**: two factors side by side multiply, at the precedence of `×` and `/`, left to right, so `a/b c` is (a/b)·c, `8/2(2+2)` is 16 and `1/2 a` is a/2. A reader who learned that juxtaposition groups first reads `a/b c` as a/(b·c), and nothing on the page says which was computed. The first draft of this ADR kept implied multiplication; the owner decided against it (2026-11-29): *"I would feel better about sticking with standard accepted algebraic ordering"*, and then *"I would also feel better if we avoided implicit multiplication all together"*, and for mixed fractions *"MathCAD would still make you be explicit ie 3*(1/2)"*. An operator the reader can see can't be misread.

## Decision

Cruncha has **no implied multiplication**, and reads numbers as an engineer writes them. Every rule below either gives the value worked by hand or is an error whose message says what to write; none gives a different number silently. Each is a deliberate difference from Hurmet (`docs/design/03-hurmet-differences.md`).

"In an expression" means a calc with a display selector (`x = … = ?`), a function body and an `@test`. A **literal assignment** (`L = 3 m`, `t = 2 h`, `F = -5 kN`, no selector) is a value written with its unit, not an expression; it reads no document name.

### 1. A minus sign before a number binds as a minus sign (EVAL-3)

`-` before a number literal is the number's sign only when no power follows the number. When `^`, a superscript (`²`, `⁻¹`) or a factorial `!` follows, the `-` is the unary minus, below the power, as for a name. A unary minus at the start of an exponent pops nothing.

| Written | Value |
| --- | --- |
| `-2^2`, `-a^2` | −4 |
| `2 × -3^2` | −18 |
| `10^-2^2`, `10^-a^2` (a = 2) | 10⁻⁴ = 0.0001 |
| `2^-a` (a = 2) | 0.25 (Hurmet: "does not understand") |
| `-2.5^2`, `-2²`, `-3!` | −6.25, −4, −6 |
| `(-2)^2` | 4 |
| `2^-1`, `10^-2`, `-2 + 3`, `x = -5 m` | 0.5, 0.01, 1, −5 m (unchanged) |

### 2. No implied multiplication

A product is written with an operator: `×`, `·` or `*`. Two factors side by side, with or without a space, are an error, and the message shows the calc with its operators: "Cruncha has no implied multiplication: write w × L. The calc with its operators: M = w × L^2/8 = ?? kip·ft". (`×` is the operator to write; between two vectors `×` is the cross product and `·` the dot product, as before; `*` multiplies element by element or as matrices, as Hurmet's implied product did.)

| Written | Reading |
| --- | --- |
| `w L`, `w L^2/8`, `3 x y`, `a/b c` | error: write `w × L`, `w × L^2/8`, `3 × x × y`; for `a/b c` the message offers `a/b × c` (Hurmet's value) |
| `2 (a + 1)`, `2(a + 1)`, `a (b + c)`, `(a)(b)`, `(a + b) c` | error: write `2 × (a + 1)`, `(a) × (b)`, … |
| `2h`, `2 h`, `2π`, `2sin(x)` | error: write `2 × h`. When the name is a unit name the message adds "For a quantity in h, quote the unit: 2 'h'". |
| `2in`, `2to`, `2mod 3` (a keyword) | error: quote the unit (`2 'in'`) or put a space and an operator |
| `12 500`, `3 000`, `1 234.5`, `2 5`, `1’234` | error: two numbers in a row (§3) |
| `3 1/2`, `5 15/16`, `-3 1/2` | error: two numbers in a row (§3) |
| `L 'mm'` (a quoted unit after a name, or after a unit) | error: Hurmet multiplied L by a millimetre; write `L × 1 'mm'` for that product, or show L in mm with the selector `= ?? mm` |
| `3 'kN'`, `0.5 'in'`, `(a + b) 'mm'`, `[1; 2] 'm'`, `30°`, `5″` | a quantity: a quoted unit (or a unit symbol) after a number literal or a closing bracket applies the unit to it. Nothing else may come before a quoted unit. |
| `L = 3 m`, `t = 2 h`, `L = 3m`, `d = 5.9375 in` | a literal assignment: a quantity, whatever the document defines (`t = 2 h` is two hours with `h` defined) |
| `= ?? kip·ft`, `= ?? N m` | the display unit, not an expression (a space or `·` inside a unit name is the unit's own product) |
| `sin(x)`, `f(x, y)`, `sqrt(2)` | function application |
| `sin x`, `cos θ`, `sqrt 2`, `log x` | Hurmet's call without parentheses: the function of the one factor after it. `sin x y`, `sin 2x` and `sqrt 2 x` are errors (no implied product), so the form can't be misread. |
| `∑_(i=1)^n i^2` | the space after a big operator's bound is not a product (the sum's body); inside the body the rules hold (`∑_(i=1)^3 2 × i`) |
| `x_1`, `f_c′`, `σ_(a,b)`, `x̂`, `δ″` | one name: subscripts, primes and accents are part of it |
| `5!`, `x²`, `x^2`, `50%`, `A^T` | postfix operators: factorial, power, percent, transpose |
| `[1, 2; 3, 4]` | a matrix: commas between elements, semicolons between rows. A space never separated elements, in Hurmet either: `[a b]` was the product ab and is now an error; `[1 2]` is two numbers in a row. |

A number written against letters (`2h`) is refused like any other juxtaposition. It is listed separately because Hurmet read it as a unit (two hours, even with `h` defined), so neither reading can be assumed: the rewriter (§8) leaves it for the error.

### 3. Two numbers in a row are an error, never a product or a sum (EVAL-5)

A number literal followed by another, with a space or a thousands separator between them, is an error, in expressions and in literal assignments:

- "Two numbers in a row (12 500): write 12500, without thousands separators, or 12 × 500." So `12 500 × 2`, `3 000`, `1 234.5`, `2 5`, `F = 12 500 N` and `1’234.56` (ADR-0034's Swiss style) are errors.
- A **mixed fraction** is two numbers side by side too, and Hurmet's reading (`3 1/2` = 3.5) is not the only one (Mathcad would make it `3·(1/2)`): "Two numbers in a row (3 1/2): write 3 + 1/2 for 3.5, or 3 × 1/2 for the product 1.5." With a sign, `-3 1/2` offers `-(3 + 1/2)`. Where Hurmet's reading wasn't the mixed number it looks like (`12 500/2` = 12 + 500/2 = 262, `3 000/7` = 3), the message also gives the number without separators (`12500/2`).
- A literal assignment with a mixed fraction (`d = 5 15/16 in`) is the same error. A literal holds no expression, so it is written as the decimal (`d = 5.9375 in`) or as a calc (`d = (5 + 15/16) 'in' = ?? in`).
- A number copied from a result in any of ADR-0034's styles and pasted into a calc is the same number (the default style) or this error; never a different number.

### 4. A power after a quoted unit is an error (EVAL-9)

`3 'm'^2` (and `3 'm'²`) is an error: "A power after a unit raises the whole quantity: write (3 'm')^2 to raise the quantity, or 3 'm^2' for a quantity in m²." A unit with its own power, `3 'm^2'`, is unchanged.

### 5. A comma between digits outside brackets is an error (EVAL-14, ADR-0034-2)

In an expression or a literal, a comma written directly between two digits outside any bracket (`1,5`, `1.234,5`, `12,34,567.89`) is an error: write the decimal point as a dot, and put a list in brackets. A comma and a space is still a list (`a, b = 1, 2 = ?`). Inside brackets and function arguments a comma separates (`[1, 5]`, `max(1,5)`), as before; there it can't be told from a decimal comma.

### 6. `atan2` keeps (x, y) and says so (EVAL-12)

`atan2(x, y)` keeps its documented order, x first (Excel's and Hurmet's). The reference's example is `atan2(1, 0) = 0`, and its description says "x first, unlike C, Python and MATLAB". Changing the order would silently change every document that uses it.

### 7. User-function parameters keep the unit they were stated in (left by ADR-0032 package 3)

A quantity passed to a user function keeps its stated unit (`value::Stated`), and so does a local assigned in it, so `round`, `ceil`, `floor` and `roundn(x, "f…")` of a dimensioned argument inside a function round in that unit (`r(5.3 'in')` with `r(x) = round(x)` is 5 in).

### 8. Existing calcs: the rewriter, the error, and one command

A calc written for Hurmet's reading, in the library or in anyone's document, shows an error after this change: loud, never a regrouped value. `cruncha_eval::explicit_products` rewrites one calc cell so it keeps the value Hurmet's reading gave, changing nothing else in its text:

- `× ` goes after the space between two factors (`w L` → `w × L`), ` × ` between factors written against each other (`2(a)` → `2 × (a)`), `× 1 ` before a unit after a name (`L 'mm'` → `L × 1 'mm'`). Since Hurmet's implied product had the precedence of `×` and `/`, left to right, an inserted `×` keeps the grouping: `a/b c` → `a/b × c` is still (a/b)·c.
- A mixed fraction gets its sum: `3 1/2` → `(3 + 1/2)`, `2 × 3 1/2` → `2 × (3 + 1/2)`; in a literal assignment, the exact decimal (`5 15/16 in` → `5.9375 in`) when there is one, otherwise it is left.
- The operator is `×` in a statement. Between two vectors or matrices `×` is the cross product, which Hurmet's implied product was not, so where the document's values are at hand (`explicit_products_checked`: the command, the conversion tool, the evaluator goldens) the calc is evaluated in Hurmet's reading and rewritten, and if the two differ the rewrite uses `*` (Hurmet's plain product; in the library, the plate frequencies' outer products and the shaft's influence-matrix product). A function's body, whose operands' kinds aren't known and which isn't typeset, always gets `*`.
- What Hurmet itself read wrongly is left for the error, never carried over: a number against letters (`2h`), two plain numbers (`12 500`), an improper mixed fraction (`12 500/2`). So is a product inside a function's exponent, whose place in the text the parser doesn't keep.

It is used in three places:

1. **The error message**, which shows the rewritten calc.
2. **Make multiplication explicit**, a document command (the File menu in the toolbar; `Session::make_products_explicit`, the `make_products_explicit` command): every calc of the open document rewritten, as **one** commit through the normal commit path, with the message "Make multiplication explicit (ADR-0035): n calcs"; the calcs the rewriter left keep their error and are named in the result.
3. **The repository's own calcs** (templates, the table-template generator, skills, the function reference, design docs, Rust and JSON test fixtures), converted with `cargo run -p cruncha-templates --example explicit -- --write <files>`, which also evaluates each template's calcs before (Hurmet's reading) and after and reports any value that differs. The Hurmet importer, when it is built, uses the same rewriter. The conversion (2026-11-29): 254 of 377 templates, 1,894 calcs, 4,354 operators or fractions written, none left by hand, every value the same before and after; 6 calcs in skills and design docs; 5 function-reference examples; 75 statements in Rust test sources. Accepted ADRs and spike write-ups are records and keep Hurmet's spelling.

Hurmet's own golden fixtures are not rewritten: the parser goldens (`crates/cruncha-lang/tests/golden.rs`) run in Hurmet's reading (`cruncha_lang::hurmet::with_implied`), so they keep checking the port; the evaluator goldens (`crates/cruncha-eval/tests/golden.rs`) run each input through the rewriter first, so they check the rewriter against Hurmet's values as well.

A lint for "the grouping changed" is not needed: nothing is regrouped; the calc is an error until it is written out.

### 9. Typesetting

An explicit `×` is typeset as Hurmet typesets it (`×`; `·` as ⋅). What is typeset is what is computed: a fraction's numerator and denominator are what the operators group.

## Options Considered

### Option A: No implied multiplication, numbers as written (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Moderate: parser checks, a rewriter with its offsets, one document command |
| Cost | Every existing calc with an implied product is an error until rewritten (one command per document; the repository converted mechanically) |
| Scalability | n/a |
| Team familiarity | Mathcad's rule: products are written |

**Pros:** a product is always visible; no precedence rule for juxtaposition to learn or misread; a pasted number never changes value; the rewriter keeps old values and refuses the old defects. **Cons:** departs from Hurmet's most common spelling (`w L^2/8`); sources are longer; Hurmet documents need the command once.

### Option B: Implied multiplication with Hurmet's left-to-right precedence (the first draft)

`2h` = `2 h` = 2·h, at the precedence of `×` and `/`: `2h/3d` = 2·(h/3)·d. **Rejected by the owner:** `a/b c` reads as a/(b·c) to most engineers and is (a/b)·c here; the typeset fraction shows it, but only to a reader who looks.

### Option C: Implied multiplication with standard algebraic precedence (juxtaposition first)

`2 h/3 d` = `2h/3d` = (2h)/(3d) = 4, and `1/2 π` = 1/(2π). **Rejected by the owner** in favour of D's absence of the question: it silently changes the value of every existing `a/b c` (from (a/b)·c to a/(b·c)), and a space still decides a grouping the reader can't see.

### Option D: Keep Hurmet's readings and only typeset them honestly

`-2^2` typeset as `(-2)^2`, `2h` with an upright h, `12 500` as `12 × 500`. **Rejected:** the formula shows what is computed, but not what the engineer wrote; a checker has to notice an upright letter.

### Option E: `2h` is a unit unless the document defines h

**Rejected:** the meaning of a calc would change when someone defines or deletes `h` elsewhere.

### Option F: Read `12 500` as one number, since ADR-0034 displays it that way

**Rejected:** whether a space joins or multiplies would depend on the group being three digits; an error is never wrong.

### Option G: Keep mixed fractions as numerals (`3 1/2` = 3.5)

**Rejected by the owner:** two numbers side by side are read one way by Hurmet (a sum) and another by Mathcad (a product); writing `3 + 1/2` costs three characters.

### Option H: A lint instead of an error (for `2h`, `12 500`, implied products)

**Rejected:** a lint beside a wrong number is still a wrong number in the report.

### Option I: A comma between any two numbers outside brackets is an error, with or without a space

**Rejected:** `a, b = 1, 2 = ?` is a working multiple assignment; a decimal comma is typed without a space.

## Trade-off Analysis

The cost is Hurmet's terse spelling of products, paid once per document by the command and once for the repository by the conversion tool; in exchange every product, sign and number in a calc is read the one way it is written. The template library, converted and evaluated before and after, is the regression test, with Hurmet's goldens.

## Consequences

- `docs/design/03-hurmet-differences.md` lists each rule, and `skills/cruncha-calc-authoring` makes "always write ×" its first rule.
- `cruncha_lang::Error` has `Syntax` (a refused spelling, shown as it is) and `Implied` (an implied product, with the number and name for `2h`).
- The calc engine's goldens: parser goldens run in Hurmet's reading; evaluator goldens run through the rewriter (§8).
- Users' existing documents show an error on each calc with an implied product until "Make multiplication explicit" is run; the release note says so.

## Action Items

1. [x] §1, §3, §4, §5 in the lexer and parser; literal assignments give §3 and §5's errors. (`lexer.rs` `power_follows`, `name_start`; `parser.rs` `check_number_neighbours`, the unary minus after `^`, the power-after-unit check; `literal.rs` `number_spelling`.)
2. [x] §2: every implied product is an `Error::Implied` (`parser.rs` `implied_product`); the message carries the rewritten calc (`cruncha_eval::prepare`).
3. [x] §8: `cruncha_lang::hurmet::with_implied` records where Hurmet's reading multiplied; `cruncha_eval::explicit_products` rewrites a cell; the repository converted with `crates/cruncha-templates/examples/explicit.rs`.
4. [x] §8: "Make multiplication explicit": `Session::make_products_explicit`, one commit.
5. [x] §6 `atan2`; §7 `Stated` in user functions.
6. [x] Tests with hand-worked values for every row (`crates/cruncha-eval/tests/numbers.rs`); the rewriter's own tests; the differences doc; the skill.
7. [x] The release note for the first build with this change says that existing documents need "Make multiplication explicit". *(2026-11-30: `docs/CHANGES.md`, the first entry, with the command's new name from ADR-0042.)*
