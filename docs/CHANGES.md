# What's changed in Cruncha

Newest first. Each entry says what you will notice and what, if anything, to do about your documents.

## Google Antigravity in the Agent panel (December 2026)

- **Google Antigravity** is now in the Agent panel's agent menu and in Settings → Agents, beside Claude Code, Codex, Gemini CLI and Qwen Code. It runs the Antigravity CLI (`agy acp`), so install it from antigravity.google and sign in once by running `agy` in a terminal. It runs on your Google login only. Like the other agents that are programs on your computer, it can read your files without asking. Its actions outside the document are refused unless you allow them in Settings → Agents.

## Typing symbols (December 2026)

- **Type `\alpha` then Tab for α**, as in Julia and Jupyter: in a calc, its description and prose. `\degC` gives °C, `\ohm` Ω, `\micro` µ, `\^2` ², `\_1` ₁, `\le` ≤, `\cdot` ·. After `\` and a letter a list of matches appears: ↑/↓ to choose, Tab or Enter to take one, Esc to close it. `\α` then Tab gives its name. Tab still moves to the description when no name is before the cursor, and a space never converts anything.
- **A Symbols tab** in the reference panel lists Greek letters, unit symbols, operators, superscripts and subscripts and arrows, each with its shortcut; click one to type it where your cursor is. Symbols you've used stay at the top. Some (±, ≈, ∞, arrows) are for text: calcs don't read them, and the list says so.
- **Units in plain letters:** `'20 degC'`, `'68 degF'`, `'5 um'` and `'4.7 kohm'` work, and show as 20 °C, 68 °F, 5 µm and 4.7 kΩ. `deg` is still the angle.
- Names using Greek's other letter forms (ɛ, ϑ, ϖ, ϱ) now work in calcs; before, a calc could define one but not read it.

## Materials (December 2026)

- **A Materials tab** (⌘⇧M, or Materials in the toolbar) lists materials by type and group, searchable by name, group or specification. Open one to see its values, curves, fits and other data, each with its source.
- **Tick what your calc sheet needs and Insert:** each value goes in as a calc described by its basis and source (`E = 205 GPa`); a curve goes in as a function you can read at any temperature or cycle count, `E_T(250 '°C')`, followed by its chart, which you can probe like any chart. **Insert the whole record** adds a heading, the sources, every value and every curve with its chart: an appendix for your report.
- Cruncha comes with generic materials (steel, aluminium, copper, concrete, glass, nylon and more: typical values for early estimates) and data from public-domain US government sources (NIST cryogenic properties, NUREG strain-life fits, NASA and military handbooks). A library built on your own computer (such as one from Lacewing Lab, `scripts/gen-materials.py`) shows as "on this computer"; **Add library…** adds another.
- **A metal's stress–strain curve:** a material's page has a **Stress–strain** item. It inserts the ASME VIII-2 Annex 3-D true stress–strain curve from the material's E, yield and ultimate strengths and its class (as Lacewing Lab draws it), with the engineering curve, a post-yield table for an FE material and checks that the model applies, and the Ramberg–Osgood curve fitted beside it through the ultimate point. A material with E, yield and ultimate against temperature inserts the curve at a temperature `T_d`: change it and both curves follow. The templates are in the Templates tab too: **ASME VIII-2 Annex 3-D stress–strain curve**, and the class table in Tables.
- **Add library… reads exports from Lacewing Lab and Puzzle** as well as Cruncha libraries: a Lacewing Lab (or Cicada) `.cicada-materials.json` file brings each material's density, modulus and strengths; a Puzzle materials export brings its properties, temperature tables (as curves you can read and chart), strain-life constants and its families' values.
- **Agents can search the materials and suggest values**, with their sources, and ask before inserting; asked to insert, they propose it at once for you to accept.
- `lerp` can read a table on log scales: `lerp(N_s, S_s, N, "log")` for an S-N curve.

## Charts (December 2026)

- **A calc can draw a chart:** `moment = plot(M(x, w, L), x, 0 'm', L) = ?? kN·m, m` draws the moment along the beam below the calc, and the chart prints in your report. Several series go in a column, `[V(x, …); M(x, …)]`; `curve(ε(σ, …), σ)` plots strain against stress; `points(ε_test, σ_test)` adds test data. Options in quotes: `"log x, log y, from zero, markers"`. A step in a curve (shear at a point load) is drawn as a step.
- **Point at a chart to read it; click to pin exact values.** A pinned point shows each series' value there as the engine works it out, not read off the drawing. **Tangent** and **Secant** draw those lines and give their slopes (on a stress–strain curve, the tangent and secant moduli). **Keep** inserts the value or slope as a calc after the chart, tied to your inputs.
- **Drag across a chart to select a range:** zoom to it, **Export range** (a `samples(…)` calc: the values there as a table that follows your inputs), or **Export values** (the numbers as fixed vectors, for an FE material table or to send someone).
- A `samples(…)` table sits on the line under its calc, its columns named after their functions and in the units you stated (MPa, not Pa). A chart spans the page's width under its calc, and a calc that draws or tabulates doesn't repeat its call with the values filled in.

- **Numbers can show a number of significant digits:** Settings → New documents → Numbers (the app's, for documents that don't choose) and Document settings → Numbers (this document's, which wins) now offer Precision as Automatic, 0–8 decimal places, or 2–10 significant digits (4 digits: 1235, 0.003250), so a table of small strains and large stresses reads well in one setting. A `format = "r4"` calc does the same from where it stands.

## Template figures (December 2026)

- **Templates and tables show a figure of what each name is.** Open a template in the Templates tab (or a table in the Tables tab) and a labelled sketch is above its inputs and outputs: point at a name to see it marked in the figure, or at a label to see which name it is. 352 of the 377 built-in templates have one: Lacewing Lab's sketches, and new drawings of the steel, aluminium and cold-formed shapes, screws, nuts, washers, bolted joints, welds, beams, columns, frames, wind and snow, springs, pressure vessels, seals, stress and cracks, strain gauges, fits, bearings, shafts, gears, brakes, vibrations, GD&T and fluids. The rest (coefficient tables, statistics, property fits) have nothing to draw.
- **Inserting puts the figure first**, as an image captioned with the template's title, so it prints in your report. Its labels follow any names you change on insert (a suffix such as `bolt1`, or a rename). A table's figure goes in once per document. Untick **Insert the figure** to leave it out; Cruncha remembers the choice.
- A template file with a figure says `cruncha-template = 2`, and older versions of Cruncha won't open it; files without one are unchanged.

## Differential equations (December 2026)

- **`ode(…)` solves an ordinary differential equation:** `T = ode(-k × (T - T_a), t, T, 0 's', 90 '°C', 600 's')` solves Newton cooling from 90 °C over 10 minutes, and `T(300 's') = ?? °C` reads the temperature at 5 minutes. Systems take vectors, each element in its own unit: `x, v = ode([v; -k / m × x], t, [x; v], 0 's', [0.1 'm'; 0 'm/s'], 5 's')` for a spring and mass. A value read from a solution is shown to the digits its accuracy supports.
- Stiff equations (fast and slow behaviour together) aren't handled yet: the solver stops and says the equation may be stiff.
- **`heat(…)` solves the 1-D heat equation** (transient conduction or diffusion along a bar): `T = heat(α, x, 0 'm', L, t, 600 's', 20 '°C', fixed(80 '°C'), insulated())`, then `T(x, t)` reads the temperature anywhere along the bar at any time solved. Each end is `fixed(…)`, `insulated()`, `flux(q, k)` or `convection(h, T∞, k)`, with k the bar's conductivity. The answer's accuracy is estimated by solving again on a finer grid, and values are shown to the digits it supports. 
- **`wave(…)` solves the 1-D wave equation** (a vibrating string, an axial bar, pressure surge in a pipe): `u = wave(c, x, 0 'm', L, t, 0.02 's', u_0, v_0, fixed(0 'm'), free())`, from a start displacement and velocity, each end `fixed(…)` or `free()`. 
- **`poisson(…)` solves Laplace's and Poisson's equations on a rectangle** (steady 2-D conduction, seepage, the torsion stress function): `T = poisson(0, x, 0 'm', 1 'm', y, 0 'm', 1 'm', fixed(0 '°C'), fixed(0 '°C'), fixed(0 '°C'), fixed(100 '°C'))`, then `T(x, y)`. Edges take the same conditions as `heat`. Disks and annuli come later.

## Integrals and derivatives (December 2026)

- **`integral(expression, x, from, to)`** gives a definite integral and **`derivative(expression, x, at)`** a derivative at a point, computed numerically. For example `M = integral(w × x, x, 0 'm', L) = ?? kN·m`. They're in the ƒx Functions palette under Calculus, and the calc shows them as ∫ and d/dx.
- The second argument names the variable. It's the call's own: you don't define it, and if your document also has an `x`, that one isn't used inside the expression.
- **Units work as in the mathematics:** an integral has the expression's unit times the variable's, a derivative the expression's unit over the variable's. The two limits must be the same kind of quantity, and a temperature in °C or °F can't be a limit (use K or Δ°C).
- **Accuracy is shown:** a result is shown to the digits its error estimate supports, so a computed 1.99999999988 shows as 2. If a result can't reach its tolerance (a step function has no derivative, for instance), it's kept with a warning on the cell. You can give a tighter or looser tolerance as an extra last argument.
- Integrals and derivatives can be nested. Infinite limits and symbolic results (a formula rather than a number) aren't available yet.
- **Formulas from SymPy:** `symbolic(…)` gives a formula instead of a number: `V(x, w) = symbolic(derivative(M(x, w), x))` defines V as M's derivative, and `A = symbolic(integral(b × y, y, 0 'm', h)) = ?? m³` works out the integral as b·h²/2 before putting your values in. Also simplify, expand, factor, limit, series, substitute and solve. It needs Python set up the first time; the answer is then saved with the document, so it shows anywhere, also where Python isn't set up and in reports. Each answer is checked numerically, with a warning if the check disagrees.
- **Functions on one line:** `f(x) = 3 × x^2` defines a function, the same as a `function … end` block. A function still sees only its own parameters, so write `f(x, w) = w × x` rather than reading a document value `w` inside it. A name with a subscript in parentheses, such as `S_(u,r) = 106 kpsi`, reads as before.
- **Sums:** the index of a `∑` no longer counts as something the calc reads, so a document value named `i` doesn't make every sum over `i` recalculate when it changes. **Sums now keep units:** `∑_(i=1)^3 w × i` with `w` in kN/m is 12 kN/m (it used to be a bare 12, without its unit, so a result that relied on that changes). Terms must share a unit, and temperatures in °C or °F can't be summed.

## Find, replace and rename (December 2026)

- **Find (⌘F)** looks at everything written in the document: text, calcs, descriptions, Python and Rust cells, image captions. The bar says how many matches there are and where ("9 in text, 5 in calcs, 2 in code"). ⌘G and ⇧⌘G (or Enter and ⇧Enter) go to the next and previous one. A match inside a calc is quoted in the bar, and Esc closes the bar with the cursor at the match (a calc opens there).
- **Replace (⌥⌘F, or Ctrl+H on Windows and Linux)** changes words: text, descriptions and captions. It never changes a calc or code from the document, so it can't change a result by accident; the bar says what it left alone. **All** replaces every match in one step, which you can undo and which is one entry in History.
- **Inside a code cell or an open calc,** find and replace work on that cell only, with a button to widen the search to the document.
- **Rename a variable in Variables** (the Rename button on its row, or F2): every definition and use changes together, in calcs, Python and Rust, or nothing does. The new name is checked as a template's names are: a name already in use is refused and a free one offered. Code cells that used the name wait for Run again. Afterwards Cruncha offers to review the old name where it appears in text.
- A rename to a name ending in a number (`g_0`) now works; it used to be refused.
- **Regular expressions:** the `.*` button in the find bar searches by pattern. `Fig\. (\d+)` finds "Fig. 3" and "Fig. 12"; with `Figure $1` in Replace they become "Figure 3" and "Figure 12", and the bar shows what the current match becomes before you replace it. `$0` is the whole match and `$$` a dollar sign. `^` and `$` are the start and end of a line, and a match never runs from one block into the next. A pattern that doesn't read says why. Patterns can't freeze the window, however they are written; in exchange, look-ahead, look-behind and back-references aren't available. Replace reaches the same places as without a pattern.

## A formatting bar (December 2026)

- **A Format row in the toolbar** for those who don't type Markdown: a style menu (Text, Heading 1 to 6), bold, italic, subscript, superscript, code, link, bulleted and numbered lists, quote and a horizontal rule. A button lights up when the text at the cursor has that format, and the row greys out in calcs and code cells.
- **Links:** select text and press the link button to give it a web or email address; put the cursor in a link and press it to change or remove the link. `example.com` becomes `https://example.com`.
- Subscript and superscript are new to reach: there was no way to type them before.
- The toolbar's buttons are now a grid of equal sizes in labelled rows: Insert, Reference, Format.
- Markdown typing and the shortcuts work as before; each button's tooltip says what to type instead.

