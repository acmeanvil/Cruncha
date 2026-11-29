# A2 Calc engine (Reviewer A, ADR-0032 design review)

- Revision: 828c1cc. Machine: the owner's Mac (macOS 26, x86_64, 8 cores).
- Scope: `crates/cruncha-lang`, `crates/cruncha-eval`, `crates/cruncha-units`, as the app uses them (`UnitAware::Always`, starting format `h15`).
- Method: about 450 statements were evaluated through `cruncha_eval::prepare` and `evaluate` with a small probe program, and each result was compared with a value worked by hand. The code was read only where a result was wrong, to find the line. The golden tests were not re-run (the workspace build had not finished when this report was written; see A1).
- Probe: `review/a/work/probe-calc` (its own crate, path dependency on the copy's `cruncha-eval`; nothing added to the copy). Case files and outputs: `review/a/work/calc/` (`c1.txt` … `c11.txt`, `findings.txt`, `findings.out`).
- One command re-runs every finding below, from `review/a/work/probe-calc`:

  ```sh
  CARGO_TARGET_DIR=../target-a4 cargo run --bin calc -- ../calc/findings.txt
  ```

  It prints each statement and its result. `TEX=1` adds the typeset line, `NAMES=1` the names defined and read. The expected value is in the comment above each group.
- Whether a defect is also in Hurmet was not checked (no Hurmet source on this machine). None of them is listed in `docs/design/03-hurmet-differences.md`.
- Counts: 8 critical, 3 high, 6 medium, 5 low.

| Finding | Severity | One line |
| --- | --- | --- |
| EVAL-1 | critical | `min`, `max`, `sum`, `mean`, `hypot` of two vectors return wrong numbers |
| EVAL-2 | critical | `round`, `ceil`, `floor`, `roundn` round the SI value, not the value in its unit |
| EVAL-3 | critical | `-2^2` is 4, while `-a^2` is −a² |
| EVAL-4 | critical | `2h` is two hours even when the document defines `h` |
| EVAL-5 | critical | `12 500 × 2` is 12,000: digits separated by a space multiply |
| EVAL-6 | critical | `lerp` ignores the units of all three arguments and returns a bare SI number |
| UNIT-1 | critical | `1/°C` and `1/°F` carry the temperature offset: 12e-6 1/°C is 273.150012 1/K |
| UNIT-2 | critical | `mmHg` is 133 Pa, `inHg` is 3378 Pa, and `barg` is not a gauge unit |
| EVAL-7 | high | Quoted units inside a matrix literal are dropped without an error |
| EVAL-8 | high | An unknown display unit is printed as a label after the SI number |
| EVAL-9 | high | `3 'm'^2` is 9 m² but is typeset as 3 m² |
| UNIT-3 | medium | 300 rpm shows as 31.4 Hz, 60 Hz as 573 rpm |
| EVAL-10 | medium | Sums, differences and multiples of absolute temperatures give a temperature |
| EVAL-11 | medium | `lerp` accepts x values that do not increase |
| EVAL-12 | medium | `atan2(x, y)` takes x first |
| EVAL-13 | medium | The reference test passes on a substring |
| EVAL-14 | medium | `1,5` and `1.234,5` become a table row, not an error |
| EVAL-15…17, UNIT-4, UNIT-5 | low | see below |

## Findings

### EVAL-1 (critical) `min`, `max`, `sum`, `mean` and `hypot` of two vectors return wrong numbers

- Where: `crates/cruncha-eval/src/eval.rs:1363-1395` (the reducer branch, `multivar_function(Arity::Reduce, …)`), `crates/cruncha-eval/src/eval.rs:1113-1135` (`hypot`), `crates/cruncha-eval/src/functions.rs:575-709` (`call`, `multivar_function`).
- What: with two vector arguments the reducers return neither the element-wise result nor the overall one. `min([1; 2; 3], [4; 0; 6])` is `[0; 0; 0]`, `max(…)` of the same is `[1; 2; 3]`, `sum([1; 2; 3], [4; 5; 6])` is `[1; 2; 3]`, `mean` of those is `[0.5; 1; 1.5]`, `hypot([3; 6], [4; 8])` is `[4; 8]`. A vector with a scalar is right (`min([1; 2; 3], 2)` is `[1; 2; 2]`), and one vector alone is right. The same happens with units (`min([1; 2; 3] 'm', [4; 0; 6] 'm')` is `[0; 0; 0] m`).
- Failure: an engineer takes the governing value of two load cases, `V = max(V_1, V_2)` with both as vectors along a beam, and gets `V_1` back whatever `V_2` holds. An envelope `min(M_a, M_b)` is all zeros. No error or warning is shown.
- Confidence: reproduced (`findings.txt` group EVAL-1; output: `e1a = … = [0; 0; 0]`, `e1b = … = [1; 2; 3]`, `e1c = … = [1; 2; 3]`, `e1d = … = [4; 8]`, `e1e = … = [0.5; 1; 1.5]`).
- Fix: in the reducer, when more than one argument is a vector or matrix, either apply the function element by element across the arguments (shapes must match, else an error), or refuse with "give one vector, or scalars". The owner chooses; element-wise matches `min(v, 2)` today.
- Test: in `crates/cruncha-eval/tests/functions.rs`: `max([1; 2; 3], [4; 0; 6])` is `[4; 2; 6]`, `min` is `[1; 0; 3]`, `sum` is `[5; 7; 9]`, `hypot([3; 6], [4; 8])` is `[5; 10]`, and mismatched lengths are an error.

### EVAL-2 (critical) `round`, `ceil`, `floor` and `roundn` round the SI value, not the value in its unit

- Where: `crates/cruncha-eval/src/functions.rs:268-269` (`ceil`, `floor`), `:316` (`round`), and the `roundn` path; `functions.rs:40` and `:52` only pass the dimensions through.
- What: a quantity is held in SI base units, and these functions round that number. `ceil(2.1 'ft')` is the ceiling of 0.64008 m: 1 m, shown as 3.28 ft. `round(250 'cm')` is 3 m (300 cm). `round(5.3 'in')` is 0. `roundn(2.54 'cm', "f0")` is 0 in. `floor(250 'cm')` is 200 cm. The function reference says of `roundn` "Keeps the unit", and its examples use metres only, where the two readings agree.
- Failure: `n = ceil(L / s)` is right (a plain number), but `s_use = floor(s_max)` with `s_max = 7.3 in` gives 0 in, and `t = ceil(t_req)` with `t_req = 9.2 mm` gives 1,000 mm. With lengths near a metre the result is plausible and wrong: `round(1.4 'yd')` is 1 m = 1.09 yd.
- Confidence: reproduced (`findings.txt` group EVAL-2: `e2a = … = 3.28083989501312 ft`, `e2b = … = 300 cm`, `e2c = … = 0 in`, `e2d = … = 0 in`, `e2e = … = 200 cm`).
- Fix: round in the unit the operand carries: divide by the unit's factor (and subtract its gauge), round, convert back. A value with no single unit (a product of variables) has only its SI form; refuse it there with "round a quantity in a stated unit: `round(x / 1 'in') × 1 'in'`", or take the unit as a second argument. The owner chooses.
- Test: `ceil(2.1 'ft') = ?? ft` is 3 ft; `round(250 'cm') = ?? cm` is 250 cm; `round(5.3 'in') = ?? in` is 5 in; `roundn(2.54 'cm', "f0") = ?? cm` is 3 cm.

### EVAL-3 (critical) `-2^2` is 4: a minus sign before a number literal binds tighter than the power

- Where: `crates/cruncha-lang/src/lexer.rs:1256-1264` (after an operator or at the start, `-` followed by digits is lexed as one negative number token).
- What: `-2^2` is 4, `2 × -3^2` is 18, `10^-2^2` is 10,000, `-2.5^2` is 6.25. But `-a^2` with a = 2 is −4, `0 - 2^2` is −4, `-π^2` is −9.87, and `−2^2` typed with U+2212 is −4. The typeset line shows `-2^{2} = 4`, which reads as −2² = 4.
- Failure: `y = c × -0.5^2` or `k = e^-2^2` with literal numbers gives the opposite sign or a different magnitude from the same formula written with names, and the typeset form looks like ordinary mathematics.
- Confidence: reproduced (`findings.txt` group EVAL-3: `n3a = -2^2 = 4`, `n3b = 2 × -3^2 = 18`, `n3c = -a^2 = -4`, `n3d = 0 - 2^2 = -4`, `n3e = 10^-2^2 = 10,000`).
- Fix: lex `-` as the unary operator when the number is followed by `^` (or always, and fold the sign into the literal in the parser only when no power follows), so a literal and a name behave alike. If the owner wants Hurmet's reading kept, the typeset form must show `(-2)^2`.
- Test: `-2^2 = ?` is −4, `2 × -3^2 = ?` is −18, `10^-2^2 = ?` is 0.0001, `(-2)^2 = ?` is 4, and `x = -5 m` still assigns −5 m.

### EVAL-4 (critical) A number directly followed by a name is a quantity in that unit, even when the document defines the name

- Where: `crates/cruncha-lang/src/lexer.rs` (number followed by letters without a space becomes a number and a unit token; the typeset line shows the letters upright); not checked against the document's names anywhere.
- What: `2h` is 2 hours, `2a` is 2 years (63,113,852 s), `2d` is 2 days, `2m` is 2 m, `2s`, `2g`, `2L`, `5N`, `2A`, `2min` likewise, and `2k` is 2 kip. A name that is not a unit is an error (`4t`: "Unrecognized unit name: t"), and with a space the name is the variable (`2 h` is 6 m when h = 3 m). The skill says units inside an expression are quoted, so an unquoted unit here is not expected by the user either.
- Failure: with `h = 3 m` and `d = 0.5 m`, `r = 2h/3d = ?` shows 0.0278 (two hours over three days) where the engineer wrote 2h/(3d) or (2h/3)·d. `3d/2d` is 1.5. When the units don't cancel the result has an odd unit (s, s⁻¹), which a reader may catch; when they cancel, nothing shows it but the upright letters.
- Confidence: reproduced (`findings.txt` group EVAL-4: `n4a = 2h/3d = 0.0277777777777778`, `n4b = 2h = 7,200 s`, `n4c = 2a = 63,113,851.9494 s`, `n4d = 2 h/(3 d) = 4`).
- Fix: in an expression, treat `2h` as `2 h` (implicit multiplication by the name), as the quoted-unit rule already implies; a literal assignment (`L = 3 m`, `x = 2m`) keeps its unit. At least add a lint when a number is followed by a unit name that the document also defines.
- Test: with `h = 3 m`, `2h = ?` is 6 m and `2h/3d = ?` with `d = 0.5 m` is not 0.0278; `x = 2m` (a literal) is still 2 m.

### EVAL-5 (critical) Digits separated by a space multiply: `12 500 × 2` is 12,000 and `3 000` is 0

- Where: `crates/cruncha-lang/src/parser.rs` (implicit multiplication between two number tokens); `crates/cruncha-lang/src/lexer.rs:1267-1272` (number token).
- What: `12 500 × 2 = ?` is 12 × 500 × 2 = 12,000. `3 000 = ?` is 0, `1 000 000 = ?` is 0, `1 234.5 = ?` is 234.5, `2 5 = ?` is 10. ADR-0034 added display styles that print results as `12 500` (`1 000 000,` and `1 000 000.`), so a user who types a number the way the document shows it gets a product. A literal assignment refuses (`F = 12 500 N`: "Unrecognized unit name: 500 N"), an expression does not.
- Failure: in a document set to `1 000 000,`, `P = 12 500 × 2 = ?` shows 12 000 (the typeset line shows `12 500 × 2` with a thin space, exactly as a number is shown). Nothing marks it.
- Confidence: reproduced (`findings.txt` group EVAL-5: `n5a = 12 500 × 2 = 12,000`, `n5b = 3 000 = 0`, `n5c = 1 234.5 = 234.5`).
- Fix: refuse implicit multiplication between two number literals ("write 12500, or 12 × 500"). The skill's rule ("write numbers with a dot and no thousands separators") then has an error behind it.
- Test: `12 500 × 2 = ?`, `3 000 = ?` and `1 234.5 = ?` are errors; `2 (3) = ?` is still 6 and `2 a` still multiplies.

### EVAL-6 (critical) `lerp` ignores the units of all three arguments and returns a bare SI number

- Where: `crates/cruncha-eval/src/functions.rs:550-573` (`let _ = unit_aware;`: "Hurmet compares `args[i].expos`, which operands do not have"), `crates/cruncha-eval/src/eval.rs:1482-1491`.
- What: with `xs = [0; 10; 20] 'm'` and `ys = [0; 100; 400] 'kN'`, `lerp(xs, ys, 15 'm')` is `250,000` with no unit (250 kN in newtons). `lerp(xs, ys, 15 's')` and `lerp(xs, ys, 15)` give the same: x is not checked against xs. `= ?? kN` then fails with "Calculated units are not compatible". With plain xs and `15 'm'` the unit of x is ignored (250).
- Failure: `F = lerp(d, P, 15 'mm') = ?` shows a number a thousand or a million times the tabulated one, with no unit; used further (`σ = F / A`) it gives a wrong unit or, in a ratio, a wrong number. An x in the wrong dimension is accepted.
- Confidence: reproduced (`findings.txt` group EVAL-6: `n6a = … = 250,000`, `n6b = … = 250,000`, `n6c = … = 250,000`, `n6d`: error).
- Fix: when unit-aware, require x and xs to have equal dimensions (both plain, or both quantities), and give the result the unit of ys (`Operand::new(value, ys.unit, …)`).
- Test: `lerp(xs, ys, 15 'm') = ?? kN` is 250 kN; `lerp(xs, ys, 1500 'cm') = ?? kN` is 250 kN; `lerp(xs, ys, 15 's')` and `lerp(xs, ys, 15)` are errors.

### UNIT-1 (critical) `1/°C` and `1/°F` carry the temperature offset

- Where: `crates/cruncha-units/src/units.rs:408-416` (the reciprocal form added by ADR-0025 parses the inner unit and inverts its factor and exponents, but keeps its `gauge`).
- What: `α = 12e-6 1/°C` is (12e-6 + 273.15) per kelvin: `α = ?? 1/K` shows 273.150012. `6.5e-6 1/°F` is 827.4 1/K. The same coefficient written `°C^-1`, `µm/(m·°C)` or `1/Δ°C` is right, and compound units (`W/(m·°C)`, `Btu/(lb·°F)`, `°C/W`) are right.
- Failure: thermal expansion written the textbook way: `δ = α × 10 'm' × 50 'Δ°C' = ?? mm` shows 136,575,006 mm where the answer is 6 mm. Here the size gives it away; in a longer chain (a ratio, a check against a large allowable) it need not.
- Confidence: reproduced (`findings.txt` group UNIT-1: `u1a = α = 273.150012 1/K`, `u1b = β = 827.4060117 1/K`, `u1c = … = 136,575,006 mm`).
- Fix: in the `1/` branch set `u.gauge = Rational::zero()` (an offset belongs only to a bare temperature or gauge unit). The same line fixes `1/psig`.
- Test: in `crates/cruncha-units/src/units.rs` tests: `unit_from_name("1/°C")` has gauge 0 and factor 1; in `cruncha-eval`: `12e-6 '1/°C' × 10 'm' × 50 'Δ°C' = ?? mm` is 6 mm.

### UNIT-2 (critical) `mmHg` is 133 Pa, `inHg` is 3378 Pa, and `barg` is not a gauge unit

- Where: `crates/cruncha-units/src/table.rs:387` (`mmHg`, 133), `:307` (`inHg`, 3378), `:164` (`barg`, gauge 0); the generator's `CORRECTIONS` in `crates/cruncha-units/tools/gen_table.py`.
- What: 1 mmHg is 133.322387415 Pa and 1 inHg is 3386.389 Pa; the table's values are 0.24 % and 0.25 % low. `psig` is a gauge unit (offset 14.6959 psi, so `0 'psig' = ?? psi` is 14.6959), but `barg` has no offset: `2 'barg' = ?? bar` is 2, not 3.01325.
- Failure: a vacuum or barometric pressure converted from mmHg or inHg is a quarter of a percent low, with fifteen digits shown. A pressure given in barg and used as absolute (gas density, saturation temperature) is one atmosphere low, while the same calc in psig is right.
- Confidence: reproduced (`findings.txt` group UNIT-2: `u2a = … = 133 Pa`, `u2b = … = 3,378 Pa`, `u2c = … = 2 bar`, `u2d = … = 14.6959 psi`).
- Fix: add to `CORRECTIONS`: mmHg 133.322387415, inHg 3386.389, barg gauge 1.01325; regenerate `table.rs`. Consider 14.695949 for psig (the present 14.6959 makes 0 psig 101.3247 kPa).
- Test: `1 'mmHg' = ?? Pa` is 133.322387415; `1 'inHg' = ?? Pa` is 3,386.389; `2 'barg' = ?? bar` is 3.01325; a catalog test that every unit whose name ends in `g` after a pressure unit has an offset.

### EVAL-7 (high) Quoted units inside a matrix literal are dropped without an error

- Where: the matrix-literal path in `crates/cruncha-eval/src/eval.rs` (the check behind `error.rs:122` "Matrix elements cannot contain a unit" fires for variables, not for quoted literals).
- What: `[1 'm'; 2 'ft']` is `[1; 0.6096]`: plain numbers, the second converted to metres. `[1 'm'; 2 'm']` is `[1; 2]`. With variables (`[L_1; L_2]`) the engine refuses.
- Failure: a vector written with units comes out without them and, with mixed units, with numbers the user did not write. A reader sees no unit, so it is visible, but nothing says why.
- Confidence: reproduced (`findings.txt` group EVAL-7).
- Fix: refuse as for variables, or (better for users) build a quantity vector when every element has the same dimension.
- Test: `[1 'm'; 2 'ft'] = ?? m` is `[1; 0.6096] m`, or the "cannot contain a unit" error; never a plain vector.

### EVAL-8 (high) An unknown display unit is printed as a label after the SI number

- Where: the display-unit handling in `crates/cruncha-eval/src/compile.rs` / `result.rs` (an unrecognised name after the selector is kept as text).
- What: `ν = 1 'mm²/s' = ?? cSt` shows `0.000001 cSt m²·s⁻¹` (the right value is 1 cSt; the unit's name is `centistoke`). `p = 2 'MPa' = ?? kNm` shows `2,000,000 kNm kg·m⁻¹·s⁻²`. `x = 5 'm' = ?? foo` shows `5 foo m`. An unknown unit on a quoted literal is an error ("Unrecognized unit name: atm"); after the selector it is not.
- Failure: a typo or an unknown abbreviation in the display unit gives the SI number with the wanted unit's name right after it.
- Confidence: reproduced (`findings.txt` group EVAL-8).
- Fix: an unrecognised display unit is an error, as it is for a literal.
- Test: `1 'mm²/s' = ?? cSt` reports "Unrecognized unit name: cSt"; `= ?? centistoke` shows 1.

### EVAL-9 (high) `3 'm'^2` is 9 m² but is typeset as 3 m²

- Where: `crates/cruncha-lang/src/parser.rs` (TeX for a quoted unit followed by `^`).
- What: a power after a quoted unit applies to the whole quantity: `3 'm'^2 × 2` is 18 m², `10 'm'/2 's'^2` is 2.5 m/s², `100 'mm'^2` is 100 cm². The typeset line shows `3 m^2 × 2 = 18 m²` and `10 m / 2 s² = 2.5 m·s⁻²`, which read as 6 m² and 5 m/s².
- Failure: the printed formula and its result disagree for anyone reading it as mathematics; a checker cannot tell which was meant.
- Confidence: reproduced (`findings.txt` group EVAL-9; `TEX=1` shows `3 \; {\text{m}}^{2}`).
- Fix: typeset the base in parentheses, `(3 m)^2`, or refuse a power directly after a quoted unit with the message already used for the opposite case ("write `(3 'm')^2` or `3 'm²'`").
- Test: a golden TeX test: `3 'm'^2` renders with parentheses (or is an error).

### UNIT-3 (medium) 300 rpm shows as 31.4 Hz, and 60 Hz as 573 rpm

- Where: `crates/cruncha-units/src/table.rs:77` (`Hz`, 1 s⁻¹), `:447` (`rev`, 2π), `:450` (`rpm`, 2π/60 s⁻¹).
- What: rpm is an angular rate and Hz a plain rate, so converting between them is off by 2π. The calc-authoring skill warns about it; the app shows nothing.
- Failure: `f = 300 'rpm' = ?? Hz` shows 31.4159 Hz (5 Hz expected); `n = 60 'Hz' = ?? rpm` shows 573 rpm (3600 expected).
- Confidence: reproduced (`findings.txt` group UNIT-3).
- Fix: a lint when a result in an angular rate is displayed in Hz or the reverse; or make Hz ↔ rpm/rev conversions an error with the advice the skill gives.
- Test: `300 'rpm' = ?? Hz` carries a warning (or is refused).

### EVAL-10 (medium) Sums, differences and multiples of absolute temperatures give a temperature

- Where: unit conversion of `°C`, `°F` results in `crates/cruncha-eval/src/result.rs`.
- What: `30 '°C' - 10 '°C' = ?? °C` is −253.15 °C; `20 '°C' + 30 '°C' = ?? °C` is 323.15 °C; `2 × 20 '°C' = ?? °C` is 313.15 °C; `T_b - T_a = ?? °F` with 100 °F and 70 °F is −429.67 °F (30 Δ°F with `?? Δ°F`). The skill says not to add absolute temperatures; the engine accepts it.
- Failure: a temperature rise shown in °C is 273.15 too low; nothing marks it.
- Confidence: reproduced (`findings.txt` group EVAL-10).
- Fix: a difference of two offset-unit quantities displayed in an offset unit is an error or a lint ("show a difference in Δ°C"); adding two is an error.
- Test: `30 '°C' - 10 '°C' = ?? °C` is refused or warned; `= ?? Δ°C` is 20.

### EVAL-11 (medium) `lerp` accepts x values that do not increase

- Where: `crates/cruncha-eval/src/functions.rs:560-570`.
- What: the reference says "xs must increase"; `lerp([0; 20; 10], [0; 100; 400], 15)` returns 75 from the first bracket that contains x.
- Failure: a table typed out of order interpolates on the wrong segment without a message.
- Confidence: reproduced (`n6e` in `findings.txt`).
- Fix: check monotonic xs once, error otherwise.
- Test: that call is an error.

### EVAL-12 (medium) `atan2(x, y)` takes x first

- Where: `crates/cruncha-eval/reference/functions.json` (`atan2`), `crates/cruncha-eval/src/functions.rs` (binary `atan2`).
- What: `atan2(1, 0)` is 0 and `atan2(0, 1)` is π/2: the arguments are (x, y), as the reference says. C, Python and MATLAB take (y, x); Excel's `ATAN2` takes (x, y). The reference example `atan2(1 'm', 1 'm')` cannot show the order.
- Failure: a formula carried over from Python or MATLAB gives the complementary angle.
- Confidence: reproduced (`c9.txt`: `t1 = atan2(1, 0) = 0`, `t2 = atan2(0, 1) = 1.5707963267949`).
- Fix: keep the order (it is documented) but make the reference example asymmetric (`atan2(1, 0) = 0`) and say "x first, unlike most programming languages".
- Test: the reference example itself.

### EVAL-13 (medium) The function reference test passes on a substring

- Where: `crates/cruncha-eval/tests/reference.rs:38` (`got.contains(want)`).
- What: an example passes when the expected text occurs anywhere in the result. `dataframe(a, b)` expects "6" and `matrix2table(…)` expects "4"; a result of 16, 0.6 or 46 would pass. `findmax` expects "9".
- Failure: a wrong built-in can keep a green reference test.
- Confidence: read only.
- Fix: compare the whole result text (trimmed), and give the frame examples their full expected output.
- Test: the test itself, after the change, with a deliberately wrong expected value failing.

### EVAL-14 (medium) `1,5` and `1.234,5` become a table row, not an error

- Where: `crates/cruncha-lang/src/parser.rs` (a top-level comma).
- What: `z = 1,5 = ?` shows a one-row table of 1 and 5, also when the document's style is `1.000.000,` and results are shown with decimal commas. `1.234 = ?` in that style is 1,234 (one and a bit), as the skill says.
- Failure: a user of a comma-decimal document who types what the document shows gets a table or a number a thousand times smaller. Visible, but not explained.
- Confidence: reproduced (`c7.txt`, `c8.txt` with the second argument `"1.000.000,"`).
- Fix: an error for a bare comma between numbers outside brackets, saying to use a dot.
- Test: `z = 1,5 = ?` is an error naming the decimal point.

### EVAL-15 (low) `h15` shows small numbers with fourteen trailing zeros

- Where: `crates/cruncha-eval/src/format.rs:95-110`.
- What: `c = 1e-7 = ?` shows `1.00000000000000e-7`.
- Confidence: reproduced (`c3.txt`).
- Fix: trim trailing zeros of the mantissa in the `h` format.
- Test: `1e-7 = ?` shows `1e-7`.

### EVAL-16 (low) Error messages name Hurmet

- Where: `crates/cruncha-eval/src/error.rs` ("Hurmet does not understand the expression").
- What: the user sees another product's name; the same text is given for an x outside `lerp`'s table.
- Confidence: reproduced (`c4.txt`, `c9.txt`).
- Fix: reword; give `lerp` its own "x is outside the table" message.
- Test: a message test.

### EVAL-17 (low) `dataframe(a, b)` of unnamed vectors prints "undefined" headings; `log(a, b)` is undocumented

- Where: `crates/cruncha-eval/src/dataframe.rs` (`from_vectors`); `functions.rs` (`log` with two arguments).
- What: `dataframe([1; 2; 3], [4; 5; 6])` has headings `undefined`. `log(8, 2)` is 1/3 (the first argument is the base); the reference lists only `log(x)`.
- Confidence: reproduced (`c9.txt`, `c7.txt`).
- Fix: number the columns; document or refuse the two-argument `log`.
- Test: a `functions.rs` case each.

### UNIT-4 (low) `atm`, `cP`, `cSt`, `St`, `nmi`, `ozf`, `kcf`, `arcmin` and `dB` are not unit names

- Where: `crates/cruncha-units/src/table.rs`.
- What: each is "Unrecognized unit name" on a literal (and falls into EVAL-8 as a display unit). `atmosphere` and `centistoke` exist by their full names.
- Confidence: reproduced (`c1b.txt`, `c2q.txt`).
- Fix: add the abbreviations in `CRUNCHA_UNITS`.
- Test: the catalog test reads each.

### UNIT-5 (low) `1 gon` is 0.899999999999999°

- Where: `crates/cruncha-units/src/table.rs` (gon and degree factors given to 15 digits).
- Confidence: reproduced (`c2q.txt`).
- Fix: give the degree and gon factors as exact fractions of π at more digits, or round displayed conversions at 14 digits.
- Test: `1 'gon' = ?? °` is 0.9.

## What held

- Unit conversions: 60 of 62 common conversions agree with the defined values to all digits shown (lbf, kip, psi, ksi, hp, Btu, gal, mph, slug, ton, long ton, acre, kWh, cal, ft·lbf, psf, plf, klf, ksf, mil, tonf, oz, bbl, therm, knot, kgf, mi, yd³, MPa·√m to ksi·√in, W/(m·K) and W/(m²·K) to their US forms, Btu/(lb·°F), survey foot, and compound forms). The two that don't are UNIT-2.
- Dimension checks refuse: adding a force and a length, adding a plain number to a quantity, `sin`, `exp`, `log` of a quantity, a quantity as an exponent, `max`, `atan2`, `mod` and `hypot` of different dimensions, a comparison of different dimensions or of a quantity with a plain number (also in a piecewise condition and in a chain), a display unit of another dimension, lb shown as N and lbf as lb.
- Currencies without rates are refused, on a literal and in an expression.
- Temperatures: °C, °F, °R and K convert correctly as single values; `Δ°C`, `Δ°F` work; compound units with °C or °F have no offset (except UNIT-1's reciprocal form).
- Exact arithmetic: `0.1 + 0.2` is 0.3 and equals 0.3; `1e16 + 1 - 1e16` is 1; `2^100` is exact; `3 × (1/3)` is 1.
- Display (ADR-0034): `f2` rounds halves away from zero on the exact value (1.005 → 1.01, 2.675 → 2.68, −1.005 → −1.01), keeps full precision for later calcs (0.67 × 3 shows 2.00), shows −0.004 as 0.00 without a sign, and applies inside vectors, matrices and converted quantities; `f0`, `r3`, `e3` and `h3` behave as documented; a `format = "f1"` statement changes later calcs only.
- `@test`: a quantity against a quantity in other units is compared correctly (also °C against °F and K); a vector comparison passes only when every element does; `and`, `or` and chains work; an error, an undefined name, a non-boolean (`@test 5`) and a string give no check (`Outcome::check` is `None`), never a pass.
- Matrices: determinant, inverse, cross product, transpose, norm with units, element access, `mean`, sample `stddev`, `median`, single-vector reducers with units.
- Division by zero and `0/0` are errors; `sqrt(-4)` is complex and shown as such.

## Not reached

- The golden suites (`cargo test -p cruncha-lang -p cruncha-units -p cruncha-eval`) were not re-run by this reviewer.
- User functions beyond one call, `for` and `while` loops, modules (`module.rs`), dates, strings, maps and tuples.
- Data frames beyond one literal and one column read (`dataframe.rs`, 1,215 lines), including number display inside a frame with a units row and frames passed to Python (`exchange.rs`).
- Complex arithmetic beyond roots of negatives; `complex.rs`.
- Separator styles other than `1,000,000.` and `1.000.000,`; the Indian and Swiss styles.
- `Rational` overflow and the "round each step" advice in the skill; performance of long loops.
- Whether each defect is Hurmet's or the port's.
- Most of the 113 reference entries: only the ones listed in `c9.txt` and `c10.txt` were checked against their documented behaviour.
