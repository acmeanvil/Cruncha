# Where Cruncha's calc language differs from Hurmet

Cruncha's calc engine (`crates/cruncha-lang`, `crates/cruncha-units`, `crates/cruncha-eval`) is a port of Hurmet's `src/` at commit `87f30ed0` (spikes S1 and S2b). Where Cruncha behaves differently, on purpose, it's listed here. Hurmet documents imported later are read with Cruncha's meanings.

## Document model

- **One definition per name** (ADR-0004). Hurmet lets a later cell redefine a name; Cruncha reports a duplicate. The exception is `format` (ADR-0036): as in Hurmet, each `format = "…"` calc applies from where it stands to the next one, and a document may have several. Before the first, the document's number setting applies, else the app's (ADR-0034).
- **Names unpacked from one value** (`a, b = [1/3, 2/3]`, `A, I_x = beam["A", "Ix"]`) are shown in the `format` in force (ADR-0036). Hurmet shows them with `h15` whatever the format.
- **Always unit-aware** (ADR-0007). Hurmet's unit-aware mode is a per-document switch; Cruncha has no switch.

## Built-in functions (ADR-0022)

| Function | Hurmet | Cruncha |
| --- | --- | --- |
| `mod(a, b)`, `a mod b` | `\|rem(a, b)\|`, and wrong for non-integers (`mod(7.5, 2)` = 3). The operator is refused when unit-aware. | Floored modulo, `a − b·⌊a/b⌋`, with the sign of `b`. Exact for rationals; the arguments share a unit; `b = 0` is an error. |
| `rem(a, b)` | Wrong for non-integers. | Truncated remainder, with the sign of `a`. |
| `hypot(a, b, …)` | No absolute values: `hypot(-3, -4)` = −5. | Absolute values; 0 when all are 0. |
| `rms` | `rms(a, b)` = `hypot(a, b)`. | The root mean square of its arguments or a vector's elements, `√(Σx²/n)`. |
| `median` | The midrange, `(max + min) / 2`. | The middle value, or the mean of the two middle values. |
| `variance`, `stddev` | TypeError (missing `Rnl.pow`). | Sample statistics (n − 1); the variance is in the unit squared. |
| `asec`, `acot`, their degree forms | An inverted range check, then a TypeError (missing `Math.atn`). | `acos(1/x)` and `atan(1/x)`; `acot(0)` is π/2. |
| `acsc`, `acscd`, `acsch` | TypeError. | `asin(1/x)` and `asinh(1/x)`. |
| `trace` | Not implemented (missing `Matrix.trace`). | The sum of a square matrix's diagonal. |
| `Char` | Not found when unit-aware. | Works. |
| `roundSig(x, n)` | Known to the parser, not to the evaluator. | x rounded to n significant digits. |
| Fixed format (`format = "f2"`, `roundn(x, "f2")`, `string(x, "f2")`, `round`) | A value between −1 and 0 loses its minus sign: −0.25 shows as 0.25, `round(-0.7)` is 1. | The sign is kept: −0.25, `round(-0.7)` = −1. A value that rounds to zero shows as 0, without a sign. |
| `×` (cross product) | `[]` for any two 3-vectors. | The cross product, shaped like the first vector. |
| `sum`, `product`, `mean`, `min`, `max`, `range`, `median` of a matrix | 0. | Over every element. |
| `\|A\|` of a square matrix | 1/det(A), and row swaps didn't change the sign. Hurmet's golden `\|matrix\|` expects 0.0054333; Cruncha gives 184.05. | det(A), in the unit to the nth power; 0 when singular. |
| Column × row (outer product) | "Mis-matched number of elements" unless the row has 2 elements. | Any lengths. |
| `product` | The unit of the first argument (`6 m` for `product(2 'm', 3 'm')`). | The product of the units (`6 m²`). |
| A vector in an offset unit (°C, °F) | Converted wrongly (`[20; 30] °C` = [−166.52; −156.52] °F). | As a single value ([68; 86] °F). |
| `zeros(m, 1)`, `ones(m, 1)` | One element. | A column of m. |
| `[a, b]^n`, `[a; b]^n` | Read as a complex number. | Element-wise. |
| Two-argument functions (`atan2`, `gcd`, `hypot`, `sum`, …) | Unit checks discarded: `atan2(1 'm', 1 's')` = 0.785. | Different units are an error; `gcd` takes no unit. |
| `[x, y]` of column vectors inside an expression | "does not understand the expression". | The matrix of those columns. |
| `M[rows, a:step:b]` (stepped columns) | Every element undefined. | Every step-th column. |
| Data frames | A column name first in `df[…, …]` spanned the number of columns as rows; a column range looked up `columnMap[NaN]`; columns by a row of names were undefined; a selection's columns were keyed by the source's first headings; a frame without units printed a row of "undefined". | Each selects what it says; a missing column on a frame without row names says "no column named". |
| `e` | Not a constant ("Variable e not found"). | Euler's number unless the document defines `e`; a definition wins and gets a warning (as for `j`). |
| `ℏ` | Has an evaluator case for it; as ported, that case was never reached (the lexer reads `ℏ` as a name), so it was "Variable ℏ not found". Hurmet itself wasn't run to compare. | The reduced Planck constant, 1.054571817 × 10⁻³⁴ J·s (ADR-0043). The other physical constants are inserted as calcs from the Constants tab, never built in. |
| `integral(…)`, `derivative(…)` | Not functions. | Numeric integrals and derivatives (ADR-0046 §1): the parser quotes the first argument as a body evaluated later (as `∑`'s) and binds the second as the call's own variable, kept out of the calc's reads; units follow from the mathematics; the result is shown to the digits its error estimate supports (at most 14); the calc shows them as ∫ and d/dx. |
| `ode(…)` | No ODE solver. | Dormand–Prince 5(4) in the engine; `T = ode(…)` defines T (no selector needed) as a function that interpolates the solution; a vector of rates or start values is read element by element, each with its own unit (ADR-0048). |
| `plot(…)`, `curve(…)`, `points(…)`, `samples(…)` | `plot()` exists only inside `draw()` (a function to sketch); the parser quotes it there. | No `draw()`. `plot` is a calc whose value is a chart: series sampled by the engine with their jumps kept, axes in the units `= ?? y, x` asks for, drawn live in the editor and as vector graphics in reports; `samples` gives the series as a data frame (ADR-0050). The parser's quoting for `draw()`'s `plot` is removed. |
| `'20 degC'`, `'5 um'`, `'4.7 kohm'` | Unknown units. | ASCII spellings of `°C`, `°F` and the micrometre, and short prefixes on `ohm`, as Pint writes them; shown as `°C`, `µm`, `kΩ` (ADR-0052). `deg` is still the angle. |
| `ɛ`, `ϑ`, `ϖ`, `ϱ`, `ϵ` in a name | Not identifier characters (only ϕ of Greek's variant forms was), so `\varepsilon` and `\vartheta`, which the lexer itself turns into ɛ and ϑ, made names nothing could read. | Letters, like the rest of Greek (ADR-0052). |
| `lerp(xs, ys, x, "log")` | `lerp` takes three arguments. | A fourth argument, `"log"`, `"log x"` or `"log y"`, reads the table on log scales (an S-N curve; ADR-0051). `lerp` now carries its argument count in the RPN, as reducers do. |
| `heat(…)`, `wave(…)`, `poisson(…)` | No PDE solver. | The 1-D heat equation by Crank–Nicolson (`fixed`, `insulated`, `flux`, `convection` ends) and the 1-D wave equation by the trapezoidal rule (`fixed`, `free` ends), and Poisson's equation on a rectangle by the five-point Laplacian, in the engine; the answer a function of two variables (ADR-0048). |
| `symbolic(…)` | No symbolic results. | A formula worked out by SymPy through the app, stored with the document and checked numerically; the calc's source keeps the call and the answer takes its place when evaluated (ADR-0046 §2, ADR-0047 §1). |
| `f(x) = expression` | An expression with no selector: defines nothing. | A one-line function definition, the same as a `function … end` block, shown as written (ADR-0047 §2). Not when the `(` follows `_` (`S_(u,r)`, a subscript) or a selector follows `=`. |
| `∑_(i=1)^n …` | The index is listed as something the calc reads; only one sum's index is shown as its name in the echo; the body is evaluated without units. | The index is the sum's own, not a dependency, and every sum's index is shown as its name (ADR-0047 §3). The terms are added as `+` adds them, with units (Hurmet evaluated the body without units, so a document value lost its unit); an offset scale can't be summed. |

## Built-ins and units (ADR-0032, pattern 2)

Hurmet keeps a quantity as its SI value and its dimensions, and several built-ins worked on that number and forgot the unit. In Cruncha every built-in states what it does with units (keeps, requires equal, requires none, converts), and `crates/cruncha-eval/tests/units_of_builtins.rs` checks each one against quantities in cm, in, ft, °C or kip. A quantity also remembers the unit it was written or shown in (a quoted unit, or a variable's unit), through negation, a plain factor and sums in that unit; functions that depend on the unit use it.

| Case | Hurmet | Cruncha |
| --- | --- | --- |
| `min`, `max`, `sum`, `mean`, … of two or more vectors (EVAL-1) | Mapped over the first and read the others as numbers: `max([1; 2; 3], [4; 0; 6])` = [1; 2; 3], `min(…)` = [0; 0; 0], `hypot([3; 6], [4; 8])` = [4; 8]. | Element by element, as with a vector and a number: [4; 2; 6], [1; 0; 3], [5; 10]. Different shapes are an error. |
| `round`, `ceil`, `floor`, `roundn`, `roundSig`, `⌈x⌉`, `⌊x⌋` of a quantity (EVAL-2) | Rounded the SI value: `round(5.3 'in')` = 0 in, `ceil(2.1 'ft')` = 3.28 ft, `round(250 'cm')` = 300 cm. | Round in the unit the value is stated in: 5 in, 3 ft, 250 cm; `roundn(2.54 'cm', "f0")` = 3 cm whatever the display unit. A quantity without one (a product of variables) is an error that says how to write it: `round(x / 1 'in') × 1 'in'`; to significant digits (`roundSig`, `roundn(x, "r3")`), which is the same relative precision in any unit, it is rounded in SI. A plain number is unchanged. |
| `string(x, "f1")` of a quantity | The SI value: `string(2.54 'cm', "f1")` = "0.0". | The value in its stated unit, with the unit: "2.5 cm". |
| `lerp(xs, ys, x)` (EVAL-6, EVAL-11) | Units ignored: the result was a bare SI number (250,000 for 250 kN), and x in any unit (or none) was accepted. Unordered xs used the first bracket that held x. | x must have the dimensions of xs; the result has ys's unit. xs must increase; an x outside the table says so. |
| `cosd(x)`, `sind(x)`, … of an angle in a unit | `cosd(0.5 'rev')` read the SI value (π) as degrees. | An angle in a unit is that angle (cosd(0.5 'rev') = −1); a plain number is still degrees. |
| `findmax(v)` of a quantity vector | The largest element as a plain SI number. | In the vector's unit. |
| `sign(x)` of a quantity | −1, 0 or 1 in the argument's unit: `sign(-3 'in')` = −1 m. | A plain number. |
| A quoted unit, or a quantity, inside a matrix literal (EVAL-7) | Dropped without a word: `[1 'm'; 2 'ft']` = [1; 0.6096], plain. Only a variable was refused. | Refused, as for a variable: "Matrix elements cannot contain a unit. Write the unit outside the matrix." A ratio whose units cancel is still a plain number (ADR-0025). |
| An unknown display unit, `= ?? kNm` (EVAL-8) | Printed as a label after the SI value: `2 'MPa' = ?? kNm` showed 2,000,000 kNm kg·m⁻¹·s⁻². | "Unrecognized unit name: kNm", as for a quoted unit. |
| Temperatures (and gauge pressures) on a scale with an offset (EVAL-10) | Added and scaled as absolute values: `20 '°C' + 30 '°C'` = 323.15 °C, `2 × 20 '°C'` = 313.15 °C, `30 '°C' − 10 '°C' = ?? °C` = −253.15 °C. | Adding two, or scaling one by a plain number, is an error; their difference is a difference (`= ?? Δ°C` shows 20 Δ°C), and showing it in °C is an error. A difference added to a temperature is a temperature. `−T`, `abs`, `sign`, `round` of a temperature work on its own scale (−(20 °C) = −20 °C, \|−10 °C\| = 10 °C). Functions that average or compare (`mean`, `min`, `max`, `median`) take temperatures; `range` and `stddev` give a difference; `sum`, `rms`, `hypot`, `mod`, `product` refuse them. With a dimensioned factor a temperature is absolute, as physics wants (`ρ × R × T`). |
| Hz and rpm (UNIT-3) | Converted into each other off by 2π, since the radian is dimensionless: 300 rpm = 31.4 Hz. | An error when a value given in an angular rate (rpm, rev/s, rad/s) is shown as it is in Hz, or the reverse, saying to divide or multiply by 1 'rev' (`n / 1 'rev' = ?? Hz` is 5 Hz). A value already divided by a number (`ω / (2 × π) = ?? Hz`) isn't checked. |
| `1/°C`, `1/°F` (UNIT-1) | Not a unit (ADR-0025 added the reciprocal form). | Per degree, with no offset, as in every compound unit (`W/(m·°C)`, `°F/h`): 12e-6 1/°C is 12e-6 1/K. Only a bare °C or °F (or a gauge unit) has an offset. |

## How a calc is read: no implied multiplication (ADR-0035, ADR-0032 pattern 1)

**Cruncha has no implied multiplication.** In Hurmet two factors side by side multiply (`w L^2/8`, `2 (a + 1)`, `(a)(b)`), at the precedence of `×` and `/`, left to right, so `a/b c` is (a/b)·c and `8/2(2+2)` is 16. In Cruncha a product is always written with an operator (`×`, `·`, `*`), and two factors side by side are an error whose message shows the calc with its operators. Nor is a function applied to what follows it without parentheses (ADR-0042): `sin(x)`, never `sin x`. A Hurmet document's calcs are errors until rewritten: "Make multiplication and function calls explicit" (File menu) rewrites a whole document in one commit, keeping every value Hurmet's reading gave (`cruncha_eval::explicit_products`; `a/b c` becomes `a/b × c`, `sin x y` becomes `sin(x) × y`). The Hurmet importer, when there is one, uses the same rewriter. Accepted ADRs and the spike write-ups still show calcs in Hurmet's spelling (`M = w L^2 / 8`); they are records and are not edited.

Hurmet's lexer also decided a sign, a unit or a second number next to a number literal before the document's names or the usual precedence had a say. Cruncha reads them as an engineer writes them. "In an expression" is a calc with a display selector, a function body or an `@test`; a literal assignment (`L = 3 m`, no selector) keeps Hurmet's reading of a number and its unit.

| Case | Hurmet | Cruncha |
| --- | --- | --- |
| Two factors side by side: `w L`, `3 x y`, `2 (a + 1)`, `a (b + c)`, `(a)(b)`, `a/b c`, `[a b]` | A product, left to right at the precedence of `×` and `/`: `a/b c` = (a/b)·c, `1/2 a` = a/2. | An error: "Cruncha has no implied multiplication: write w × L. The calc with its operators: …". |
| Letters against a number in an expression (EVAL-4): `2h`, `3d`, `2m`, `2ft`, `2π` | A unit, even when the document defines the name: with `h = 3 m`, `2h` was 7,200 s, `2h/3d` 0.0278. `2π` and `2sin(1)` were errors. | An error like every juxtaposition ("write 2 × h"); when the name is a unit name the message adds "For a quantity in h, quote the unit: 2 'h'". The rewriter leaves these alone, since neither reading can be assumed. `2in`, `2to` (a keyword) are an error that says to quote the unit. Symbols that can't be names stay units (`30°`, `5″`, `Δ°C`, `Å`, the ohm sign U+2126). |
| A quoted unit after a name: `L 'mm'` | L times one millimetre (a product nobody wrote). | An error: write `L × 1 'mm'`, or show L in mm with `= ?? mm`. A quoted unit may follow only a number or a closing bracket (`3 'kN'`, `(a + b) 'mm'`, `[1; 2] 'm'`). |
| A minus before a number with a power (EVAL-3): `-2^2`, `2 × -3^2`, `10^-2^2`, `-2²` | The sign was part of the number: 4, 18, 10,000, 4 (while `-a^2` was −4). `2^-a` was "does not understand". | The unary minus, below the power, as for a name: −4, −18, 0.0001, −4; `2^-a` is 1/4. `-2 + 3`, `10^-2`, `x = -5 m` are unchanged. |
| Two numbers separated by a space (EVAL-5): `12 500 × 2`, `3 000`, `1 234.5` | Multiplied: 12,000, 0, 234.5. A literal said "Unrecognized unit name: 500 N". | An error: "Two numbers in a row (12 500): write 12500, without thousands separators, or 12 × 500." Also for `1’234` (ADR-0034's Swiss style) and in literals. ADR-0034's displayed numbers pasted back are the same number or this error. |
| A mixed fraction: `3 1/2`, `5 15/16`, `d = 5 15/16 in`, `12 500/2` | One number: 3.5, 5.9375; `12 500/2` was 12 + 500/2 = 262 and `3 000/7` was 3. | An error, in expressions and literals: "Two numbers in a row (3 1/2): write 3 + 1/2 for 3.5, or 3 × 1/2 for the product 1.5." (Mathcad reads a product.) The rewriter writes `(3 + 1/2)` in a calc and the exact decimal (`5.9375 in`) in a literal. |
| A power after a quoted unit (EVAL-9): `3 'm'^2`, `3 'm'²` | The whole quantity: 9 m², typeset `3 m^2` (reads as 3 m²). | An error: write `(3 'm')^2` or `3 'm^2'`. |
| A comma between digits outside brackets (EVAL-14): `1,5`, `1.234,5` | A one-row table. A literal `z = 1,5` silently had no value. | An error: write the decimal point as a dot, and put a list in brackets. `a, b = 1, 2 = ?` (a comma and a space), `[1, 5]` and `max(1,5)` are unchanged. |
| A function called without parentheses (ADR-0042 §1): `sin x`, `cos θ`, `sqrt 2`, `ln x`, `log10 x`, `sin^2 x`, `sin²x`, `sin^-1 x`, `\sin x` | The function of the one factor after it: `sin x y` was sin(x)·y, `sin 2x` sin(2)·x, `sin x^2` sin(x²), `sin a + b` sin(a) + b, `sin x!` sin(x!) (typeset sin(x)!). `\sin x` gave x. | An error that says what to write: "A function call needs parentheses: write sin(x).", with the calc written out (`sin x y` → `sin(x) × y`). `sin^2(x)` and `sin(x)^2` are both (sin x)²; `sin^-1(x)` is asin. `√x` (the radical sign) is an operator, as `-x` is, and needs no parentheses. |
| A space between a function and its parenthesis: `sin (x)`, `sqrt (2)`, `max (a, b)`, `f (x)` | `sin (x)` and `sqrt (2)` were calls; `max (a, b)` and `f (x)` were a value named max (or f) times a group. | An error: write `sin(x)`. For a built-in that Hurmet never called without its parenthesis (`exp x`, `abs a`, `max (a, b)`): "write exp(x) to call exp, or exp × x to multiply a value named exp". A user function's name can't be told from a value's, so `f x` is the implied-product error. |
| A user function's parameter or local, rounded (ADR-0035 §7) | (Hurmet rounded the SI value; see EVAL-2 above.) | Keeps the unit it was stated in: `r(5.3 'in')` with `r(x) = round(x)` is 5 in. |

`atan2(x, y)` keeps Hurmet's order, x first (as Excel's `ATAN2`, unlike C, Python and MATLAB); the reference says so and its example is asymmetric (EVAL-12).

Hurmet's golden tests: the parser goldens (`crates/cruncha-lang/tests/golden.rs`) run in Hurmet's reading (`cruncha_lang::hurmet::with_implied`), so they keep checking the port; `2ft + 3inch`, `1micron`, `12weeks`, `1USD`, `2CAD`, `3ft·in` and the TeX of `f_c′=4500psi` are corrections there (a number against letters is a product in that reading, not a unit). The evaluator goldens (`crates/cruncha-eval/tests/golden.rs`) run each input through the rewriter first: 238 of 250 pass. The 12 known differences, each with its reason in the test's `KNOWN_GAPS`, are the same eight (which the rewriter leaves for the error), three mixed fractions (`0 7/8`, `5 7/8`, `-3 3/8`: the rewriter writes their decimal, which displays as a decimal, not as Hurmet's ⅞), and `|matrix|` (ADR-0022, above).

## Statements

| Statement | Hurmet | Cruncha |
| --- | --- | --- |
| A chained comparison, `0 ≤ x ≤ 1` (unit-aware) | "Comparing incompatible units", even for plain numbers: the second comparison checked the first one's result, which has no unit. | Each comparison checks its own pair: `x` against 0, then `x` against 1. |
| `sqrt(0)`, `0^0.5`, `0^(p/q)` with q even (ADR-0025) | "Error while taking root." | 0. Zero to a negative fractional power is "Divide by zero". |
| A compound `@test`: a chain (`@test 0.1 ≤ g ≤ 40`) or `and`/`or` (ADR-0025) | Shows `true` or `false` and sets no check, so reports and tests saw "not evaluated". A chain lost its boolean flag (the second comparison added it again). | A check that passes or fails, shown as the condition with "ok ✓" or "n.g."; a chain also works as a piecewise condition. |
| A local with a numeric subscript in a function (`k_1 = …`, then `k_1`) (ADR-0025) | "Variable k₁ not found": stored as typed, read as `k₁`. | Stored and read as `k₁`, as top-level names are. |
| `[403]`, a one-entry matrix literal (ADR-0025) | The bare number: `length([403])` = 0, so a loop over it did nothing. | A one-entry column vector. `[v]` of a vector or matrix is still that value. |
| `vcat` of a column and a number, or a one-entry column (ADR-0025) | "does not understand the expression". | One column. |
| A ratio whose units cancel (`t / r` in mm/mm) in a matrix literal (ADR-0025) | "Matrix elements cannot contain a unit". | A plain number. |
| A name with a double prime, `δ_P″ = … = ??` (ADR-0025) | Not an assignment (`″` isn't a name character), and a use read it as `δ_P′′`. | `″` and `‴` after a name are its primes, so definition and use agree; after a number `″` is still the inch. |
| A piecewise without `otherwise`, `{1 if k == 1; 2 if k == 2}` (ADR-0025) | Always "Logic operation “if” on a non-boolean value": an `otherwise` was added anyway and the last comparison lost. `{a if c; b}` lost the last character of b. | Each condition is tested in order; none holding is an error. `{a if c; b}` still means b otherwise. |
| A display unit with parentheses, `= ?? 1/(N·m)`, `(N·m)^-1` (ADR-0025) | Not a calculation (the selector's unit couldn't contain parentheses), and `(N·m)^2` was a malformed unit. | Works. |
| `1/in`, `1/Δ°F` after a number (ADR-0025) | "Unrecognized unit name" (the 1 read as an exponent). | A reciprocal unit. |
| A `for` loop over a range, unit-aware (ADR-0025) | The index had no unit, so `sin(k)` or `k + 0` failed. | The index is a plain number. |
| `e^x` where the document defines `e` (ADR-0025) | Always Euler's number: the parser replaced `e` before `^` with its value (Hurmet's golden `e^z1` expects that). | The document's `e`; Euler's number only when the document doesn't define `e`, as everywhere else (ADR-0022). |
| A unit after a power, `(…)^2 'in'` (ADR-0025) | "Calculated units are not compatible…": `2 'in'` is read as the exponent. | The grammar is the same; the error says to write `(…)^2 × 1 'in'`. |
| `@test` of something that isn't a comparison (`@test 5`, `@test "text"`) | Shows the value and sets no check. | An error, "a test needs a comparison…" (the app's engine; ADR-0032 REP-7), so a report never counts it as a pass. |
| A name with a comma in its subscript, `X_(CO2,dry) = … = ?` | Read as a multiple assignment (`a, b = …`) and refused; only a literal assignment worked. | One name, as the lexer reads it; a multiple assignment still needs names that are valid on their own. |

## Language extensions (ADR-0025)

Cruncha accepts these; Hurmet doesn't. A Hurmet document never uses them, so importing one is unaffected.

- **User functions call user functions.** `function outer(x) … inner(x) … end` calls the document's `inner`. A function still sees only its arguments, not the document's other values. A function that calls itself is refused when it's prepared. Two that call each other are a cycle (ADR-0004).
- **Calls are reads.** A calc reads the user functions it calls, and a function reads those it calls. So changing `inner` recomputes every calc that uses `outer` (in Hurmet a calc's dependencies listed only variables).
- **Half-integer unit powers:** `MPa·√m`, `ksi·√in`, `m^0.5`, `m^(1/2)`, `m^(3/2)`, `√(N·m)`. Stress intensity and fracture toughness carry their units. Other fractional powers are refused.
- **Lints** the editor and `check` show: an expression without a display selector defines nothing (`x = t / r`, add `= ??`); `K_Ic,req = …` assigns two names (write `K_(Ic,req)` for one).

## Units (ADR-0022)

- **A unit's own name wins.** Hurmet stripped a plural *s* and an SI prefix before looking a name up, so names in its own table were unknown: `Celsius`, `gauss`, `kilogram`, `kilobyte`, `centistoke`, `dekan` and `megaton TNT`. And `mas` (milliarcsecond) read as milli-annum. Cruncha looks up the whole name first, then the singular, then prefixes.
- **Corrected table rows** (`crates/cruncha-units/tools/gen_table.py`, `CORRECTIONS`):
  - The Fahrenheit gauge is 459.67, not 459.
  - Tesla and gauss are kg·s⁻²·A⁻¹; Hurmet had m⁻²·kg⁻²·s⁻²·A⁻¹.
  - Ampere-turn and gilbert are a current; Hurmet had temperature × luminous intensity.
  - (ADR-0032, with the source of each value in `CORRECTIONS`: NIST SP 811 Appendix B, the SI Brochure.) The conventional columns: `mmHg` is 133.322387415 Pa (Hurmet: 133), `inHg` 3386.388640341 Pa (3378), `cmHg`, `mH₂O`, `cmH₂O`, `inH₂O`, `ftH₂O` likewise. `barg` is a gauge unit, one standard atmosphere (1.01325 bar) above `bar` (Hurmet had no offset); `psig`'s offset is 101325 Pa to all digits (14.695948775513 psi; Hurmet 14.6959).
  - The dalton (`Da`, `amu`) is 1.66053906892 × 10⁻²⁷ kg and the electronvolt 1.602176634 × 10⁻¹⁹ J, the CODATA 2022 values the constants library carries (ADR-0043; Hurmet's dalton was in grams and its electronvolt CODATA 1998's); the mole (and the katal) counts 6.02214076 × 10²³ entities, the SI's exact Avogadro number (Hurmet: 6.02214179 × 10²³, CODATA 2006); `hartree` is added; `Mscfd`, `MMscfd`, `Mscfh` are volume rates (Hurmet: volumes); the smoot is a length (a mass); the poundal is 0.138254954376 N exactly (lbf/32.174); the footlambert is 1/π cd/ft² (1/π cd/m²); `as`, the arcsecond, had a factor that didn't parse.
  - π is given to 50 digits in every factor (Hurmet: 15), and `°` is π/180 rather than 0.0174532925199433, so angles convert exactly: `1 'gon' = ?? °` is 0.9 (Hurmet 0.899999999999999), `cos(60 'deg')` is 0.5.
- **Added units** (ADR-0025): `Ω` and `Ω` (the ohm by its symbol, with prefixes: `kΩ`), `kpsi` (= ksi) and `Mpsi`, Shigley's spellings; `Δ°C`, `Δ°F` and `ΔK`, temperature differences without an offset (`10 Δ°C` = 10 K, `18 Δ°F` = 10 Δ°C).
- **Added abbreviations** (ADR-0032, UNIT-4): `atm`, `torr`, `cP`, `St`, `cSt`, `nmi`, `ozf`, `kcf`, `arcmin`, `arcsec`. `dB` is not a unit: a decibel is a logarithmic ratio, not a factor.
- Unchanged, but worth knowing: `kilobyte` is 1024 bytes (`kB` and `KiB` are separate units), and `kpph` is kilopascals per hour.

Internally, `Rational::power` for a negative base and a fractional exponent p/q now returns the real root only when q is odd (Hurmet's test went through its broken `mod`). Calcs aren't affected: a negative base takes the complex principal root there, as before (`(-8)^(1/3)` = 1 + j 1.732).

None of Hurmet's golden tests encoded these function and unit bugs except `|matrix|` (above). `crates/cruncha-eval/tests/functions.rs` covers each row of ADR-0022's tables, `tests/units_of_builtins.rs` and `tests/numbers.rs` those of ADR-0032 and ADR-0035, and `crates/cruncha-units/tests/conversions.rs` the corrected factors.
