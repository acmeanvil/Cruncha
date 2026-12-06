# ADR-0053: Material stress–strain models: an ASME VIII-2 Annex 3-D template, with Ramberg–Osgood fitted beside it

**Status:** Accepted (2026-12-05)
**Date:** 2026-12-05
**Deciders:** acmeanvil

## Context

ADR-0051 §4 says a material's stress–strain model "inserts the Ramberg–Osgood template (ADR-0050 stage 5) bound to this material's E, S_y and S_u". When that was built, it turned out Lacewing's model isn't Ramberg–Osgood, so item 7 left it open (`docs/TODO.md`).

**What Lacewing has** (`cicada_core/lib/profiles/material_details.dart`, `stress_strain.dart`):

- Each material has a **curve model**:
  - 548 of the 729 materials use **ASME BPVC Section VIII Division 2, Annex 3-D**, eqs. 3-D.1 to 3-D.14 (2023): a true stress–true strain curve from E, the yield strength, the ultimate strength and a **material class**;
  - 114 are **elastic only**;
  - 67 are **linear to fracture**.
- The **classes** are the seven rows of Table 3-D.1: ferritic steel, stainless steel and nickel-base alloys, duplex stainless, precipitation-hardening nickel alloys, aluminium, copper, titanium and zirconium.
  - Each row gives a coefficient and r₀ for m₂ = coefficient × (r₀ − R), with R = S_y/S_u.
  - Each also gives the proportional-limit strain ε_p and an upper temperature for the model.
- **Classes are assigned in two ways:** Lacewing's material workbook assigns them, and `CurveModel.infer` guesses one from a custom material's type, group and name.
- **The curve:**
  - It is the elastic strain plus two plastic terms blended by a tanh in stress (eqs. 3-D.3 to 3-D.13).
  - It counts the plastic terms only once they pass ε_p (eq. 3-D.2).
  - It ends at the true ultimate stress σ_(t,u) = S_u e^(m₂) (eq. 3-D.14). The code takes the material as perfectly plastic beyond that.
- **It is valid only when m₂ > 0**, that is when R < r₀. Otherwise Lacewing falls back to an elastic line.
- **Lacewing's Ramberg–Osgood** (`NominalCurve.rambergOsgood`) is fitted from E and the 0.2 % yield through the **true** ultimate point of that curve.
- **The curve is drawn at room temperature only.** Lacewing has E, S_y and S_u against temperature for many materials, but the model doesn't use them.

**What Cruncha has:**

- `materials.rambergOsgood.curve` (ADR-0050 stage 5) describes the **engineering** curve:
  - ε = σ/E + 0.002 (σ/σ_y)^n;
  - inputs E, σ_y, n and σ_max;
  - `n_fit` from one more engineering point (σ_u, ε_u);
  - true values derived from the engineering ones;
  - charts, and the post-yield range as a `samples(…)` table for an FE material model.
- **The materials format** (ADR-0051) has values, curves, fits and facts, but no stress–strain model.
- **The calc language reads everything Annex 3-D needs:** `tanh`, `exp`, `ln`, fractional powers, one-line functions and conditionals. A parametric `curve(ε(σ), σ)` draws ε against σ.

The owner chose this direction on 2026-12-05 (option (b)): Cruncha draws the same curve Lacewing does, with Ramberg–Osgood as a fit beside it, rather than only carrying a fitted n.

**Licensing.** The equations of Annex 3-D are a published method, cited by clause. Table 3-D.1's coefficients are a table from a copyrighted standard. The owner's rule (ADR-0027 and the reference library) is: cite, never copy, except for tables the owner has cleared, numbers only, each cited. Twenty-eight numbers from Table 3-D.1 are in question (seven classes, four columns), and the owner decides (§2).

### Forces