## Physical constants (December 2026)

- **A Constants tab** in the reference panel (the **Constants** button, or ⌘⇧K): the CODATA 2022 values of the physical constants, as NIST publishes them (353 of them). Search by name, symbol or unit, tick the ones you need and choose Insert.
- **A constant is inserted as a calc,** for example `G = 6.67430e-11 m³/(kg·s²)`, described by its name, "CODATA 2022" and its standard uncertainty (or "exact"). The value is in your document: it prints in the report and doesn't change when a later edition is published.
- **No new built-in names.** `c`, `h`, `G` or `R` still mean nothing until your document defines them, so a forgotten definition stays an error. If your document already uses a name, the insert asks for another.
- The elementary charge is inserted as `q_e` and the reduced Planck constant as `hbar`, because `e` is Euler's number and `ℏ` is built in. The Stefan–Boltzmann constant is `σ_SB`.
- **Unit values changed:** `eV` is now the SI's exact 1.602176634 × 10⁻¹⁹ J (it was a 1998 value, different in the 7th digit), and `Da`/`amu` the 2022 value (different in the 9th digit). The mole now counts the SI's exact 6.02214076 × 10²³ (it was a 2006 value, different in the 7th digit), which shows where a result goes between moles and single particles, such as `kg/mol` shown per `unit`. A result that used one of them changes by that much. New unit: `hartree`.
- Agents insert constants the same way (`propose_template` with `constants`).
- **History → Archive…** is now always shown. It used to be hidden until the document had a snapshot; now it is greyed out and says why (archiving moves out the saves before a snapshot).

