# ADR-0050: Charts from calcs: a chart is a calc's value, drawn by Cruncha, live in the editor, probed from the engine, its ranges exported as calcs

**Status:** Accepted
**Date:** 2026-12-05
**Deciders:** acmeanvil

## Context

The owner asked (2026-12-05) for charts of results next, calling them "a very important piece". Specifically:
- shear, moment and deflected-shape diagrams with the beam templates;
- Ramberg–Osgood stress–strain curves with tangent and secant moduli, engineering and true stress and strain, and a range exported to an array variable.

Charts must be **live, probeable, and give values back**.

### What Cruncha has

- **Python figures** (ADR-0017, ADR-0020): Plotly or Vega-Lite specs from a Python cell, drawn in a sandboxed frame on their own scheme.
  - They need Python, the code's approval and Run (ADR-0038), and units are the code's business.
  - A report prints the app's SVG rendering of them. That needs the app's window, and nothing tests it.
  - The frame can't hand a value back to the document.
- **Functions in calcs:**
  - one-line definitions (`V(x) = …`, ADR-0047);
  - piecewise values (`{ a if x < L / 2; b otherwise }`);
  - `integral` and `derivative` (ADR-0046);
  - sampled solutions from `ode`, `heat`, `wave` and `poisson` (ADR-0048), which ADR-0048 §5 left without a picture.
- **Template figures** (ADR-0049): Cruncha's own SVG renderer, with palettes, a closed element set and fonts the report bundles. The page shows them as `resvg` PNGs.
- **Reports are byte-identical** for the same version, Cruncha and preferences. They use only bundled fonts.
- **No values in the document come from outside the engine:** calc results are never stored, and code-cell results are stored and labelled.

### What Lacewing does

- **One chart widget** (`XYChart`): series that needn't share x values; optional log axes; y from zero; fixed limits for curves that run off; hover shows the nearest point of each series; a tap reports data coordinates (its grapher picks points that way).
- **Beams:** shear and moment drawn with both sides of each jump (`shearLeft` and `shearRight` at a point load), and deflection.
- **Ramberg–Osgood:**
  - an engineering, true or both toggle;
  - a tangent tool at a typed or tapped strain (closed form on the true curve);
  - exports of the whole curve (strain, stress, tangent modulus), the post-yield part, Ansys MISO and BISO, and a Workbench table.

### Forces

- **A chart that isn't the engine's numbers can't be checked.** A probe has to show what `V(2.5 m)` evaluates to, not an interpolation between pixels.
- **A curve with a jump must show the jump.** Shear at a point load, or a piecewise material model. A sampler that joins the two sides draws a slope that isn't there.
- **A value read off a chart must become a calc,** so it is versioned, reviewable and recomputed when the inputs change. A number pasted from a hover goes stale.
- **The report rule:** a printed chart must be the same bytes every time, so it can't depend on a webview.

## Decision

### 1. A chart is a calc whose value is a chart

`plot(…)` is a built-in that binds its own variable, as `integral` does (ADR-0046 §1). Its value is a new kind, a **chart**, shown below the calc in place of a number, and printed in reports.

```text
V(x) = { R_A if x < a; R_A - P otherwise }
M(x) = { R_A × x if x < a; R_A × x - P × (x - a) otherwise }
shear = plot(V(x), x, 0 'm', L) = ?? kN, m
moment = plot(M(x), x, 0 'm', L) = ?? kN·m, m
both = plot([curve(ε(σ), σ); curve(ε_t(σ), σ_t(σ))], σ, 0 'MPa', σ_max) = ?? MPa, %
tested = plot([curve(ε(σ), σ); points(ε_test, σ_test)], σ, 0 'MPa', σ_max) = ?? MPa, %
life = plot(N_f(σ_a), σ_a, 100 'MPa', 600 'MPa', "log x, log y")
```

- **Series:**
  - one expression, or several as a vector (shown by `[…]`);
  - one curve as y against its bound variable;
  - or a **parametric** curve: x and y both expressions of the bound variable, which Ramberg–Osgood needs (ε is a function of σ);
  - **data series** from vectors or a data frame's columns: test points as markers, which a curve is compared against.
- **Units:** the axes are in the units the calc states (`= ?? kN, m`: y then x), or else the units each expression was stated in. A series whose dimension differs from its axis is an error.
- **Labels:** a series is named by its expression's name (`V`, `σ_t`), and an axis by the bound variable and the calc's description.
- **Options, later named arguments of `plot`:** log axes, y from zero, fixed limits, markers only, and a second y-axis (only if the spike shows it is needed). The exact syntax is settled by a spike that goes to the owner, as ADR-0046's and ADR-0048's were.

