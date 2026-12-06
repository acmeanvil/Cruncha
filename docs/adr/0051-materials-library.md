# ADR-0051: Materials library: a searchable library of materials whose properties and curves insert as calcs, its licensed data kept on this computer

**Status:** Accepted (2026-12-05)
**Date:** 2026-12-05
**Deciders:** acmeanvil

## Context

Lacewing Lab's material library is one of its most used parts. Calculators pick a material and fill E, G, density, strengths, expansion or resistivity from it. A details page shows a material's data against temperature, its fatigue and creep data, its stress–strain curve and its weld fillers, each with its source. Cruncha has nothing like it: a calc sheet's material values are typed in by hand, without a source.

### What Lacewing has

A survey of `~/Developer/Tension_Meter/App` (`cicada_core/lib/profiles/material*.dart`, `scripts/gen_material_catalog.py`):

- **729 materials.** 720 general materials and 9 cables.
  - By type: metals 626, polymers 53, ceramics 16, woods 16, composites 9.
  - Largest groups: carbon steel 186, aluminium 153, tool steel 78, stainless 62, super alloys 49.
- **A small record per material:** name, density, E, yield and ultimate (either may be absent), type, group, specification, and notes (the basis, such as "Spec minimum").
- **Details for 725 of them:**
  - **Properties against temperature:** 35,700 points of E, G, ν, yield, tensile, elongation, K_Ic, k, c_p, diffusivity, mean CTE (from 20 °C, 70 °F or 0 °C), ΔL/L and resistivity. Some are given as a fraction of the room-temperature value.
  - **Fatigue:** 216 S-N curves (as points) for 142 materials; strain-life fits (Langer, or Coffin–Manson–Basquin) for 189.
  - **Creep and rupture:** 241 series of stress against temperature for 49 materials. Each series is for one criterion: rupture in a time, a creep strain in a time, or a minimum creep rate.
  - **Stress–strain:** a curve model (ASME VIII-2 Table 3-D.1 class, linear to fracture, or elastic only) computed from E, F_y and F_u.
  - **Transition temperatures:** melting, softening and glass.
  - **Electrical insulation:** dielectric strength and CTI.
  - **Weld fillers:** 57 fillers across 255 materials.
- **Every item cites its source:** a source title and the table and page, e.g. "ASME BPVC II-D (C) 2023 · Table TM-1, p. 1148". Fifty references say the value was read off a figure.
- **How it is generated:** from the owner's workbook `Materials_Hunt_List.xlsx`, which build scripts filled from the owner's library. The output is generated Dart: 562 KB of records and 2.7 MB of details.

### Where the numbers come from, and who may publish them

| Source | Points |
| --- | --- |
| ASME BPVC II-D 2023 | 25,400 |
| ASM Handbook Vol. 1 | 1,614 |
| NIST cryogenic fits | 1,131 |
| Aluminum Design Manual 2015 | 701 |
| Juvinall & Marshek | 668 |
| Ekin | 532 |
| MMPDS-2024 | 466 |
| Haynes | about 1,300 |
| manufacturers' data sheets, Ashby & Jones, Shigley, the AMMRC K_Ic handbook and others | the rest |

- Nearly all the S-N curves (198 of 216) are ASME VIII-2 Annex 3.F.
- Lacewing's `Material Supplemental Data/INDEX.md` says the ASME, MMPDS, ASM and AWS copies are licensed to the owner's employer and marked "No further reproduction or distribution is permitted".
- Cruncha is published under the GPL. Committing those values would redistribute them, which ADR-0027's size tables (the owner's decision for those tables only) don't cover.

### Forces

- **Pick, don't type:** a material's values should come from a library with their sources, and the calc sheet should say where each number came from.
- **Choose what to insert:** the user picks only the properties a calc sheet needs, or the whole record for a report's appendix.
- **Curves are needed too, not just numbers:** E at 400 °C, the S-N curve at a stress, creep strength at a temperature. They should read as functions, and draw as ADR-0050 charts that can be probed.
- **Licensed data stays private:** it must never reach the repository, a release, or a fixture.
- **A document stays self-contained:** it holds the values it uses (no link to a library that another computer lacks), as templates and constants already work (ADR-0014, ADR-0043).

## Decision

### 1. A materials library is a data file, read by the app, never part of a document