## The design-review fixes (November 2026)

A review of the whole app found places where Cruncha could give a wrong number, lose an edit or run code you hadn't seen. These changes fix them. Some of them change how a calc is read, so **existing documents may need one command** (below).

### How calcs are read

- **Write every multiplication.** Two things side by side no longer multiply: write `w × L^2 / 8`, not `w L^2 / 8`, and `2 × h`, not `2h`. A calc written the old way shows an error that says what to write, with the calc written out in full.
- **A function needs its parentheses:** `sin(x)`, never `sin x`. `√x` still works without them.
- **Existing documents:** open the document and choose **File → Make multiplication and function calls explicit**. It rewrites every calc in one step, keeping every value as it was, and you can undo it from the History tab. Calcs it can't decide on (such as `2h`, which might mean two hours or two times h) are left showing their error for you to fix.
- `-2^2` is now −4, as in mathematics (write `(-2)^2` for 4).
- Two numbers separated by a space (`12 500`), a mixed fraction (`3 1/2`) and a comma used as a decimal point (`1,5`) are errors instead of giving an unexpected number. Write `12500`, `3 + 1/2` and `1.5`. Numbers in calcs are always typed with a dot and no thousands separators, whatever separators your results are shown with.
- A power right after a quoted unit (`3 'm'^2`) is an error: write `(3 'm')^2` or `3 'm^2'`.