### 2. The engine samples, finds the jumps, and keeps the functions

- **Deterministic adaptive sampling:** start from 64 even steps and bisect where the curve bends or jumps, to a tolerance of the plotted range.
- **A jump is located** by bisection to the engine's tolerance and kept as two points at one x (left and right). The line is never joined across it.
- **Never stored:** like every calc result, a chart is recomputed when its inputs change, from the same functions.
- **The function stays with it.** A chart value holds its series' expressions and scope, so a probe evaluates the expression itself at the point asked for (§4), not the samples.

### 3. Drawn by Cruncha, not by Plotly

- **Print:** one Rust renderer in `cruncha-eval` or a new small crate draws a chart as SVG.
  - Axes with nice ticks in the stated units, gridlines, series in the palette's colours (dashed for a second series in print), legend, jumps as vertical segments.
  - Only the bundled fonts; the same bytes every time.
  - The report places it as vector graphics.
- **Screen:** a Svelte component draws the same series with the browser's SVG DOM (no HTML strings) in the theme's colours. It adds:
  - a probe;
  - zoom and pan with a reset;
  - a range selection;
  - the series toggles (engineering, true, both).
- **Plotly stays for Python cells.** A Python cell can also return chart data to Cruncha's renderer through the `Plain` exchange (a later item).

### 4. Probe, slope and secant: values from the engine

- **Hover or click a point** to see x and each series' y at that x, in the chart's units. The page asks the backend, which evaluates the series' expressions at that x (`chart_probe`); for a data series, the nearest point.
- **Slope tool:** the tangent at the probe point, drawn as a line, with its slope in units. On a stress–strain curve that is the tangent modulus E_t. It comes from `derivative` (ADR-0046), or from the closed form a template gives as a series.
- **Secant tool:** the line from the origin (or a chosen point) to the probe point, with its slope: the secant modulus E_s.
- **Keep a probe as a calc:** a button inserts `σ_at = σ(0.004) = ?? MPa`, or the slope as `E_t = derivative(…) = ?? GPa`, after the chart. The value is then the engine's, versioned and live.

### 5. A range exported as an array variable

- **Select a range** on the chart (drag across x), then **Export range**. It inserts a calc built on a new built-in `samples(expr, x, a, b, n)`:
  - its value is a data frame with a column per variable, in units;
  - `n` is evenly spaced, or `samples(…, "adaptive")` takes the chart's own points;
  - live, it follows the inputs.
- **Or Export values:** the same numbers frozen as a literal vector or frame calc, for a fixed table: an FE material input, or a value to send someone.
- **Files:** CSV and the Ansys tables come from a template's Python cell reading the frame, or from a later Export… on the chart. The calc is the source either way.

### 6. The two first uses, as templates

