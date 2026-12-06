---
name: cruncha-templates
description: How to find, insert and write Cruncha calculation templates and snippets (ADR-0014). Covers the templates and propose_template tools (search the built-in and user libraries, read a template, insert it as a proposal with inputs bound to the document's values and clashing names renamed) and the .cruncha.md format (TOML front matter with inputs, outputs, references and worked-example tests, then Markdown prose and fenced calc, Python and Rust cells). Also table templates (ADR-0027): standard size tables of screws, nuts, washers, bolt grades, disc springs and pipe, one row inserted as named values. And the materials libraries (ADR-0051): the materials tool, and inserting a material's values and curves with propose_template. Use it when the user asks for a standard calculation ("add a bolt check", "is there a template for pipe friction"), or asks you to draft a snippet or template, or needs material properties ("what is E for 6061-T6", "add 316L's conductivity").
---

# Templates and snippets

A **template** is a reviewed, tested calculation: a bolt check to AISC 360, a pipe friction factor, a beam's reactions and diagrams. A **snippet** is the user's own reusable group of cells. Both are `.cruncha.md` files in one of two libraries:
- **built-in**: bundled with Cruncha, read-only;
- **user**: the user's own folder, which may be shared with a team.

Prefer a template to writing the same calculation from scratch. It carries its references and worked examples, which have already been checked.

## Finding and reading templates

| Tool | Purpose |
| --- | --- |
| `templates(query?)` | Search both libraries. Every word must match a word in the title, summary, tags, category, id, or input and output names. Omit `query` to list them all. |
| `templates(id)` | Read one template: its validation, the outcome of its worked examples, and the whole file |
| `propose_template(id, bindings?, rename?, suffix?, after?, message, row?, columns?, constants?, material_items?, document?)` | Insert a template into the document as one proposal; a table template needs `row`, a set of constants needs `constants`, a material (`material:<id>`) takes `material_items` |
| `materials(query?)`, `materials(id)` | Search the materials libraries, or read one material: what it can insert, the calc name of each, its basis and source |

Before you propose a template, read it with `templates(id)`. Check four things:
- what it assumes (the prose);
- its inputs and outputs;
- its references;
- that its worked examples pass.

A failing or skipped example is something to tell the engineer about.

## Inserting: `propose_template`

The insert is a **proposal** (see `cruncha-core`). Nothing changes until the engineer accepts it, and the accept is one version. Its message is `Insert template <title> <version>: <your message>`.

- **Inputs** are the template's `_` placeholders (`d_b = 0.75 in_`). Unless you bind them, they arrive as placeholders for the engineer to fill in. `check` lists unfilled ones as `PLACEHOLDER`.
- **`bindings`**: use a value the document already has. Map input → the document's name: `{"V_u": "V"}`, or `{"L": "L"}` when the name is the same. The input's definition cell is left out, and the template's cells read the document's name instead.
  - Bind only when the document's value really is that quantity (same meaning, same units dimension).
  - Mention every binding in your message.
  - The document must define the name.
  - The input must be defined in a cell of its own.
- **`rename`**: for any other name the document already defines, map old → new (`{"ϕ": "ϕ2"}`).
  - The rename applies to definitions and uses, in calc, Python and Rust cells.
  - Every rename is re-scanned and checked; a rename that can't be done safely is refused.
- **`suffix`**: one addition to every name the template defines, for a second copy in the same document. `"bolt2"` makes `S_y` into `S_(y,bolt2)`, `d_(k,max)` into `d_(k,max,bolt2)` and `Sy` into `Sy_bolt2`; names a Python or Rust cell uses become `S_y_bolt2`. Bound inputs and names in `rename` are left to those. Use it instead of listing every rename.
- **Clashes are refused, never merged.** If the template defines a name the document already has, the call fails. The error lists the names, a free name for each (`"M": "M2"`), and which ones are inputs you could bind. Call again with `rename` or `bindings`.
- **`after`**: the cell to insert after. Omit it for the start of the document. The template's cells keep their order.
- **Its figure comes first.** A template with a figure (`templates` lists the names it labels as `figure`) is inserted with the figure before its cells, as an image captioned with the template's title, unless the engineer turned "Insert the figure" off. Its labels follow your `bindings`, `rename` and `suffix`, so it names what the document defines. A table's figure is inserted once per document.
- **Code cells arrive not run.** Python and Rust cells in the template run only when the engineer presses Run in a trusted document. Their results are pending until then, so say so.

Example: "add a bolt check for the shear we already have":
1. `templates(query: "bolt shear")`.
2. `templates(id: "structural.bolts.shearTension")`.
3. `read_doc`, to find the shear `V` and the cell to insert after.
4. `propose_template(id: "structural.bolts.shearTension", bindings: {"V_u": "V"}, after: "<cell>", message: "Bolt check for the connection shear V; d_b, n_s, F_nv, F_nt and T_u left for you to fill in")`.
5. If that's refused because the document already defines `ϕ`, call again with `rename: {"ϕ": "ϕ2"}`.

## Constants (CODATA)

**A physical constant is not a built-in name.** Only `π`, `e`, `j`, `true`, `false` and `ℏ` are. A calc that reads `c`, `G`, `R` or `k_B` without the document defining it is an error ("not found"), so insert the constant first. It arrives as an ordinary calc, with its value and source in the document (ADR-0043).

- **The set:** `constants.codata2022`, the CODATA 2022 recommended values as NIST publishes them (353 constants). `templates(id: "constants.codata2022")` shows the file: `[constants]` has the `edition`, `notes` and `rows`. Each row has the `name` as NIST prints it, `var` (the calc name it inserts as), `value`, `uncertainty` (a standard uncertainty, or `exact`), `unit`, and `common` for the ones engineers reach for first.
- **Inserting:** `propose_template(id: "constants.codata2022", constants: ["standard acceleration of gravity", "k_B"], after?, message)`. Name a constant as the set names it or by its `var`. Each arrives as one calc, in the order asked for:
  - `g_n = 9.80665 m/s²`, described "Standard acceleration of gravity · CODATA 2022 · exact";
  - `G = 6.67430e-11 m³/(kg·s²)`, described "Newtonian constant of gravitation · CODATA 2022 · standard uncertainty 0.00015e-11".
- **Names to know:** `c`, `G`, `h`, `hbar` (the reduced Planck constant as a calc), `q_e` (the elementary charge; `e` is Euler's number), `k_B`, `N_A`, `R`, `F`, `σ_SB` (Stefan–Boltzmann; `σ` is left for stress), `g_n`, `p_atm`, `ε_0`, `μ_0`, `m_e`, `m_p`, `m_n`, `m_u`, `α`, `a_0`, `R_inf`.
- **Clashes:** these are the letters engineering documents use for dimensions and properties (`c`, `h`, `G`, `R`, `F`). If the document defines one already, the proposal is refused and names it: call again with `rename: {"c": "c_0"}`. Read the document first, and never rename the document's own name.
- **Exact values printed short:** an exact constant that isn't a finite decimal (`R`, `σ_SB`, `hbar`) is given to about 10 digits, and its description says "exact, shown to 10 digits".
- **Don't type a constant from memory.** Insert it, and quote the description when you use the value. A value already in the document stays as inserted when a later CODATA edition arrives.
- Not in the set: two rows of NIST's table whose units contain the speed of light (the natural unit of momentum in MeV/c, and G over ℏc).

## Materials

The materials libraries (ADR-0051) hold engineering materials: values (`E`, `ν`, `ρ`, `S_y`, `S_u`, `k`, `c_p`, `α`, …), curves against temperature or cycles (`E_T`, `S_yT`, `k_T`, an S-N curve `S_a`), fits and facts (weld fillers, notes), each with its basis and source. The built-in library has generic materials (typical values, for early estimates) and public-domain US government data (NIST, NUREG, NASA, military handbooks). A library marked **on this computer** was built or added by the engineer; its sources may be licensed, so cite them as given and don't copy its data anywhere but the document.

- **Finding:** `materials(query: "6061")` lists matches as `<library>/<material>` ids with their counts of values and curves; omit `query` for the types and groups. `materials(id: "builtin/generic-steel-carbon-generic")` reads one: every item with the calc name it inserts as (`E`, `E_T(T)`), its value or range, basis and source.
- **Suggest, then ask.** When a calculation needs material data, say which material and values fit (with their sources and basis: a typical value is not a design minimum) and ask the engineer before proposing. **Propose at once only when the engineer asked you to insert it.** Either way the insert is a proposal they accept or reject.
- **Inserting:** `propose_template(id: "material:builtin/generic-steel-carbon-generic", material_items: ["E", "ν", "ρ"], after?, message)`. Name items by the calc names `materials` gives (`E_T` or `E_T(T)` for a curve). Each value arrives as a calc described "Young's modulus, <material> · <basis> · <source>"; a curve as a function of its points, `E_T(T) = lerp([…] '°C', […] 'GPa', T)`, then its chart `plot_ET = plot(E_T(T), T, …)`, so `E_T(250 '°C')` reads it anywhere in its range. G is added as `E / (2 × (1 + ν))` when E and ν are inserted and the record has no G. Omit `material_items` only when the engineer asked for the whole record (an appendix: a heading, the sources, every value and curve).
- **Stress–strain model** (ADR-0053): a metal's item `stress–strain` (`material_items: ["stress–strain"]`) inserts its E, S_y and S_u, its class's row of ASME VIII-2 Table 3-D.1 (`materials.tables.asme3dClasses`), the **Annex 3-D** true stress–strain curve (`materials.asme3d.curve`: `ε_3D(σ, …)`, the true ultimate `σ_(t,u)`, `@test m_2 > 0` and `@test T_d ≤ T_lim`, charts, a post-yield table for an FE material), and the **Ramberg–Osgood** curve fitted beside it through the engineering ultimate point (`n = n_RO`). The Annex 3-D curve is the code's model, valid only within its class's limits; Ramberg–Osgood is a fit to it, not the code's curve; say which you quote. A class inferred from the material's type and group says so in its description. A name the record already has (its `α`, `K`) makes the template's own one take a suffix (`α_RO`, `K_3D`). An `elastic` or `linear-to-fracture` model inserts a line saying so. A material with E, S_y and S_u against temperature (curves `E_T`, `S_yT`, `S_uT`) inserts the model at a temperature: `T_d` (20 °C, or the nearest temperature its curves all cover), then `E = E_T(T_d)`, `S_y = S_yT(T_d)`, `S_u = S_uT(T_d)`, so the curves follow T_d; with the room values in the same insert, the ones at temperature are `E_3D`, `S_(y,3D)`, `S_(u,3D)`. Otherwise E, S_y and S_u are room-temperature values.
- **Clashes:** a name the document already defines is refused, as for any template: call again with `rename` or `suffix` (a second material: `suffix: "Al"`).

## Table templates (standard parts)

Some templates are **tables**: a standard's size table, such as hex cap screws (ASME B18.2.1), ISO hex nuts, plain washers, bolt grades (SAE J429, ASTM, ISO 898-1), disc springs (EN 16983) or pipe (ASME B36.10M, B36.19), or a shape database: AISC (W, HSS, angles…), EN (IPE, HE, UB…), SFIA cold-formed studs and tracks, and Aluminum Design Manual shapes, or ASCE 7-10's coefficients (importance factors, snow Ce and Ct, site coefficients Fa and Fv, seismic systems' R, Ω0 and Cd, Cu). The ASCE 7 tables' columns have the loads templates' input names (`F_a`, `C_e`, `R`), so insert the row and bind the template's input to it; where ASCE interpolates (Fa, Fv, Cu), each tabulated point is a row, and you interpolate between two of them. The listing marks them `table:`. Their ids start `mechanical.tables.` or `structural.tables.`; search with words like `nut`, `washer`, `pipe`, `socket head`, `W shape`, `IPE`. The user finds them in the app's Tables tab (⌘⇧L).

- **Reading one:** `templates(id)` shows the file. `[table]` has the `part`, the `source` (standard, table and page), `notes`, `rows` (the designation first, then a value per column, `""` where the standard gives none) and `[[table.columns]]`. Each column has its `symbol`, `name`, `limit` (max, min, ref), `unit` and `var`, the calc name it inserts as (`F_max`, `d_(k,max)`, `n_UNC`).
- **Inserting a row:** `propose_template(id, row: "M8", columns?: ["s_max", "m_max"], …)`.
  - `row` is the designation exactly as the first value of the row gives it: `"1/2"`, `"M8"`, `"2 × 0.154 in (40 / STD)"`, `"Grade 5, 1/4-1"`, `"W14X22"`, `"IPE 200"`.
  - `columns` keeps only those `var`s. Omit it for every column. Insert only the values the calculation needs.
  - What arrives:
    1. a prose line naming the part, size and source;
    2. one calc per column the row has a value for (`s_max = 13 mm`), with the column's name as its description;
    3. the template's own cells, if any. A pipe table adds the inside diameter, areas, I, J, section moduli and radius of gyration.
  - The proposal's message is `Insert template <title> <version>: <row>` followed by yours.
- **Values are the standard's, as printed,** except the EN I, H and channel shapes' radii of gyration (`i_y`, `i_z`), which the catalogue prints to one decimal and the table computes as √(I/A) from the row's own I and A (ADR-0032 TPL-1). Lengths are in the table's unit (inches or millimetres; EN section properties in cm, cm², cm⁴), stresses in ksi or MPa, percentages with `%`. An AISC shape's `W` is its nominal weight in lbf/ft; an EN section's `G` is its mass in kg/m. Threads per inch (`n_UNC`) are plain numbers. Quote the row and the source line when you use a value.
- **Clashes:** the column names are short (`d`, `P`, `F`), so a second part often clashes with the first. Give a `suffix` (`"nut"`), or rename as for any template (`rename: {"d": "d_nut"}`).
- A bolt grade's strengths (`S_p`, `S_y`, `S_(ut,min)`) are minimums from its specification. Say which grade and size range you picked.

You can't save templates or snippets to a library, edit them, or delete them: that is the user's action, in the Templates tab (⌘⇧T). If the user wants a new snippet, propose its cells into the document. Then tell them to select those cells and choose "Save selection as snippet…". If they want the file itself, give them its text to import.

## The file format

A shortened, LRFD-only version of the built-in bolt template (the real one, `structural.bolts.shearTension` 1.1.0, also does ASD and has more cases). It is complete: `crates/cruncha-templates/tests/skill_example.rs` validates it and runs its cases.

````markdown
+++
cruncha-template = 2                      # 2: it has a [figure]; 1 without one
id = "example.bolts.shearTensionLrfd"     # dotted, stable: documents' provenance points to it
version = "1.0.0"                         # major.minor.patch
title = "Bolt shear and tension, AISC 360 (LRFD)"
summary = "Design shear and tension strength of one bolt, and tension reduced by shear."
category = ["Structural engineering", "Connections"]
tags = ["bolt", "AISC 360", "LRFD"]
license = "GPL-3.0-or-later"
inputs = ["d_b", "n_s", "F_nv", "F_nt", "V_u", "T_u"]
outputs = ["A_b", "ϕR_nv", "ϕR_nt", "f_rv", "F_nt′", "ϕR_ntc"]

[[references]]
work = "ANSI/AISC 360-22 Specification for Structural Steel Buildings"
edition = "2022"
locator = "Sec. J3.7, Eq. J3-1; J3.8, Eqs. J3-2, J3-3a; Table J3.2"

[[tests]]
name = "3/4 in. Group 120, threads included (N)"
source = "AISC Manual 15th Tables 7-1 and 7-2, 3/4 in. Group A: ϕr_n 17.9 kips single shear N, 29.8 kips tension"
basis = "table"
inputs = { d_b = "0.75 in", F_nv = "54 ksi", F_nt = "90 ksi" }
expect = { "ϕR_nv" = "17.9 kips", "ϕR_nt" = "29.8 kips" }
tolerance = "0.3%"
checks = "pass"

[[tests]]
name = "Combined tension and shear at f_rv = 20 ksi"
source = "By hand: A_b = π × 0.75²/4 = 0.44179 in²; F′nt = 1.3 × 90 − 90 / (0.75 × 54) × 20 = 72.556 ksi; ϕR_ntc = 0.75 × 72.556 × 0.44179 = 24.04 kips"
inputs = { V_u = "8.83573 kips" }
expect = { A_b = "0.44179 in²", f_rv = "20 ksi", "F_nt′" = "72.556 ksi", "ϕR_ntc" = "24.04 kips" }
tolerance = "0.05%"
checks = "pass"

[figure]
width = 120
shapes = [
  { box = [[20, 20], [100, 38]] },
  { box = [[20, 38], [100, 56]] },
  { box = [[52, 12], [68, 62]], accent = true },
  { line = [[60, 6], [60, 68]], dashed = true },
  { dimension = [[52, 62], [68, 62]], label = "d_b", offset = -6 },
  { arrow = [[108, 26], [108, 8]], label = "T_u" },
  { arrow = [[8, 47], [8, 29]], label = "V_u" },
  { note = [36, 29], text = "plate" },
]
+++

## Bolt shear and tension

Prose is ordinary Markdown: one paragraph, heading, list or quote per cell.

```calc {description="Nominal bolt diameter"}
d_b = 0.75 in_
```

```calc {description="Shear planes through the bolt"}
n_s = 1_
```

```calc {description="Nominal shear stress, AISC 360 Table J3.2"}
F_nv = 54 ksi_
```

```calc {description="Nominal tensile stress, AISC 360 Table J3.2"}
F_nt = 90 ksi_
```

```calc {description="Required shear on the bolt (factored)"}
V_u = 5 kips_
```

```calc {description="Required tension on the bolt (factored)"}
T_u = 10 kips_
```

```calc {description="Resistance factor (J3.7, J3.8)"}
ϕ = 0.75
```

```calc {description="Nominal unthreaded body area"}
A_b = π × d_b^2 / 4 = ?? in²
```

```calc
> Design shear strength, Eq. J3-1
ϕR_nv = ϕ × F_nv × A_b × n_s = ?? kips
> Design tensile strength, Eq. J3-1
ϕR_nt = ϕ × F_nt × A_b = ?? kips
```

```calc
> Required shear stress
f_rv = V_u / (A_b × n_s) = ?? ksi
> Tensile stress reduced for shear, Eq. J3-3a
F_nt′ = min(1.3 × F_nt - F_nt / (ϕ × F_nv) × f_rv, F_nt) = ?? ksi
> Design tensile strength with shear, Eq. J3-2
ϕR_ntc = ϕ × F_nt′ × A_b = ?? kips
```

```calc
@test V_u ≤ ϕR_nv
```

```calc
@test T_u ≤ ϕR_ntc
```
````

A Python or Rust cell is a `python` or `rust` fence, with the same optional description: ```` ```python {description="Darcy friction factor (Colebrook)"} ````.

### Front matter (the manifest)

- **Required:** `cruncha-template = 1`, `id`, `version` and `title`. A snippet needs nothing more.
- **Optional:** `summary`, `category` (a path), `tags`, `from` (where it was converted from, e.g. `lacewing:structural.bolts`), and `license`.
- **For templates:** `inputs`, `outputs`, `no_independent_case` (only where no worked example can be independent), `[[references]]` and `[[tests]]`.
- **For table templates:** a `[table]` with `unit`, `row_label`, `part`, `source`, `notes`, `rows`, `[[table.columns]]` and `[table.row_notes]` (see Table templates above). It has no `inputs` or `[[tests]]`; validation checks every row instead. The built-in ones are generated (`scripts/gen-table-templates.py`), so don't edit them by hand.
- **A figure** (ADR-0049): `[figure]`, a labelled sketch of what each name is, shown in the Templates tab before inserting and inserted first, as an image. A file with one is `cruncha-template = 2`. It is `width` (the height is 100; y runs down) and `shapes`, each a table with one kind:
  - `box = [[x0, y0], [x1, y1]]`, `disc = [x, y]` with `radius` (and `inner` for a ring), `poly = [[x, y], …]` (`open` for a polyline, `hole = [[x, y], …]` for a hollow section), `line = [a, b]` (`dashed` for an axis);
  - `dimension = [a, b]` (arrowheads at both ends, `offset` to the left of a→b), `note = [x, y]`, `marker = [x, y]` (a dot where a value is taken), `arrow = [tail, head]` (a load), `arc = [x, y]` with `radius`, `from` and `to` in degrees counterclockwise from the right (`head` for an arrowhead: a moment or an angle), `ground = [a, b]` (a hatched support, `side` below, above, left or right);
  - `label = "τ_all"` names a variable, checked against `inputs` and `outputs` (a table's column symbols and names) and drawn as a calc draws it; `text = "…"` is plain words. Options: `fill = false`, `accent`, `dashed`.
  
  Draw it from its parts, not traced from a book's figure. `cargo run -p cruncha-templates --example figure -- --out <dir> <file>` draws it to PNG, once per label highlighted, to check by eye.
- **Images** (ADR-0031): an image in the prose is `![caption](cruncha-asset:<sha256>){…}`, and its bytes are in the file, last in the front matter, as `[[asset]]` tables with `sha256`, `mime` and base64 `data` (at most 10 MB in all). Validation checks every image has one, intact, and none is unused. The app writes these when a snippet is saved from cells with images; inserting the template puts the images in the document. An agent can't insert a template whose prose has images (`propose_template` refuses it): ask the engineer to insert it from the Templates tab. A template's **figure** is different: it is drawn by Cruncha and inserted with the template.
- **Unknown keys are errors.**
- Write a manifest name as a calc reads it: `λ_1` is `λ₁`. Quote keys that aren't plain ASCII: `"ϕR_nv" = "…"`.

### Cells

- **Prose** is Markdown between the fences.
- **Calc, Python, Rust and TeX cells** are fences whose info string names the kind (`calc`, `python`, `rust`, `tex`).
- **The one attribute** is `{description="…"}`, a calc's one-line description. Escape `"` and `\` inside it as `\"` and `\\`. If the description has a backtick, use a `~~~` fence.
- **One calc fence is one calc,** with these exceptions:
  - a data frame literal or a `function … end` stays together in one fence;
  - a **group** is the steps to one answer, with each step's description on a `>` line before it.
- **An input** is a calc whose value ends in `_` (`h = 4 in_`). The value is the default, so make it sensible: it is what the template evaluates with until the user types theirs.
- **An output** is a name the template defines and promises. Show key results with `= ?? unit`, so the report prints them with units and an echo.
- **A check** is an `@test` calc (`@test V_u ≤ ϕR_nv`).
- Calc syntax is in `cruncha-calc-authoring`; Python and Rust cells are in `cruncha-code-cells`.

### Worked examples (`[[tests]]`)

Each case has the following keys:

| Key | What it holds |
| --- | --- |
| `name` | The case's name |
| `source` | Where the numbers come from: a work, edition and example, or "By hand: …" with the arithmetic |
| `basis` | How the expected values were found without the template's own formula: `"published"` (a worked example or problem in a cited work), `"table"` (a tabulated or charted value), `"closed-form"` (a limiting case with a known exact answer) or `"other-method"` (a hand calculation by a different method, shown in `source`). Leave it out for a hand check of the template's own formula. |
| `inputs` | Values that replace the placeholders, as calc literals (`"0.75 in"`). Inputs left out keep their defaults. |
| `expect` | Outputs, as calc literals. They are compared in SI within `tolerance`: `"0.5%"`, or a relative number such as `"1e-9"` (the default). A vector or matrix is compared element by element (`"[1; 2; 3] kN"`), text exactly (`"\"D\""`). |
| `checks` | `"pass"` (every `@test` holds) or `"fail"` (at least one doesn't) |
| `figures` | How many figures the code cells must show |

Cruncha runs every case with its own engine. Calcs always run. Python cells run where the Python environment exists.

A converted or published template carries at least one case whose expected values come from outside its own formula (a `basis`), as well as hand checks. A hand check that only works the template's formula again can't catch a formula copied wrongly. Where no such case can exist (a definition, or a method no published example works), the front matter says why in `no_independent_case = "…"`. Every name in `outputs` is expected by at least one case. The built-in library's test enforces both.

### Sources and copyright

- **Facts go in:** formulas, worked-example numbers, and citations (work, edition, clause, table or example).
- **Never copy** the text, figures or tables of a copyrighted standard or book. Describe what the clause does in your own words, and cite it.
- **Lookup tables** (materials, bolt grades, section properties) need their own provenance. The built-in table templates (ADR-0027) are generated from Lacewing Lab's tables, which were read from licensed copies, each with its table and page; the owner decided to include them. Don't type in other tables from a standard: if a table can't be shown to be free to redistribute, leave it out and say where to look the values up.

## Rules

- **The engine computes:** quote a template's results from `run` or the proposal's "if accepted" results, never from the file's test values.
- **Say what you did:** in the proposal's message and your reply, give the template's id and version, each binding and rename, and the inputs left as placeholders.
- **Don't change a template's equations while inserting it.** If it doesn't fit, say why, and propose ordinary cells with `propose_edit` instead.