- **Faithful:** the curve a material inserts is the one Lacewing draws and reports for it, number for number.
- **Live:** the curve is calcs in the document, built from E, S_y and S_u, so it follows a change of material, grade or temperature, as every other template does.
- **Reviewable:** every step is a calc with its clause cited, and validity (m₂ > 0, the class's temperature limit) shows as a failing `@test`, never a silent fallback.
- **One meaning per template:** the Ramberg–Osgood template stays an engineering-curve template, and a fit into it is made in its own terms.
- **No restricted data in the repository** (ADR-0051's invariant), unless the owner clears it.

## Decision

### 1. A template: `materials.asme3d.curve`

A new built-in template, "ASME VIII-2 Annex 3-D stress–strain curve", converted from Lacewing's `Asme3DCurve` to the ADR-0014 format with a figure (ADR-0049).

- **Inputs:**
  - `E`, `S_y`, `S_u`: the values at the temperature of interest;
  - the class's `c_m2`, `r_0` and `ε_p`, and its temperature limit `T_lim`;
  - the temperature `T`, checked against `T_lim`.
- **Calcs, each citing its equation:**
  - `R = S_y / S_u`, `m_2 = c_m2 × (r_0 - R)`, `K`, `m_1`, `A_1`, `A_2`;
  - the true ultimate stress `σ_(t,u) = S_u × exp(m_2)`;
  - the true strain as a one-line function `ε_t3D(σ, …)`, with the tanh blend and the ε_p threshold of eq. 3-D.2;
  - the true ultimate strain `ε_(t,u) = ε_t3D(σ_(t,u), …)`;
  - the engineering curve from the true one (ε = e^(ε_t) − 1, σ = σ_t / (1 + ε)).
- **Checks:**
  - `@test m_2 > 0` ("R must be below the class's r₀; Annex 3-D doesn't apply");
  - `@test T ≤ T_lim`.
  - A failing check shows on the cell, and a report prints it. Nothing falls back silently to an elastic line.
- **Charts and tables:**
  - the true and engineering curves, `plot(curve(…), σ, 0 'MPa', σ_(t,u)) = ?? MPa, %`, both probe-able (ADR-0050), with tangent and secant moduli from `derivative` (ADR-0046) at the probe;
  - the post-yield true curve as a live `samples(…)` table for an FE multilinear hardening model, as the Ramberg–Osgood template has.
- **Worked examples (ADR-0014 `[[tests]]`)**, each independent of the template:
  - hand-worked values at made-up E, S_y and S_u for two classes, with the arithmetic shown in `source`;
  - Lacewing's `Asme3DCurve` numbers for the same inputs, cited as Lacewing's;
  - the m₂ ≤ 0 case failing its check.

### 2. The class table: one cleared table, or none in the repository

The seven classes' four numbers each are what make the template usable. Two ways, **for the owner to decide**:

- **A (recommended): a cleared table template**, `materials.tables.asme3dClasses` (ADR-0027 format).
  - Seven rows of numbers only, cited to "ASME BPVC VIII-2 (2023), Annex 3-D, Table 3-D.1".
  - Regenerated from Lacewing's `Asme3DClass` by `scripts/gen-table-templates.py`, the way ADR-0027's size tables are. The owner clears it as with those tables.
  - Inserting a class is inserting its row.
- **B: no class numbers in the repository.**
  - The template's class inputs are placeholders (`c_m2 = _`) for the engineer to fill in from their own copy of the code.
  - Lacewing's numbers reach only the user library (`<app data>/materials/`, built by `gen-materials.py`), where each material carries its class's numbers.
  - The built-in library and imported materials then insert the model with blanks.

### 3. Materials carry their model

The materials format (ADR-0051) gains an optional `models` list on a material. Each entry is a stress–strain model:

```json
"models": [{"kind": "asme-3d", "class": "ferritic", "basis": "", "source": 3, "reference": "Annex 3-D"}]
```

- **Kinds:** `asme-3d` (with a `class`), `elastic`, `linear-to-fracture`.
  - Only `asme-3d` inserts calcs.
  - The other two insert as one line of text naming the model, since the material's E (and S_u) already are the curve.
- **`basis`** says how the class was chosen: empty when Lacewing's workbook assigned it, `"inferred from type and group"` when Cruncha inferred it.
- **The field is additive and ignorable**, so the format stays at version 1. An older Cruncha reads the file and doesn't offer the model.
- **Where models come from:**
  - **The Lacewing user library:** from the dump's `curveModel`, which `dump.dart` already writes.
  - **The built-in library:** a model only where the material has E, S_y and S_u from a public-domain source. Its class is inferred by Lacewing's rule (`CurveModel.infer`: group and name to class), with that basis.
  - **Imports** (Lacewing/Cicada and Puzzle exports): the same inference for metals with E, a yield and an ultimate.
- **Validation:**
  - a model's class is one of the seven;
  - `asme-3d` needs E, S_y and S_u, with m₂ > 0 at those values;
  - the whole record's insert evaluates, as now.

### 4. Inserting a model

The material's page lists the model under **Stress–strain**, with a small preview of the true curve. Picking it inserts, in one insert through the template path (names checked, renames, provenance, one proposal for an agent):

1. **The material's E, S_y and S_u**, as their ADR-0051 calcs, unless the same insert already brings them.
2. **The class:** its row from the class table (§2 A), or blanks for the engineer (§2 B).
3. **`materials.asme3d.curve`**, with its inputs bound to those names (ADR-0014 bindings). `T` is room temperature, 20 °C, unless §5 applies.
4. **`materials.rambergOsgood.curve`, fitted beside it:**
   - inputs bound to E and S_y;
   - `σ_u = S_u` and `ε_u = exp(ε_(t,u)) - 1`, the engineering strain at the ultimate;
   - `n` bound to the template's own `n_fit`, so the Ramberg–Osgood curve is the fit with nothing retyped;
   - `σ_max = S_u`.

   The two curves can be charted together for comparison.

**Where the Ramberg–Osgood fit is made.** Cruncha fits through the **engineering** ultimate point (S_u, e^(ε_(t,u)) − 1), because the Ramberg–Osgood template's parameters describe the engineering curve. Lacewing fits the same form through the **true** ultimate point (σ_(t,u), ε_(t,u)). That treats the parameters as describing the true curve, so it gives a different n. A worked example prints both values of n for one material, and the template's prose says which one Cruncha uses and why. *(The owner may prefer Lacewing's choice for number-for-number agreement: action item 1.)*

A second material in one document uses the insert's `suffix` (ADR-0014), as any template does.

### 5. At temperature

When a material has E, S_y and S_u **against temperature** (its curves `E_T`, `S_yT`, `S_uT`), the model can be inserted **at a temperature**:

- the insert binds `E = E_T(T)`, `S_y = S_yT(T)` and `S_u = S_uT(T)` to the template's `T`;
- the curve then follows T, and the class's `T_lim` check guards it.

Lacewing doesn't do this, so these curves are Cruncha's own. The template's prose says so, and that Annex 3-D intends the values at temperature. This is the second stage (action item 7).

### 6. Agents

- `materials(id)` lists the model as an item: its kind, class and basis.
- `propose_template(material:…, material_items: ["stress–strain"])` inserts it as in §4.
- The skill says the Annex 3-D curve applies only within its class's limits, and the Ramberg–Osgood curve beside it is a fit, not the code's curve.

## Options Considered

### Option A: Ramberg–Osgood only, with n exported from Lacewing

| Dimension | Assessment |
|---|---|
| Complexity | Low: a number per material and a binding |
| Faithfulness | Approximate: a two-point fit, not Lacewing's curve |
| Live in the document | Partly: n is a constant, so a change of S_y or S_u doesn't refit it |
| Licensing | No table copied |

**Pros:** small; it uses the template that exists.
**Cons:** the document's curve isn't the one Lacewing reports, the error is largest in the knee where it matters, and n is frozen. The owner chose against it.

### Option B: an Annex 3-D template, with Ramberg–Osgood fitted beside it (chosen)

| Dimension | Assessment |
|---|---|
| Complexity | Medium: one new template, one table template, a format field, the insert |
| Faithfulness | Exact to Lacewing's curve, with worked examples against Lacewing's numbers |
| Live in the document | Fully: calcs from E, S_y and S_u, and at temperature in stage 2 |
| Licensing | Twenty-eight numbers from Table 3-D.1, if the owner clears them (§2 A) |

**Pros:** faithful, reviewable and live. Validity is checked in the open, and Ramberg–Osgood stays available as a fit.
**Cons:** more to build, and the class table needs the owner's clearance.

### Option C: Lacewing's computed curve as a tabulated curve

Dump each material's true curve points and insert them as a `lerp` function, as other curves are.

**Pros:** no new template, and identical to Lacewing by construction.
**Cons:**
- 200 points per material in the library;
- not live: a change of grade or temperature doesn't move it;
- the formula isn't reviewable in the document;
- it copies a computed product of the standard's table for every material.

## Trade-off Analysis

- **B over A:** faithfulness and a curve that follows the inputs, at the cost of one more template. Ramberg–Osgood isn't lost: it is fitted beside the code's curve, on the page where both can be compared.
- **B over C:** a few calcs replace thousands of tabulated points. The method is visible and cited, and the at-temperature stage becomes possible.
- **§2 A over B:** without the class numbers, every insert from the built-in library leaves four blanks per material. The numbers are few, factual, cited and already in Lacewing, as ADR-0027's size tables were. It is still the owner's call.
- **Engineering-point fit over Lacewing's true-point fit:** it is consistent with the template's meaning, at the cost of an n that differs from Lacewing's. Agreement with Lacewing is kept where it counts, in the Annex 3-D curve itself.

## Consequences

- **Easier:**
  - A material's curve for an FE model, a strain check or a report appendix is one pick. It is cited and live, and its validity is checked.
  - Converting Lacewing's Materials section gains its main remaining piece.
- **Harder:**
  - One more template, and a table template, to keep against Lacewing.
  - The materials format grows a field that validation and the importers must handle.
  - The insert grows a composite case: two templates and a table row in one insert.
- **To revisit:**
  - stage 2 at temperature;
  - Annex 3-D's cyclic curve (3-D.4), if fatigue work asks for it;
  - Lacewing switching to the engineering-point fit, or Cruncha to the true-point one.

## Action Items

1. [x] The owner accepts or amends this ADR. To decide:
   - §2: A, the class table cleared as a table template, or B, no class numbers in the repository;
   - §4: the Ramberg–Osgood fit through the engineering ultimate point (Cruncha's choice), or through the true point as Lacewing does.

   *(Accepted 2026-12-05: §2 option A, the class table cleared as a table template; §4 the fit through the engineering ultimate point.)*
2. [x] `materials.asme3d.curve`: the calcs of §1 with their equations cited, the checks, the charts and table, the figure, and worked examples (hand-worked and Lacewing's numbers, made-up inputs). It must pass `cargo test -p cruncha-templates` (`library_problems`).
   *(Done 2026-12-05: `templates/materials/materials.asme3d.curve.cruncha.md`, with a figure; its three worked examples (a closed-form case, and Lacewing's `Asme3DCurve` numbers for a ferritic steel and an aluminium) agree with Lacewing to 9 or more digits. The m₂ ≤ 0 case is checked by the library's validation (`tests/materials.rs` `a_model_outside_annex_3d_says_so`), since a worked example can't expect a failing `@test`.)*
3. [x] The class table (§2 A: `materials.tables.asme3dClasses` generated from Lacewing's `Asme3DClass`; or §2 B: placeholders and the user library's numbers).
   *(Done 2026-12-05, option A: `templates/materials/tables/materials.tables.asme3dClasses.cruncha.md`, generated by `scripts/gen-table-templates.py … --only asme3d` from `scripts/lacewing-tables/dump.dart`'s `asme3d`.)*
4. [x] The format's `models` field: `materials.rs` (parse, validate, the cells of §4), `gen-materials.py` (from `curveModel`; inferred classes in the built-in library), `materials_import.rs` (inferred for imports), and `tests/materials.rs` with made-up values.
   *(Done 2026-12-05: `Model`, `ASME3D_CLASSES`, `infer_asme3d_class`, `asme3d_applies`, `inferred_model` in `materials.rs`; validation of the kind, the class and m₂ > 0. Lacewing's library: 548 Annex 3-D, 114 elastic, 67 linear to fracture, every record evaluating (`check-materials`, 0 problems). The built-in library has no material with a public-domain E, yield and ultimate, so no models. Imports infer one for a metal with all three.)*
5. [x] The insert (§4): the composite insert through the template path, the material page's Stress–strain section and preview, and tests in `session.rs` and `materials.rs`.
   *(Done 2026-12-05: `model_cells` builds the insert in `cruncha-templates` from the bundled templates (`include_str!`): a template's inputs that the insert defines are left out, bound ones set as calcs that show their value (`n = n_RO = ??`), and any other name the insert already has takes a suffix (`α_RO`, `K_3D`). The material page's Stress–strain section with a preview (`model_preview`). Tests: `tests/materials.rs` (three), `agents.rs` `agents_insert_a_materials_stress_strain_model`.)*
6. [x] Agents (§6): the `materials` tool lists the model, `material_items` takes it, and the `cruncha-templates` skill says what it is and isn't.
   *(Done 2026-12-05: `materials(id)` lists the model; `material_items: ["stress–strain"]` (or `stress-strain`); the `cruncha-templates` skill.)*
7. [x] Stage 2, at temperature (§5): binding to `E_T`, `S_yT` and `S_uT` with T, and the `T_lim` check. Tests.
   *(Done 2026-12-05: a material with all three curves inserts `T_d` (20 °C, or the nearest temperature all three cover), the curves' functions, and `E = E_T(T_d) = ?? GPa`, `S_y = S_yT(T_d)`, `S_u = S_uT(T_d)`; the Annex 3-D and Ramberg–Osgood curves follow T_d, and `@test T_d ≤ T_lim` guards it. With the room values in the same insert (the whole record), the ones at temperature take the suffix (`E_3D`, `S_(y,3D)`) and Ramberg–Osgood reads them (`E_RO = E_3D`). A function's parameters are never renamed. The template asks for T_d first. 112 of Lacewing's 548 Annex 3-D materials insert this way. Tests: `tests/materials.rs` `a_model_with_values_against_temperature_follows_t_d`, `the_whole_record_keeps_room_values_and_names_the_ones_at_temperature`, `curves_that_miss_20_c_start_where_they_all_reach`.)*
8. [x] ADR-0051 item 7's open part closed with a note, plus `docs/CHANGES.md`, `docs/TODO.md`, `docs/adr/README.md` and `CLAUDE.md`.
   *(Done 2026-12-05.)*