- **Format:** a library is one JSON file, `<name>.cruncha-materials.json`, with `format`, `version`, `library` (an id and title) and `materials`. Lacewing's `cicada-materials` export is its subset (records without details), and Cruncha reads that too.
- **Each material has:**
  - `id`, `name`, `type`, `group`, `specification` and `notes`;
  - its scalar properties, each with its value, unit, basis, source and reference;
  - its curves, each with:
    - its kind (property against temperature, S-N, a creep series);
    - its variable and value units;
    - its points;
    - its source and reference;
  - its fits (strain-life, the stress–strain model);
  - transition temperatures, electrical data and weld fillers;
  - for each curve and fit, the source and reference behind it.
- **Values are stored in the units the source states, with the unit named** (`"MPa"`, `"°C"`), not converted to SI. The insert writes them as the source gives them. A curve's points stay as listed.
- **Where libraries live:**
  - the **built-in library**, bundled with the app (§2);
  - **local libraries** in `<app data>/materials/` (Tauri's `app_data_dir()`, ADR-0030), read at start and when the folder changes;
  - a library the user adds with **Add library…**, which is copied there.
- **The app never writes into a document's container from a library,** except through an insert (§4). A library is not versioned with the document.

### 2. What ships, and what stays on this computer

- **The built-in library** has only entries whose every source allows redistribution: public-domain US government data (NIST's cryogenic fits), the owner's own catalog basics where their source allows it, and other sources the owner clears one by one. Each source in it carries a `licence` field. A test fails if a built-in entry cites a source that isn't on the allowlist (`cruncha-templates/tests/materials.rs`).
- **The full Lacewing set** is built on this computer by `scripts/gen-materials.py`. It reads Lacewing's generated Dart (or the workbook, as `gen_material_catalog.py` does) and writes `lacewing.cruncha-materials.json` into `<app data>/materials/`. It never writes into the repository: the script refuses a destination inside a git work tree, and `.gitignore` names `*.cruncha-materials.json` outside `materials/builtin/`.
- **Test fixtures** use made-up values or values from the built-in library, never from the local one.
- **Where a value goes after insertion is up to the user.** Once inserted, a value is the user's, in their own document. Sharing a document is the user's decision, as with any number they type in. Each inserted value keeps its source and reference, so the document shows where it came from.

### 3. Browsing: a Materials tab

- **Where:** a **Materials** tab in the reference panel, beside Functions, Units, Templates, Tables and Constants, with its own shortcut (`keys()`, ADR-0030).
- **The list:**
  - Lacewing's headings: type, then group, then a series or first word where a group has more than 15 materials.
  - A **search box** that matches name, group, type and specification and opens the headings of the matches.
  - Each library is shown by its title. Local libraries are marked "on this computer".
- **A material's page:**
  - its record;
  - a checklist of every scalar property (value, unit, basis, source);
  - every curve with a small preview, ticked or not;
  - its fits, transitions, electrical data and weld fillers.
  - The "Insert" choices are **Insert selected** and **Insert the whole record**.

### 4. Inserting

Everything goes through ADR-0014's insert path, as one commit:
- names are checked;
- the user types a suffix or renames (a second steel's `E` becomes `E_2`, or `E_4140`);
- the cells get Imported provenance with the library's id and version and the material's id.

- **A scalar** becomes a calc, `E = 205 GPa`. Its description names the property, the material, the basis and the source: "Modulus of elasticity, AISI 4140 Q&T · ASM Handbook Vol. 1, Table 3, p. 10". Names follow one table, which the skill documents:
  - `E`, `G`, `ν`, `ρ`, `S_y`, `S_u`;
  - `ε_f` (elongation), `K_Ic`, `k`, `c_p`, `α`, `ρ_e` (resistivity), `T_m`.
- **A curve** becomes a one-line function holding its points, followed by an ADR-0050 chart of it:
  - `E_T(T) = lerp([20; 100; 200; …] '°C', [205; 200; 195; …] 'GPa', T)`;
  - `E_T_chart = plot(E_T(T), T, 20 '°C', 500 '°C') = ?? GPa, °C`.
  - The function reads the curve at any temperature in its range (outside it, an error that names the range). It is pure (ADR-0047), since its points are its own.
  - An S-N curve reads in log–log space. `lerp` gains an optional fourth argument, `"log"` or `"log x"` (ADR-0050's option words), and its chart is `"log x, log y"`.
  - A creep series reads stress against temperature for its criterion, which goes in its name and description.
- **A fit** becomes the calcs of its formula with its parameters as calcs. A strain-life fit becomes `ε_a(N)` as a one-line function. The stress–strain model inserts the Ramberg–Osgood template (ADR-0050 stage 5) bound to this material's E, S_y and S_u.
- **Values Lacewing derives** (K and G from E and ν, c_p from k, ρ and α) insert as calcs of their formula over the inserted values, not as numbers. A derived value then follows its inputs.
- **The whole record (for an appendix):**
  1. a heading with the material's name;
  2. a prose line with its type, group, specification and notes;
  3. a sources list;
  4. every scalar;
  5. every curve with its chart;
  6. the fits;
  7. prose lines for the transitions, electrical data and weld fillers.

  It prints as a report section.

### 5. Agents

- `materials(query)` lists matches with their library and id. `materials(id)` returns a material's record and the names its curves would insert as.
- `propose_template` gains `material` (`library:id`) and `properties` (the scalars and curves to insert; all of them if not given).
- As for templates, agents propose and never insert. A local library is visible to agents on this computer only, through the app.

### 6. Checks

`cruncha-templates` validates a library:
- **Every value is well formed:** each scalar inserts as a calc that evaluates to its own value in its unit; every curve's x increases; every curve's function evaluates at its first and last point and its chart samples.
- **Names and units are valid:** inserted names are calc names; units are known to `unit_from_name`.
- **Every source is named, and the built-in library's sources are on the allowlist (§2).**

`tests/materials.rs` runs these on the built-in library and on a fixture. The local library is checked by `cargo run -p cruncha-templates --example check-materials -- <file>` and by the app when it loads it: an entry that fails is listed and left out.

## Options Considered

### Option A: A local library for the licensed data, a small built-in one, insert as calcs (chosen)

| Dimension | Assessment |
|-----------|------------|
| Complexity | Medium: a format, a browser, the insert, a generator |
| Licensing | Licensed values never leave this computer through Cruncha |
| Usefulness here | Full: the owner has all 729 materials |
| Usefulness elsewhere | Partial: another installation has the built-in set and whatever libraries its user adds |

**Pros:** keeps the repository clean of licensed data, yet the owner loses nothing. Other users can bring their own libraries (a company's approved materials) in the same format.
**Cons:** the published app ships a small library. The local set must be regenerated when Lacewing's data changes.

### Option B: Ship only redistributable entries

**Pros:** simplest.
**Cons:** loses most temperature, fatigue and creep data, including for the owner.

### Option C: Commit everything, citing table and page (as ADR-0027 did)

**Pros:** every installation gets the full library.
**Cons:** redistributes data whose licence forbids it. Rejected.

### Option D: Read Lacewing's data at run time from its install

**Pros:** no copy.
**Cons:** ties Cruncha to Lacewing's private Dart layout and to its being installed. The generated JSON of Option A is the same idea with a stable format.

## Trade-off Analysis

- **What the published library gives up:** Option A gives up a full library for other users to keep the licence. That's the right trade: a library's value is its sources, and a source that may not be redistributed can't be.
- **What inserting as calcs buys:** values carry their source into the document, which stays self-contained, and curves become functions and charts that can be probed (ADR-0050) instead of pictures.
- **Why a file per library:** a single JSON file is simpler than many template files, and the Lacewing set's 3 MB loads in milliseconds.

## Consequences

- **The calc language gains log–log interpolation** (`lerp(…, "log")`, with a units-of-builtins row and a reference entry).
- **A new file kind,** `*.cruncha-materials.json`, gets its own validation and a `format` version from the start.
- **Reports print inserted values and charts with their sources;** the whole record makes an appendix.
- **Whether shared documents may contain licensed values is outside Cruncha.** Cruncha records where each value came from; what may be shared is the user's call.
- **To revisit:** adding a company's library from a server; units preferred per office (MPa vs ksi) at insert time.

## Action Items

1. [x] The owner accepts or amends this ADR, including the scalar name table (§4) and which sources the built-in library may hold (§2). *(Accepted 2026-12-05. Names: as listed in §4. The built-in library holds data from public-domain sources (US government work such as NIST's cryogenic fits and NUREG/CR-6909's strain-life fits) and generic materials Cruncha writes itself ("Steel", "Aluminium alloy": round typical values, labelled as generic, citing no table). Everything else, whatever its provenance, goes in the separate user library built on this computer (§2).)*
2. [x] The format: the schema, the reader (with Lacewing's `cicada-materials` subset), validation, `tests/materials.rs`, and the source allowlist test. *(Done 2026-12-05: `cruncha-templates/src/materials.rs` (`parse`, `material_cells`, `validate`, `material_problems`; picks `p`/`c`/`f`/`t` plus an index), `examples/check-materials.rs`, `tests/materials.rs` (the built-in library validates and its sources are all `public-domain` or `cruncha`; a fixture of made-up values). Lacewing stores SI, so values are converted exactly to the units engineers read (GPa, MPa, °C, µm/(m·K), µΩ·m) rather than kept as each source printed them. Elongation is a plain number in % (a literal `%` isn't a unit). Lacewing's `cicada-materials` export (records only) is not read yet: open. Read 2026-12-05: `materials_import.rs` reads Lacewing Lab's and Cicada's `cicada-materials` export and Puzzle's `puzzle-materials` export (properties, families, temperature tables, strain life) into a library; Add library… takes any of them; tests with made-up values in `tests/materials.rs`.)*
3. [x] `scripts/gen-materials.py`: the full Lacewing set into `<app data>/materials/`, refusing the repository; the check example. *(Done 2026-12-05, from a JSON dump through Lacewing's public API, `scripts/lacewing-materials/dump.dart`: 729 materials, 199 sources, every record evaluating (`check-materials`, about 40 s). Each property's points are split by source: two or more temperatures make a curve, one a scalar. A whole library is evaluated by the example and on insert, not on load (too slow).)*
4. [x] The built-in library: the redistributable entries the owner clears. *(Done 2026-12-05: `materials/cruncha.cruncha-materials.json`, 234 materials: 11 generic ones Cruncha writes and the items of 223 Lacewing materials from US government sources (`PUBLIC_DOMAIN` in the script: NIST cryogenic properties and Monograph 177, NBS's G-10CR study, NUREG/CR-6909, NASA reports, AMMRC MS 73-6, MIL-HDBK-149B, MIL-S-16216K), with no catalog values or notes. The owner reviews that list. The owner confirmed 2026-12-05 that the NUREG and NIST data are public domain.)*
5. [x] `lerp(…, "log")`, with its units row, reference entry and tests. *(Done 2026-12-05: `"log"`, `"log x"`, `"log y"`; `lerp` moved to the reducers so the RPN carries its argument count (no golden used it); `units_of_builtins.rs`, `functions.json`, design 03, the skill.)*
6. [x] The Materials tab: search, headings, a material's page with its checklist and curve previews. *(Done 2026-12-05: `MaterialLibrary.svelte`, `materials.ts` (Lacewing's headings, search; `materials.test.ts`), ⌘⇧M and a toolbar button; Add library… copies a file into `<app data>/materials/`.)*
7. [x] The insert: scalars, curves as function and chart, fits, derived values, and the whole record; renames and provenance; `session.rs` tests. *(Done 2026-12-05 through the template insert path (`material_insert` returns a template's detail, id `material.<library>.<material>`). Derived values: G from E and ν. The stress–strain model doesn't insert the Ramberg–Osgood template yet: open. Closed 2026-12-05 by ADR-0053: the model inserts the Annex 3-D curve with Ramberg–Osgood fitted beside it. Tests: the app's `materials.rs` (both) and `cruncha-templates/tests/materials.rs`.)*
8. [x] Agents: `materials` and `propose_template`'s `material`; the skills; CHANGES; CLAUDE.md (an invariant: no library data from a restricted source in the repository, with its test). *(Done 2026-12-05: the `materials` tool (search, or read one material: each item's calc name, value, basis and source; a library on this computer says its sources may be licensed); `propose_template` takes id `material:<library>/<material>` and `material_items` by calc name, omitted for the whole record; agents suggest and ask first, and propose at once only when asked to insert (the `cruncha-templates` skill). Test: `agents.rs` `agents_find_materials_and_propose_their_values_and_curves`. The invariant was added with items 2–7.)*
