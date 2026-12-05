---
name: cruncha-calc-authoring
description: How to write Cruncha calc cells. Always write the multiplication operator (no implied multiplication) and a function's parentheses (sin(x), never sin x). Covers the Hurmet-style statement form (name = expression = ?? unit), the display selectors ?, %, @ and !, units and dimensional rules, placeholders, data frames with a units row, user functions, and @test assertions. Use it whenever you create or edit a calc cell or turn a hand calculation into a Cruncha calc.
---

# Authoring calc cells

Calc syntax follows Hurmet's (see ADR-0002), with Cruncha's differences called out.

> **Always write the multiplication operator** (ADR-0035): `w × L^2 / 8`, `2 × h`, `2 × (a + 1)`, `ρ × g × h`. Cruncha has **no implied multiplication**: two factors side by side, with or without a space (`w L`, `2h`, `2 (a + 1)`, `(a)(b)`, `2π`), are an error, never a product. This differs from Hurmet, where `a/b c` meant (a/b)·c. Write `×` for numbers and quantities, `·` for a dot product, `*` for a matrix product (or a product of vectors element by element, as `∘`); between two vectors `×` is the cross product. The error shows the calc with its operators; File → `Make multiplication and function calls explicit` rewrites a whole document.

> **Always write a function's parentheses** (ADR-0042), straight after its name: `sin(θ)`, `sqrt(2)`, `ln(x)`, `log10(x)`, `f(x)`, `sin^2(θ)` or `sin(θ)^2` (both (sin θ)²). `sin x`, `sqrt 2`, `sin^2 θ` and `sin (x)` (a space before the parenthesis) are errors whose message says what to write. `√x` is the radical sign, an operator like `-x`, and needs no parentheses for one factor (`√(a + b)` for more). There is no `log_10`: write `log10(x)`.

## Statement forms

| Form | Example | Meaning |
| --- | --- | --- |
| Assignment | `L = 3.1 m` | Defines `L` from a literal |
| Placeholder | `p = 35 psi_` | A template input that a human must confirm; highlighted until they do |
| Calculation | `M = w × L^2 / 8 = ?? kip·ft` | Defines `M`, shows the full working, and displays the result in kip·ft |
| Anonymous result | `2 × L = ?` | Evaluates and displays the result without defining a name |
| Multiple assignment | `A, I_x, w_s = W12x26["A", "Ix", "weight"] = !` | Unpacks a single row of a data frame |

The display unit after the selector (`kip·ft`) must be dimensionally compatible with the result. If it isn't, the cell is an error; never pick a different unit to make the error go away.

## Display selectors

| Selector | Shows | Use for |
| --- | --- | --- |
| `?` | Formula, **blue echo** with every input value substituted, and the result | **Default for engineering checks.** Reviewers need the echo. |
| `%` | Formula and result, no echo | Only when the inputs are defined directly above |
| `@` | Result only | Table-like summaries |
| `!` | Nothing (computed and stored) | Data frames and large intermediate values |

Hurmet's doubled forms (`??`, `%%`) are accepted. **Cruncha is always unit-aware** (ADR-0007), so `?` and `??` behave the same.

### How numbers show (ADR-0034)