- **Beams** (`structural.beams.*`): each template gains its reactions' functions, then shear `V(x)`, moment `M(x)` and deflection `y(x)`, written piecewise from the template's own closed forms. Three charts follow: shear, moment, deflected shape, with the jumps at point loads shown. The templates' worked examples check the functions at points against the existing results (`M(a)` = `M_max`, `y(x_m)` = `y_max`).
- **Ramberg–Osgood** (from Lacewing's `materials.rambergOsgood`), a new template:
  - **the model:** `ε(σ) = σ / E + 0.002 × (σ / σ_y)^n`;
  - **true values:** `σ_t = σ × (1 + ε)`, `ε_t = ln(1 + ε)`;
  - **moduli:** `E_t(σ)` (closed form) and `E_s(σ) = σ / ε(σ)`;
  - **charts:** engineering and true curves, and the moduli against stress; the slope and secant tools on the curve;
  - **an exported range:** the post-yield part as a frame, ready for an FE material table.

### 7. Agents and reports

- **Reports:** a chart prints as vector graphics with its calc's description as the caption and its units on the axes. A chart that can't be drawn (an error in a series) prints as NOT CALCULATED with the reason, as a calc does.
- **Agents:** `read_doc` and the mirror show a chart as text: its series, the ranges, and each series' extremes with where they occur. `run` evaluates a series at a point as any calc does. Agents propose `plot` and `samples` calcs like any other.

### 8. Stages

1. **The syntax spike** (to the owner); the chart value and `plot` with sampling and jumps; the Rust renderer; reports.
2. **The editor's chart:** probe, zoom, theme; then the slope and secant tools and Keep as calc.
3. **`samples`:** range selection, Export range and Export values.
4. **Beam templates:** V, M and y with their charts.
5. **The Ramberg–Osgood template**, and data series (test points).
6. **Later:** log axes and the other options; Python cells returning chart data; charts of `heat` and `poisson` fields (a line along a section first; contour maps are a later decision).

## Options Considered

### Option A: `plot(…)` calcs, drawn by Cruncha, probed from the engine (proposed)

| Dimension | Assessment |
| --- | --- |
| Complexity | Medium–high: a value kind, a sampler with jump finding, a Rust renderer, a Svelte chart, probe and export commands |
| Cost | No dependencies; the renderer follows ADR-0049's pattern |
| Scalability | New chart features are options on one value kind; every function the engine can evaluate can be plotted |
| Team familiarity | Bound variables (`integral`), sampled functions (ADR-0048), our own SVG renderer (ADR-0049) |

**Pros:**
- Units on the axes.
- Exact probes.
- Live, with no Python and no approval.
- Reports stay byte-identical.
- Values come back as calcs.
- Agents can read and propose charts.

**Cons:**
- A charting feature set to build and keep (ticks, legends, zoom).
- Not Plotly's breadth.

### Option B: A chart cell (a new cell kind with a form: series, axes, ranges)

**Pros:**
- Point-and-click for users who don't write calcs.
- The design doc lists a `plot` kind.

**Cons:**
- A new cell kind through the schema, prose, report and agents, as ADR-0049 avoided.
- Its series are calc expressions anyway.
- A form hides what a calc shows.

A later "Insert chart…" dialog can write the `plot` calc for those users.

### Option C: Generate Plotly specs from calcs, drawn in the existing frames

**Pros:**
- Rich interaction for free.
- The frame and its sanitizer exist.

**Cons:**
- The frame can't give a value back to the document without widening ADR-0020's message rules.
- Probes interpolate samples instead of asking the engine.
- Reports need the app's window: not byte-identical, and not tested.
- `scattergl` needs eval in the frame.

### Option D: Leave charts to Python cells (matplotlib, Plotly)

**Pros:** exists today.
**Cons:**
- Needs Python, approval and Run.
- Units are by hand.
- Nothing is live or probeable from the document.
- The owner asked for charts that are live, probeable and give values back.

## Trade-off Analysis

The three things the owner asked for (live, probeable, values back) all point to the engine owning the numbers.

- **Live** means recomputed from the calc's inputs without approval, which rules out Python (Option D).
- **Probeable** means the probe asks the expression, not the pixels or the samples, which Plotly's frame can't (Option C).
- **Values back** means the result becomes a calc, which only a chart that knows its functions can write.

Option A costs a renderer and an interactive component, but ADR-0049 already established the pattern: a Rust SVG renderer with palettes and bundled fonts for print, and a page that draws from data. The byte-identical report rule decides the print path on its own.

A chart cell (Option B) would put the same expressions behind a form; a calc keeps them visible and reviewable, and a dialog can write one later.

## Consequences

- **The language gains `plot` and `samples`,** and a chart value kind. Hurmet has neither; design 03 records the difference.
- **The editor gains a chart component** (probe, zoom, range); the report gains vector charts.
- **The beam templates grow** by their V, M and y functions and three charts each. Their figures (ADR-0049) and charts sit together: the figure says what the names are, the charts what the results do.
- **A Ramberg–Osgood template** opens Lacewing's Materials section to conversion.
- **Sampling costs evaluations** (a few hundred per series). ODE and PDE solutions are cheap to evaluate (dense output); a slow series needs the time limit calcs have.
- **ADR-0048 §5's need is met** for curves; field pictures (contours) remain a later decision.

## Action Items

1. [x] The owner decides:
   - Option A or another;
   - the syntax spike's form for `plot` (bound variable, parametric curves, several series, units, options) and `samples`;
   - whether Export values (frozen numbers) is offered beside the live `samples` calc;
   - the stage order in §8.

   *(Decided 2026-12-05: Option A; Export values offered beside the live `samples` calc; the stages as in §8, beams before Ramberg–Osgood. The syntax: `plot(y, x, a, b)` for y against its bound variable; a vector of series for several; `curve(x, y)` for a parametric series and `points(xs, ys)` for data; the axis units as the calc's display, `= ?? y-unit, x-unit`, either left out to take the stated units; options as one trailing text argument of comma-separated words (`"log x, log y"`, `"from zero"`, `"markers"`, `"y a to b"`), an unknown word an error that lists the known ones. `samples` takes the same series and range plus a count.)*
2. [x] Stage 1: the chart value, `plot` with adaptive sampling and jump finding, the Rust SVG renderer, reports; tests against closed forms (a known jump located to tolerance, the samples of a parabola), byte-identical output, `units_of_builtins.rs` rows. *(Done 2026-12-05: `cruncha-eval/src/chart.rs` (64 even steps, bisection to 0.2 % of the range where a curve bends, a jump narrowed to a billionth of the range and kept as its two sides; `curve` and `points` as tagged tuples; a column of series each in its own unit; one kind of unit per axis; the axes' units from `= ?? y, x`, else as stated, else SI; `%` as a unit of a plain axis; labels and sources from the calc's text); the value kind `V::Chart` / `Kind::Chart`; `Outcome::chart`; the new crate `cruncha-chart` (the display `Chart`, ticks, the report's SVG); reports place it after its calc as a captioned figure. The parser's quoting for Hurmet's `draw()` `plot` is removed (design 03). Functions stay pure (ADR-0047): a plotted function takes the document's values as arguments, and the series is named after it. Tests: `tests/charts.rs`, `cruncha-chart/tests/render.rs` (golden SVG), `report_tests.rs` `a_chart_prints_after_its_calc`.)*
3. [x] Stage 2: the editor's chart (theme, probe through `chart_probe`, zoom and pan, slope and secant tools, Keep as calc). *(Done 2026-12-05: `editor/chartView.ts`: the SVG DOM in the theme's colours, cruncha-chart's ticks; hover reads the samples (≈), a click pins the probe and asks the engine (`cruncha_eval::chart_probe`: a curve's variable found by bracketing and bisection, slopes by central differences, the slope unit y-unit per x-unit, or the y-unit for a plain x such as strain); Tangent and Secant draw their lines; Keep writes the value, `derivative(…)` or the secant as a calc after the chart; zoom to a selected range and Show all, from the samples. Pan: not built (zoom to a range covers it). Tests: `chartView.test.ts`, `tests/charts.rs` `a_probe_reads_the_engine_not_the_samples`, `kept_probes_evaluate_to_what_the_probe_showed`.)*
4. [x] Stage 3: `samples`, range selection, Export range and Export values. *(Done 2026-12-05: `samples(y, x, a, b, n) = ?? y, x` (2 to 10000 values; a frame with x, then each series, a curve's x and y, each in the unit asked for, else as stated); a drag selects a range: Export range inserts a `samples(…)` calc over the variable's range (a curve's ends found by the probe), Export values the chart's own points as literal vectors (a % axis written as fractions). A frame's columns are written as plain numbers in their units. After the owner's review: a column takes its own stated unit, else the variable's when it is the same kind (σ_t beside σ), else SI; a column is named after its function (`ε_t`, not `ε_t(ε(σ, …))`); the table goes on the line under its call, as Hurmet's `;` before `= ?` does; neither a `plot` nor a `samples` calc echoes its call with values. Tests: `tests/charts.rs` `samples_are_a_live_data_frame`, `exported_ranges_evaluate`; `chartView.test.ts`; the skill's examples.)*
5. [x] Stage 4: the beam templates' V, M and y functions and charts, checked against their existing results. *(Done 2026-12-05: the ten `structural.beams.*` templates (1.2.0) replace their Plotly cell with one-line V, M and y functions (Roark Table 8.1, piecewise at the load) and three charts each (`= ?? kN, m`, `kN·m, m`, `mm, m`; deflection downward as a positive magnitude); `M_peak` and `y_peak` from the functions where the peaks are, since a drawn line passes a moment kink within 0.2 %, not exactly (the probe and the functions are exact). Every worked example passes as before; no Python is needed.)*
6. [x] Stage 5: the Ramberg–Osgood template (engineering and true, E_t and E_s, the post-yield range as a frame), and data series. *(Done 2026-12-05: `materials.rambergOsgood.curve` from Lacewing's `materials.rambergOsgood`: ε(σ) with the 0.2 % offset, the true values, E_t in closed form and E_s, the fit of n from (σ_u, ε_u), charts of the engineering and true curves (`= ?? MPa, %`) and of the moduli, and the post-yield range as a live `samples(…)` frame for an FE material table; its figure from `scripts/figures/materials.py`; cases with closed-form bases (the 0.2 % point, n recovered by the fit). Data series: `points(…)`, tested in `tests/charts.rs`.)*
7. [x] Skills (`cruncha-calc-authoring`: `plot`, `samples`; `cruncha-core`: charts in `read_doc`), design 03, CHANGES, CLAUDE.md, docs/TODO.md. *(Done 2026-12-05; agents read a chart as its axes and each series' range and extremes, `agents.rs` `chart_summary`, tested in `report_tests.rs`. Later, in §8's last stage: log-axis and option refinements, Python cells returning chart data, lines through `heat` and `poisson` fields, and pan.)*
