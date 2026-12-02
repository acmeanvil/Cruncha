# ADR-0043: A constants library: CODATA values you look up and insert as calcs

**Status:** Accepted (2026-12-01, by the owner, as written)
**Date:** 2026-12-01
**Deciders:** acmeanvil

## Context

Cruncha has five built-in constants: `π`, `e`, `j`, `true`/`false` and `ℏ` (inherited from Hurmet; it is missing from the function reference). There is nothing for the speed of light, the gas constant, standard gravity or any other physical constant. A document types them in: the built-in templates write `9.80665 m/s²` by hand in about 45 places.

The owner asked for a full library (2026-12-01): "we will need to add a full library. A good start is the values in the NIST CODATA".

What the CODATA table is (NIST's `allascii.txt`, the 2022 adjustment, the current one; fetched 2026-12-01):

- **355 rows**, each a name, a value, a standard uncertainty and a unit. There are no symbols in the file.
- **81 values are exact.** 62 values are printed cut short with `...`: exact values that aren't finite decimals as printed (the gas constant, the Stefan–Boltzmann constant, ℏ), given to about 10 digits.
- **93 rows have no unit** (ratios, the fine-structure constant). The rest use 75 unit strings in NIST's form (`kg mol^-1`, `J Hz^-1`, `m^3 kg^-1 s^-2`).
- **Units Cruncha doesn't read:** `u` (Cruncha has `Da`), `E_h` (the hartree, 7 rows), and `MeV/c` and `(GeV/c^2)^-2` (one row each: units with the speed of light in them).
- **It is revised every four years.** The 2022 values differ from 2018's in the last digits of the measured constants. Lacewing Lab's `physics/constants.dart` still holds 2018's.

Three things about Cruncha decide the design:

- **Engineering documents already use the letters.** `c` is a distance to the outer fibre, `h` a depth, `G` a shear modulus, `R` a radius, `k` a stiffness, `σ` a stress, `μ` a friction coefficient. Units are quoted or follow a number, so they don't clash with names, but constants would.
- **A calc is reviewed.** A reviewer reads where each number came from, in the document and in the report.
- **A version's results don't change by themselves.** A report of a past version is evaluated again (the Reports invariant), so a value that came from the app would change when the app's table did.

## Decision

### 1. A constant is inserted as a calc; it is not a built-in name

Picking a constant puts an ordinary calc in the document:

```text
G = 6.67430e-11 m³/(kg·s²)
```

with the description "Newtonian constant of gravitation · CODATA 2022 · standard uncertainty 0.00015e-11".

- **The value is in the document.** It prints in the report, shows in the variable browser, and stays what it was when a later CODATA edition arrives.
- **The name is checked on the way in,** by ADR-0014's insert path: if the document already defines `c`, the insert asks for another name (`c_0`, or what the user types), as a second screw's `F_max` does.
- **Provenance** is Imported, with the set's id and version and the constant's name, as for a table row (ADR-0027).
- **The built-in names stay as they are:** `π`, `e`, `j`, `true`, `false`, `ℏ`. No new name resolves by itself. `ℏ` is added to the function reference.

### 2. A constant set is a library file with a `[constants]` section

- **The file:** `templates/constants/constants.codata2022.cruncha.md`, a `.cruncha.md` file as in ADR-0014, with the same manifest (`id`, `version`, `title`, `category`, `references`) plus a `[constants]` section:
  - `edition`: "CODATA 2022";
  - `rows`: one entry per constant:
    - `name`: as NIST prints it ("Newtonian constant of gravitation");
    - `var`: the calc name it inserts as (`G`);
    - `value`: the digits as printed, without the spaces (`6.67430e-11`);
    - `uncertainty`: the standard uncertainty as printed, or `exact`;
    - `unit`: in Cruncha's form (`m³/(kg·s²)`), empty for a ratio;
    - `common`: true for the constants the palette lists first;
    - `truncated`: true where NIST prints `...`.
- **Every row of the table goes in** that Cruncha can write:
  - `u` is written `Da`;
  - a `hartree` unit is added to the unit table, with its value from this adjustment and its source in `gen_table.py`;
  - the two rows whose units contain the speed of light are left out and named in the file's notes.
- **Exact values cut short** are inserted as printed, and the description says "exact, shown to 10 digits".
- **The names** (`var`) are ours: NIST's file has none. They follow the usual symbols where a calc name can spell them (`c`, `h`, `k_B`, `N_A`, `R`, `g_n`, `μ_0`, `ε_0`, `m_e`, `σ_SB` for Stefan–Boltzmann so that `σ` stays free for stress). A ratio gets a spelled name (`m_p_over_m_e` or as the owner prefers). The list is hand-written and reviewed once.
- **A new edition is a new file** (`constants.codata2026`). The older file stays in the library, marked superseded and off the palette's first list, so a document's provenance still resolves. Nothing rewrites a value already in a document.

### 3. Where it comes from

- `scripts/gen-constants.py` writes the file from two inputs kept in the repository:
  - NIST's table as downloaded, with its SHA-256;
  - the hand-written names and `common` flags.
- `--check` fails when the file is stale, as `lacewing-status.py --check` does.
- **Licence of the data:** the values are measurements and definitions, published in the CODATA adjustment papers and carried by SciPy, GSL and others. NIST says Standard Reference Data may be under copyright; the owner confirms this table's terms before it ships (action item 1). The file carries the templates' licence line and cites NIST and the adjustment.

### 4. The palette and agents

- **A Constants tab** in the reference palette, beside Functions, Units, Templates and Tables:
  - a search box over names and symbols;
  - the common constants first, then all of them;
  - each row shows the symbol, name, value, uncertainty and unit;
  - several can be ticked; Insert puts them at the cursor in one commit.
- **Agents:** `templates(id)` returns the set's text; `propose_template` gains `constants`, a list of names to insert, with its existing renames.

### 5. Checks

`cruncha-templates` validates a constant set, and `tests/library.rs` runs it on the built-in one:

- every `var` is a calc name and is unique in the set;
- every row inserts as a calc that evaluates to its own number in its own unit;
- the rows are the pinned table's rows, less the ones the notes name;
- a hand-typed list of the seven SI defining constants and five measured ones, read from the adjustment paper and not from the generator's input, matches.

`cruncha-units/tests/conversions.rs` checks `eV`, `Da` and `hartree` against the same adjustment.

### 6. Later sets

The format takes other sets (astronomical values, a standard atmosphere, mathematical constants). Which ones is not decided here; each needs a source that can be cited and redistributed.

## Options Considered

### Option A: Insert as calcs from a library file (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Low to medium: a `[constants]` section, a palette tab, a row-to-cell step before the existing insert |
| Cost | A generator and a hand-written name list for 355 rows |
| Scalability | New editions and new sets are new files |
| Team familiarity | The same format, library, insert path, provenance and tests as templates and table templates |

**Pros:**
- **Reviewable:** the number, its source and its uncertainty are in the document and the report.
- **Stable:** a new CODATA edition changes no existing document.
- **No silent values:** a forgotten `c` is still "not found", never the speed of light.

**Cons:**
- **A step before use:** the user inserts a constant before a calc can read it.
- **A copy:** a document keeps the edition it inserted, and moving to a new one is a new insert.

### Option B: Built-in names (`c`, `G`, `k_B`, …), with a document's definition winning, as `e` and `j` do

**Pros:** nothing to insert; `E = m × c^2` works at once.
**Cons:**
- **Silent wrong values:** an undefined `c`, `h`, `G`, `R` or `k` is the most common slip in an engineering document, and it would evaluate. Unit checks catch some cases, and none when the result is only shown.
- **Not reviewable:** the value isn't in the document or the report.
- **Results move:** a new edition in a new Cruncha changes old documents' results unless each document also records an edition.
- **355 reserved names,** each needing a shadowing warning.

### Option C: A function or prefix (`constant("speed of light in vacuum")`)

**Pros:** no clash with document names; nothing to insert.
**Cons:**
- the value is still outside the document, and the edition still has to be recorded per document;
- long strings inside formulas, which read badly in a report;
- a new built-in whose result's unit depends on a string.

### Option D: Leave it to documents and templates

**Pros:** nothing to build.
**Cons:** every user retypes values, and typing errors in constants are hard to see. The owner asked for a library.

## Trade-off Analysis

The choice is between convenience at the moment of typing (B, C) and a document that shows and keeps its own numbers (A). Cruncha's reports and history are built on the second. B's hazard is specific to this tool: the letters physics uses for constants are the letters engineering uses for dimensions and properties. A costs one insert per constant per document, through a path that already handles name clashes.

## Consequences

- A document that uses a constant holds a calc for it, with its source in the description.
- The library has a second kind of data file beside table templates.
- The unit table gains `hartree`, and its `eV` and `Da` factors are held to CODATA 2022.
- Built-in templates keep their hand-typed values; changing them to inserted constants is not part of this ADR.
- If the owner later wants a few built-in names as well (say `g_n`), that is a new ADR with Option B's questions to answer.

## Action Items

1. [x] The owner confirms the terms of NIST's table for redistribution in a GPL-3 project. *(Confirmed by the owner, 2026-12-01: "the NIST CODATA tables and values are public domain and can be freely embedded in both commercial and non-commercial software".)*
2. [x] The owner reviews the name list (the `var` of each row, and which are `common`). *(Reviewed by the owner, 2026-12-01, in `scripts/codata/2022-names.tsv`: "naming convention looks appropriate and verbose"; kept as proposed.)*
3. [x] `cruncha-templates`: the `[constants]` section, validation, the row-to-cell step; `scripts/gen-constants.py` with the pinned table; the built-in file. *(Done 2026-12-01: `src/constants.rs`, `tests/constants.rs`; `templates/constants/constants.codata2022.cruncha.md` has 353 of NIST's 355 rows, checked digit for digit against `scripts/codata/2022-allascii.txt`. A calc name takes at most two subscripts, so `m_p_over_m_e` can't be written: ratios are `mratio_(p,e)` and `μratio_(p,e)`, g factors `gfactor_e` (so `g_n` stays standard gravity), and the names are in `scripts/codata/2022-names.tsv` for item 2. A set has `superseded` and `notes` beside `edition` and `rows`. An insert's provenance names its constants: `template:constants.codata2022@1.0.0#<names>`.)*
4. [x] The `hartree` unit; `eV`, `Da` and `hartree` in `conversions.rs` against CODATA 2022. *(Done 2026-12-01: `eV` was CODATA 1998's 1.602176462e-19 J and is now the SI's exact value; `Da` and `amu` moved from the 2018 value to 2022's; `the_units_of_the_constants_library_are_codata_2022` holds them to every digit. The owner's first try showed `M_C12 = ?` as 1.99264654…e-26 kg per unit, not 1.99264688…: the mole was CODATA 2006's 6.02214179e23, now the exact 6.02214076e23, with the katal.)*
5. [x] The Constants tab; insert through ADR-0014's path with provenance. *(Done 2026-12-01: `ConstantLibrary.svelte`, a Constants toolbar button and ⌘⇧K; `findConstants` tested. The owner tried it in the running app, 2026-12-01: "tab, search, insertion and recall all work great".)*
6. [x] Agents: `templates(id)` for a set, `propose_template` with `constants`; the MCP and calc skills. *(Done 2026-12-01: `session.rs` `an_agent_inserts_constants_as_calcs`; the cruncha-templates and cruncha-core skills.)*
7. [x] `ℏ` in the function reference; `docs/CHANGES.md`; CLAUDE.md (layout, the generator's command). *(Done 2026-12-01. The Context was wrong about `ℏ`: it had never evaluated ("Variable ℏ not found"), because the lexer reads it as a name and the evaluator's arm for it was never reached. It now evaluates, in J·s, and its reference example is checked. A calc can't define `ℏ`, so the set's reduced Planck constant inserts as `hbar`.)*