- **Precision and separators are settings**, not part of a calc: Settings → New documents → Numbers for the app, and Document settings → Numbers for one document (the document's wins; a `format = "…"` calc wins over both below it). Precision is Automatic (up to 15 significant digits, `h15`), a fixed 0–8 decimal places (`f2`: 2.50, always shown), or 2–10 significant digits (`r4`: 1235, 0.003250, trailing zeros kept). Separators can be `1,234.56`, `1.234,56`, `1 234,56`, `1 234.56`, `1’234.56` or `12,34,567.89`.
- **Always write numbers in a source with a dot and no thousands separators** (`F = 1234.56 kN`), whatever the document shows. A result such as `1.234,56 kN` in `read_doc` (its header says when) is one thousand two hundred thirty-four.
- **How a number is read (ADR-0035).** These would otherwise give a number nobody meant, so Cruncha reads them as mathematics or refuses them with a message saying what to write:
  - `-2^2` is −4 (the minus applies after the power, as in `-a^2`); `10^-2^2` is 10⁻⁴; write `(-2)^2` for 4.
  - Two numbers side by side are an error, never a product or a sum: `12 500`, `3 000`, `1 234.5` and `1’234` (a number copied from a result with separators) say to write `12500` or `12 × 500`. **Mixed fractions too:** `3 1/2` is an error; write `3 + 1/2` (3.5) or `3 × 1/2` (1.5). In a literal, write the decimal: `d = 5.9375 in`, not `5 15/16 in`.
  - A comma between digits outside brackets (`1,5`, `1.234,5`) is an error: write `1.5`. A list with a comma and a space (`a, b = 1, 2 = ?`) and commas inside brackets (`[1, 5]`, `max(1, 5)`) are unchanged; there a comma always separates, so `max(1,5)` is 5, never 1.5.
- A `format = "f3"` calc changes the places for the cells after it, down to the next `format` calc (ADR-0036; Hurmet's codes: `fN` places, `rN` significant figures, `eN` scientific, `hN` automatic). Calcs above it keep the document's setting. A document may have several; `format` is the one name that can be assigned more than once. Values from Python and Rust cells, and names unpacked from one value (`a, b = v`), are shown in the format in force where they are defined, and an echo shows a value as it was defined. Prefer the document setting; propose a `format` calc only for a section that needs different precision, and never to make a check look like it passes.

## Units

- Write units after the number: `100 lbf/ft`, `25 MPa`. A quantity has one unit: write 3 ft 6 in as `3.5 ft` (`3 ft 6 in` is an error). Inside a unit name, use `·` or a space for products, and `/` and `^` (or superscripts) in compound units (`kip·ft`).
- Mixing systems is fine (`2 m × 4 ft`); conversion is automatic. Pick a display unit that suits the reader's practice.
- Symbols: write the characters (`α`, `θ_1`, `°C`, `µm`, `kΩ`, `kN·m`, `m²`), not names: a bare `alpha` is a variable called alpha, shown as the word. Units also read the ASCII spellings `degC`, `degF`, `um` and `kohm` (shown as °C, °F, µm, kΩ), but write the symbols; `deg` is the angle, never a temperature. Calcs don't read `±`, `÷`, `≈`, `∞`, `∂` or arrows: use `/`, `derivative(…)` and so on.
- Temperatures: `°C` and `°F` are absolute; `Δ°C`, `Δ°F` and `ΔK` are differences (`10 Δ°C` = 10 K). Adding two temperatures in °C or °F, or scaling one by a plain number (`2 × T`, `T / 2`), is an error (the offset would count twice), and so is the same with gauge pressures (`psig`, `barg`). `T_b - T_a` is a difference: show it in `Δ°C`, `Δ°F` or K (showing it in °C is an error). `T + 5 Δ°C` is a temperature. `mean`, `min`, `max` and `median` take temperatures; `range` and `stddev` give a difference; `sum`, `rms`, `hypot` and `mod` refuse them. Times a dimensioned quantity a temperature is absolute (`p / (R × T)` with T in °C is right). In a compound unit °C and °F are per degree, with no offset: `12e-6 1/°C`, `W/(m·°C)`.
- Half-integer powers work in units: `MPa·√m`, `ksi·√in`, `m^0.5`, `m^(3/2)`. Give stress intensity and fracture toughness their units (`K_Ic = 50 MPa·√m`). `kpsi` and `Mpsi` are Shigley's spellings of ksi and 10⁶ psi.
- `rpm`, `rev/s` and `rad/s` are angular rates: `300 rpm` is 31.4 rad/s. A formula written for revolutions (Sommerfeld's N, V = πDN) needs `n = N / (1 'rev')`; pitch-line speed is `V = n × d / 2`. Showing a value given in rpm in Hz (or one given in Hz in rpm) is an error, because the radian has no dimension and the conversion would be off by 2π: write `f = n / 1 'rev' = ?? Hz` and `n = f × 1 'rev' = ?? rpm`. A computed rad/s shown in Hz is not caught: write `f = ω / (2 × π)`.
- Loops in a function work on exact fractions that grow; round each step of a long iteration (`x = roundSig(…, 15)`) or it slows down and can overflow.
- Display units may use parentheses and reciprocals: `= ?? 1/(N·m)`, `= ?? W/(m^2·K)`, `4 1/in`. The ohm is `Ω` or `ohm` (`kΩ`).
- Inside an expression a unit is quoted (`2 'in'`), and it binds to the number before it, so `(…)^2 'in'` makes `2 'in'` the exponent: write `(…)^2 × 1 'in'`.
- A quoted unit may follow only a number or a closing bracket (`3 'kN'`, `(a + b) 'mm'`, `[1; 2] 'm'`). After a name it is an error, because Hurmet multiplied by the unit (`L 'mm'` was L × 1 mm): write `L × 1 'mm'` for that product, or put the unit after the selector to show L in mm (`= ?? mm`).
- In an expression, letters right after a number are refused like any other juxtaposition (`2h`: write `2 × h`, or `2 'h'` for two hours). Only a literal assignment, with no selector (`L = 3 m`, `t = 2 h`), reads letters after a number as a unit, whatever the document defines; symbols such as `30°` and `5″` are units everywhere. `2in` (in is a keyword) is an error that says to quote the unit.
- Functions: write `sin(x)`, the parenthesis straight after the name (ADR-0042). `sin x`, `sin 2x`, `sin x y` and `sin (x)` are errors (write `sin(x)`, `sin(2 × x)`, `sin(x) × y`). A built-in's name without `(` (`exp x`, `max (a, b)`) is an error that says to write `exp(x)`; a name alone (`max = 3`) is a value, not the function.
- A power right after a quoted unit is an error, because it would raise the whole quantity (`3 'm'^2` was 9 m², typeset as 3 m²): write `(3 'm')^2` or `3 'm^2'`.
- Unitless ratios (utilization, `ϕ`, `t / r`) are plain numbers, also inside a matrix literal. A result of `0.87` that should be unitless but carries `in/ft` means the formula is wrong.
- A matrix literal can't hold units (`[1 'm'; 2 'ft']`, `[L; 2 × L]` are errors): write the unit outside, `[1; 2] 'm'`.
- A display unit that isn't a unit name (`= ?? kNm`) is an error, as on a quoted literal; check the Units palette for the name (`kN·m`).
- Rounding works in the unit the value is in: `round(5.3 'in')` is 5 in, `ceil(t)` with `t = 9.2 mm` is 10 mm, `roundn(2.54 'cm', "f0")` is 3 cm (whatever unit it is shown in). A value is in the unit it was written or shown in, kept through `-x`, a plain factor (`L / 2`) and sums in that unit; a product of quantities has none, so `round(a × b)` is an error: write `round(a × b / 1 'in^2') × 1 'in^2'` (significant digits, `roundSig` and `roundn(x, "r3")`, are the same relative precision in any unit, so there such a value is rounded in SI). `string(x, "f1")` gives the number in its unit with the unit (`2.5 cm`).

## Names

- Names can be Unicode with subscripts: `f_c′`, `ϕM_n`, `L_b`, `Δ_max`. Case and boldface matter. A prime goes after the subscript: `σ_body′`, `F_nt′` (`σ′_body` is `σ′` and `body` side by side, an error).
- A fraction isn't a literal: write a thread pitch of 1/13 in as `0.0769230769 in`, or calculate it (`P = 1 / 13 'in' = ?? in`).
- **Each name is defined exactly once in the whole document** (ADR-0004). For a second check of the same quantity, use a qualified name (`M_(u,2)`, `V_(u,end)`: a subscript with a comma goes in parentheses), not a redefinition. `M_u,2` is not one name.
- Define inputs above their use. Upward references still compute, but they get a lint badge.

## Descriptions

- A calc can carry a short description of what it defines: `attrs.description` on the cell (a string, e.g. `"Span, centre to centre of bearings"`). It is shown beside the typeset result, in the Variables panel (searchable), and in the right-hand column of the PDF report. A cell that defines several names shares one description.
- It is not part of the statement, so it never changes the result. Keep it to one line and say what the quantity *is* (and where it comes from, if not obvious), not its value: `"Factored moment, LC3"`, not `"M = 412 kip·ft"`.
- When you propose a calc, give every input and every key result a description. Keep the other `attrs` (such as `display`) as they were.

## Data frames

A literal data frame has headings in row 1, an optional **units row** in row 2, and data after that. Leave a unitless column's entry in the units row empty: anything that isn't a unit (such as `1`) makes row 2 data, and every column loses its unit. `#` in the first heading makes column 1 the row key.

```calc
beam = ``#name	A	Ix	weight
	in²	in⁴	lbf/ft
W12x26	7.65	204	26
W14x30	8.85	291	30`` = !
```

Access: `beam.W12x26.Ix`, `beam["W14x30", "A"]`, `beam.Ix` (the whole column). For anything beyond lookups (filtering, joins, large tables), use a Python cell with Polars (see `cruncha-code-cells`).

## Functions and tests

```calc
function utilization(demand, capacity)
    return demand / capacity
end
```

- A function can be defined on one line (ADR-0047): `f(x) = 3 × x^2`, `M(w, L) = w × L^2 / 8`. It is the same as a `function … end` block. A subscript in parentheses is still a name (`S_(u,r) = 106 kpsi`), and a statement that shows a result (`f(2) = ?`) is a call, not a definition.
- Functions are pure: they see only their parameters, not the document's other values. They can be defined anywhere, and can call other user functions (not themselves, directly or through another). Locals may have subscripts (`k_1`).
- An expression needs a display selector to define its name: `x = t / r` defines nothing (a lint says so); write `x = t / r = ??`, or `= !` to hide the result. Only a literal (`x = 5 mm`) assigns without one.
- Element-wise products of two vectors use `∘` (`s ∘ t`); `*` is the matrix product (it refuses mismatched lengths); `×` is the cross product of two vectors and `·` their dot product.
- `[403]` is a one-entry vector; `vcat([1; 2], 3)` stacks numbers and columns.
- A piecewise may end without `otherwise` (`{1 if k == 1; 2 if k == 2}`); if no condition holds, it's an error. Comparisons in conditions use `==`, not `=`.
- Assertions: `@test ϕM_n ≥ M_u`, or a range `@test 0.1 ≤ t/r ≤ 40` (or `and`/`or`); chains work in piecewise conditions too. Every pass/fail criterion of a check should be an `@test`, so CI can catch regressions. The report's cover lists every `@test` with OK or NOT OK and the sheet it is on. A test that couldn't be evaluated (an error, or an input from a Python or Rust cell that hasn't run) is listed as ERROR or NOT CALCULATED, never as OK. A test must be a comparison: `@test 5` or `@test "text"` is an error ("a test needs a comparison…"). A calc that asks for two results (`b = a + 1 = ?, c = a + 2 = ?`) or assigns an expression without a selector (`d = a / 4`) calculates nothing; the report prints it as NOT CALCULATED with the reason.
- Units in a test's comparison value are quoted: `@test V_u < 25 'kips'`.

## Built-in functions

The full list, each with an example whose result is checked by a test, is `crates/cruncha-eval/reference/functions.json` (the app's ƒx Functions palette). Units inside an expression are quoted: `hypot(3 'm', 4 'm')`.

Where Cruncha differs from Hurmet (ADR-0022, `docs/design/03-hurmet-differences.md`):

- `mod(a, b)` (and `a mod b`) is floored modulo with the sign of `b`, as Excel's `MOD`: `mod(-7, 3)` is 2. `rem(a, b)` has the sign of `a`. Both work for non-integers and units (`mod(7.5 'm', 2 'm')` is 1.5 m).
- `rms(v)` is the root mean square of its arguments or a vector's elements; for √(a² + b²) use `hypot`.
- `median` is the true median; `variance` and `stddev` are sample statistics (n − 1); the variance is in the unit squared.
- `asec`, `acsc`, `acot` (and their degree forms), `acsch`, `trace`, `Char` and `roundSig(x, n)` work. `sqrt(0)` and `0^0.5` are 0 (ADR-0025).
- Unit names: a unit's full name works as written (`Celsius`, `gauss`, `kilogram`, `mas` for milliarcsecond). Tesla and gauss are kg·s⁻²·A⁻¹; ampere-turn and gilbert are currents. `mmHg`, `inHg` and the water columns have their conventional values (133.322 Pa, 3386.39 Pa); `psig` and `barg` are gauge pressures, one standard atmosphere below `psi` and `bar` (`2 barg` = 3.01325 bar); `atm`, `torr`, `cP`, `cSt`, `St`, `nmi`, `ozf`, `kcf`, `arcmin` and `arcsec` work; `dB` is not a unit (a decibel is a ratio on a log scale). Angles convert exactly (`1 gon` = 0.9°). Every unit, with its aliases and size in SI, is in the app's Units palette (`cruncha_units::catalog`).
- Vectors and matrices (ADR-0022, second set): `×` of two 3-vectors is the cross product; `sum`, `product`, `mean`, `min`, `max`, `range` and `median` of a matrix use every element (`sum(A, 1)` and `sum(A, 2)` sum columns and rows); `|A|` of a square matrix is its determinant (Hurmet gave 1/det), in the unit to the nth power; a column times a row is the outer product, any lengths; `[a, b]^2` is element-wise, never complex; `zeros(m, 1)` and `ones(m, 1)` are columns of m.
- Units: `product` multiplies units (`product(2 'm', 3 'm')` is 6 m²); a vector in °C or °F converts like a single value; two-argument functions that need one unit (`atan2`, `mod`, `rem`, `hypot`, `sum`, `min`, `max`, …) refuse different units, and `gcd` refuses any unit. With two vectors (or matrices) of the same shape `min`, `max`, `sum`, `mean`, `hypot`, … work element by element (`max(V_1, V_2)` is the envelope); different shapes are an error. `sign` is a plain number. `cosd(0.5 'rev')` reads the angle in its unit (−1); a plain number is degrees. `findmax(v)` keeps the vector's unit.
- `atan2(x, y)` takes **x first** (as Excel's `ATAN2`; C, Python and MATLAB take y first): `atan2(1, 0)` is 0, `atan2(0, 1)` is π/2. Swap the arguments of a formula carried over from code.
- Inside a user function a parameter keeps the unit it was given in, so `round`, `ceil`, `floor` and `roundn(x, "f0")` there round in that unit, as at the top level.
- `lerp(xs, ys, x)`: x must have the unit of xs, the result has the unit of ys (`lerp(d, P, 15 'mm') = ?? kN`); xs must increase, and an x outside the table is an error. A fourth argument reads the table on log scales: `"log"` for both (an S-N curve), `"log x"` or `"log y"` for one.
- **Materials** (ADR-0051): the Materials tab inserts a material's values as calcs described by their basis and source, with these names: `E`, `G`, `ν`, `ρ`, `S_y`, `S_u`, `ε_f` (elongation, %), `K_Ic`, `k`, `c_p`, `α` (µm/(m·K)), `ρ_e` (resistivity), `T_m`; a second value of a kind gets a suffix (`E_2`, `S_y2`). A curve inserts as a function of its points, `E_T(T) = lerp([…] '°C', […] 'GPa', T)` (also `S_yT`, `k_T`, `S_a(N)` on log scales, creep `σ_R(T)`), then a chart `plot_ET = plot(E_T(T), T, …)`; G is inserted as `E / (2 × (1 + ν))` when the record has E and ν but no G. Functions are pure, so they hold their points.
- Data frames: `df["row", "col"]` with row names (first heading starting with `#`) is one value; selecting columns (`df[["C", "A"]]`, `df[1, 2:3]`, `df["A", "B"]`) gives a frame whose columns are found by name; a frame without a units row prints none.
- `e` is Euler's number unless the document defines `e` (an eccentricity, say); a definition wins and gets a warning. `j` works the same way for the imaginary unit.
- **Integrals and derivatives** (ADR-0046), computed numerically: `integral(expression, x, from, to)` and `derivative(expression, x, at)`. The second argument names the variable, which is the call's own: it needs no definition, and a document value with the same name isn't used inside the expression (it is outside, in the limits or the point). The result's unit is the expression's times the variable's (an integral) or over it (a derivative); the limits must share a unit, and an offset scale (°C, psig) can't be one. A last argument sets the relative tolerance (integral 1e-10, derivative 1e-8 by default); a result short of it is kept with a warning on the cell. The result is shown to the significant digits its error estimate supports (at most 14). Calls nest: `integral(integral(x × y, y, 0, 1), x, 0, 2)`. The calc shows them as ∫ and d/dx. No infinite limits yet.
- **Differential equations** (ADR-0048): `T = ode(rate, t, T, t0, T0, t1)` solves T′ = rate from t0 to t1 (Dormand–Prince, adaptive) and defines T as a function: `T(300 's')` reads it anywhere in the range solved. `t` and `T` are the call's own. A system: `x, v = ode([v; -k / m × x], t, [x; v], 0 's', [0.1 'm'; 0 'm/s'], 5 's')`, each element with its own unit; a second-order equation is written as a system. Each rate needs its unknown's unit per t's. A start in °C works (`-k × (T - T_a)` is a temperature difference). Values read are shown to the digits the error estimate supports; a seventh argument sets the tolerance (1e-8). Not yet: stiff equations (the solver stops with "too many steps").
- **The heat equation** (ADR-0048): `T = heat(α, x, x0, x1, t, t1, T0, left, right)` solves u_t = α u_xx on a bar from x0 to x1 for t from 0 to t1, from the start T0 (may depend on x). Each end is `fixed(T_s)`, `insulated()`, `flux(q, k)` (q into the bar, W/m²; k the conductivity) or `convection(h, T∞, k)`; α and the ends may depend on x and t. `T(x, t)` reads the answer, shown to the digits its error estimate supports (the grid is halved to estimate it). Example: `T = heat(1e-5 'm²/s', x, 0 'm', L, t, 20000 's', 20 '°C', fixed(100 '°C'), convection(100 'W/(m²·K)', 20 '°C', 10 'W/(m·K)'))`. 
- **The wave equation** (ADR-0048): `u = wave(c, x, x0, x1, t, t1, u0, v0, left, right)` solves u_tt = c² u_xx from the start displacement u0 and velocity v0 (each may depend on x); each end `fixed(u_s)` or `free()`. Example: `u = wave(100 'm/s', x, 0 'm', L, t, 0.02 's', 10 'mm' × sin(π × x / L), 0 'm/s', fixed(0 'm'), fixed(0 'm'))`, then `u(L / 2, 10 'ms')`.
- **Laplace and Poisson in 2-D** (ADR-0048): `u = poisson(f, x, x0, x1, y, y0, y1, left, right, bottom, top)` solves ∇²u = f (as written; f = 0 for Laplace) on a rectangle; f and the edges may depend on x and y; edges as for heat, at least one `fixed` or `convection`; a zero in any unit is zero. `u(x, y)` reads it. Example: `T = poisson(0, x, 0 'm', 1 'm', y, 0 'm', 1 'm', fixed(0 '°C'), fixed(0 '°C'), fixed(0 '°C'), fixed(100 '°C'))`. Torsion: `φ = poisson(-2 × G × θ, …, fixed(0), fixed(0), fixed(0), fixed(0))`. Not yet: disks and annuli.
- **Symbolic results** (ADR-0046, ADR-0047): `symbolic(operation)` gives a formula, worked out by SymPy. Operations: `derivative(E, x)` and `integral(E, x)` (no point, no limits; `integral(E, x, a, b)` for a definite one), `simplify(E)`, `expand(E)`, `factor(E)`, `limit(E, x, a)`, `series(E, x, a, n)`, `substitute(E, x, value)`, `solve(L == R, x)`. A one-line definition defines a function with it: `V(x, w) = symbolic(derivative(M(x, w), x))`; a value: `A = symbolic(integral(b × y, y, 0 'm', h)) = ?? m³`. User functions inside must be one-line definitions, and functions see only their parameters, so pass document values in (`M(x, w)`). The answer is stored with the document (used anywhere, with no Python), written as an ordinary calc expression, and checked numerically (a warning if it doesn't agree). It needs Python set up where it is first worked out; elsewhere it says it isn't available. Outside `symbolic(…)`, `simplify` and the others are errors. An answer SymPy gives in functions a calc doesn't have (erf, Γ, piecewise) is an error that says so.

- **Charts** (ADR-0050): `name = plot(y, x, a, b[, "options"]) = ?? y-unit, x-unit` draws y against x from a to b below the calc, live, and prints it in reports. x is the call's own. Several series as a column, `[V(x, a, P, R_A); …]` (one kind of unit); `curve(xs, ys)` for a curve whose x is itself an expression of the variable (Ramberg–Osgood: `plot(curve(ε(σ, E, σ_y, n), σ), σ, 0 'MPa', σ_max) = ?? MPa, %`); `points(xs, ys)` for data, drawn as markers. Either unit may be left out (then the units the values were stated in). Options in quotes: `"log x, log y, from zero, markers, y 0 to 20"`. The engine samples closely where a curve bends and keeps each jump (shear at a point load). Functions are pure, so a plotted function takes the document's values as arguments, and a series is named after its function: `plot(V(x, a, P, R_A), x, 0 'm', L)` labels V. The engineer can point at the chart, pin exact values (the engine's, with the slope and secant), and keep them as calcs; read a value yourself with a calc such as `V((2 'm'), a, P, R_A) = ?? kN`.
- **Samples** (ADR-0050 §5): `samples(y, x, a, b, n) = ?? y-unit, x-unit` is the series at n even values of x as a data frame (a column for x, one per series; a curve gives its x and y), in the units asked for, else as stated, live with the document's values. `S.M` is a column, `max(S.M)` its greatest value.

## Examples (each row is evaluated by a test)

`crates/cruncha-eval/tests/skills.rs` evaluates every row, top to bottom as one document, and every `calc` fence in the skills, so these are the engine's own answers.

| Calc | Result |
| --- | --- |
| `L = 3.1 m` | `3.1 m` |
| `w = 100 lbf/ft` | `100 lbf/ft` |
| `M = w × L^2 / 8 = ?? lbf·ft` | `1,293.01473880726 lbf·ft` |
| `M_2 = w L^2 / 8 = ?? lbf·ft` | error: `no implied multiplication` |
| `h = 3 m` | `3 m` |
| `H = 2h = ?? m` | error: `write 2 × h` |
| `θ = 30 deg` | `30 deg` |
| `y = sin θ = ?` | error: `needs parentheses` |
| `y = sin(θ) = ?` | `0.5` |
| `a = -2^2 = ?` | `-4` |
| `b = 12 500 = ?` | error: `Two numbers in a row` |
| `c = 3 1/2 = ?` | error: `Two numbers in a row` |
| `c = 3 + 1/2 = ?` | `3.5` |
| `A_1 = 3 'm'^2 = ?? m²` | error: `A power after a unit raises the whole quantity` |
| `A_1 = (3 'm')^2 = ?? m²` | `9 m²` |
| `t = round(5.3 'in') = ?? in` | `5 in` |
| `d = roundn(2.54 'cm', "f0") = ?? cm` | `3 cm` |
| `T_1 = 20 °C` | `20 °C` |
| `T_2 = 30 °C` | `30 °C` |
| `T_s = T_1 + T_2 = ?? °C` | error: `can't be added` |
| `T_m = mean(T_1, T_2) = ?? °C` | `25 °C` |
| `ΔT = T_2 - T_1 = ?? Δ°C` | `10 Δ°C` |
| `n = 300 rpm` | `300 rpm` |
| `ω = n = ?? rad/s` | `31.4159265358979 rad/s` |
| `f_1 = n = ?? Hz` | error: `off by 2π` |
| `f = n / 1 'rev' = ?? Hz` | `5 Hz` |
| `φ = atan2(0, 1) = ?` | `1.5707963267949` |
| `P = lerp([0; 10; 20] 'mm', [0; 5; 8] 'kN', 15 'mm') = ?? kN` | `6.5 kN` |
| `S = lerp([10; 1000], [1000; 100] 'MPa', 100, "log") = ?? MPa` | `316.227766016838 MPa` |
| `V = max([1; 2; 3], [4; 0; 6]) = ?` | `[4; 2; 6]` |
| `M_w = integral(w × x, x, 0 'ft', L) = ?? lbf·ft` | `5,172.058955229 lbf·ft` |
| `V_L = derivative(w × x^2 / 2, x, L) = ?? lbf` | `1,017.0603674541 lbf` |
| `I_x = integral(x, x, 0 'in', 1 's') = ?` | error: `same kind of unit` |
| `q(x) = 3 × x^2` | `3 × x^2` |
| `Q_q = integral(q(x), x, 0, 2) = ?` | `8` |
| `M_q(x, w) = w × x^2 / 2` | `w × x^2 / 2` |
| `S = samples(M_q(x, w), x, 0 'ft', 10 'ft', 3) = !` | `samples(M_q(x, w), x, 0 'ft', 10 'ft', 3)` |
| `M_5 = S.M_q[2] = ?? lbf·ft` | `1,250 lbf·ft` |
| `C = plot(M_q(x, w), x, 0 'ft', 10 'ft') = ?? lbf·ft, ft` | `chart below` |
| `C_2 = plot(M_q(x, w), x, 0 'ft', 10 'ft', "logy")` | error: `the options are log x` |
| `@test M > 0 'lbf·ft'` | `M > 0 'lbf·ft', ok ✓` |

## Checklist before proposing a calc

- [ ] Every product is written with an operator (`×`); no two factors side by side.
- [ ] Every input has a unit, and a cited source or a placeholder `_`.
- [ ] Inputs and key results have a description (`attrs.description`).
- [ ] `?` on every check result, so the echo is visible.
- [ ] No duplicate names (`read_doc` / `check`).
- [ ] An `@test` for each acceptance criterion.
- [ ] Prose states the assumptions (support conditions, load combination, code edition).