### Units

- **Temperatures:** two temperatures in °C or °F can no longer be added, or multiplied by a number, because the zero point would count twice. `(T_1 + T_2) / 2` now shows an error: use `mean(T_1, T_2)`. The difference of two temperatures is a temperature difference: show it in Δ°C, Δ°F or K. The same goes for gauge pressures (psig, barg).
- **rpm and Hz:** showing a speed given in rpm in Hz (or the reverse) is an error, because the conversion would be off by 2π. Write `n / 1 'rev'` to get cycles per second.
- **Rounding** happens in the unit you wrote: `round(5.3 'in')` is 5 in (it used to round the value in metres).
- `min`, `max`, `sum` and `mean` of two lists work element by element; interpolation (`lerp`) keeps its units.
- Corrected unit values: mmHg, inHg and the water columns, barg (now a gauge pressure), the dalton, the poundal and a few others. New: atm, torr, cP, cSt, St, nmi, ozf, arcmin, arcsec. If a calc used one of the corrected units, its result changes.

### Python and Rust cells

- **Stored code results run again once.** Results saved by an earlier version of Cruncha aren't reused as current: each code cell runs again once (after you approve its code, below) and is stored afresh.
- **Trust is now for the code, not the document.** The first time you open each trusted document after this update, Cruncha lists its code cells once and asks before running them. After that, a cell that changes outside your own editing (in a copy someone sent back, a restored version, an accepted AI proposal) waits for you to press Run, and is listed.
- **▶ Run code skips code you haven't approved** and lists it; press Run on a cell, or **Run them**, to approve it. A setting in Settings → Trusted documents brings back the old behaviour, with a warning.
- **■ Stop always stops.** A cell that ignores Stop is ended after 3 seconds; Restart, closing a document and quitting never wait for a running cell.
- Python cells no longer share one value: a cell that changes a list or array it read changes only its own copy.
- Code cells can't reach Cruncha's own settings, keys or environment, and runaway cells (memory, disk, output) are stopped with a message saying which limit they hit. On Linux, Python and Rust cells run confined by the kernel's Landlock and a system-call filter (Linux 5.13 or later with Landlock turned on); a computer without them runs no code cells and says why.

### Reports

- A version you have edited since its last snapshot prints as revision **Draft**, not as that snapshot.
- Reports use only Cruncha's own fonts (and the fonts your report style names), so the same version prints byte for byte the same on another computer with the same report settings. Thai and emoji are included; for Chinese, Japanese and Korean, Cruncha offers to download a font the first time a report needs it. A character no font has is reported when you export.
- A calc that couldn't be calculated prints as NOT CALCULATED with the reason, never as a pass.

### Templates

- **EN steel sections:** the radii of gyration (i_y, i_z) of the EN I, H and channel tables (IPE, IPN, HE, HD, HL, HP, UB, UC, UPE, UPN, PFC) are now calculated from each section's I and A. The catalogue printed them to one decimal, so some were noticeably off (IPE 80's i_z was 1.0 cm; it is 1.057 cm), a few on the unsafe side. Calcs that inserted one of these values keep the old value: insert the row again to get the new one.

### Agents

- Agents in the Agent panel that are programs on your computer (Claude Code, Codex, …) can no longer edit files, run commands or fetch web pages through the panel unless you allow it in Settings → Agents, and then they ask each time.
- An agent asks before reading a document other than its own.
