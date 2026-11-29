# ADR-0036: A `format = "…"` calc applies from where it stands to the next one

**Status:** Accepted (2026-11-29, by the owner: the design review's proposed solution, accepted with ADR-0032's work list)
**Date:** 2026-11-29
**Deciders:** acmeanvil

Supersedes one sentence of ADR-0034 §2 ("Precedence"), which promised this behaviour without saying how the engine gets it. The rest of ADR-0034 stands.

## Context

Hurmet sets the precision of results with an ordinary assignment, `format = "f2"`. Hurmet evaluates a document top to bottom and lets a name be assigned again, so a `format` calc applies to the calcs below it until the next one. ADR-0034 §2 says the same ("a `format = "…"` calc in the document applies from where it stands, as in Hurmet"), and the calc-authoring skill tells agents to propose one "for a section that needs different precision".

Cruncha's engine didn't do that (ADR-0032, findings ENG-4 and DOC-2). It evaluates in dependency order with one definition per name (ADR-0004), and `format` was made an ordinary graph name that every calc read. So:

- a `format` calc applied to the whole document, the calcs above it too;
- a second `format` calc was a duplicate definition, and every calc in the document showed "format has an error where it is defined".

Two related gaps (ENG-5, ENG-6): values from Python and Rust cells were always shown with `h15` and the separators of the moment their run was recorded; names unpacked from one value (`a, b = v`) were always shown with `h15`.

## Decision

1. **`format` is positional, not a graph name.** A calc that assigns `format` defines nothing in the dependency graph, so any number of them may stand in a document and none is a duplicate. Each applies from where it stands, in document order, to the next one.
2. **What a cell is shown in.** The precision code in force at a cell is, first to last:
   1. the nearest `format = "…"` calc above it;
   2. else the document's own setting (`attrs.numbers.format` in its meta cell, ADR-0034);
   3. else the app's setting (`preferences.json`, ADR-0034).

   Separators have no statement: they come from the document's setting, else the app's. There is no per-calc format in a calc's own source (Hurmet has none either), so ADR-0034's "a calc's own format" is the `format` statement in force.
3. **Everything a cell defines is shown in the format in force there**: a calc's result, each name a calc unpacks from one value (ENG-6; Hurmet uses `h15` for them, a deliberate difference listed in design 03), and the values a Python or Rust cell passes to calcs (ENG-5). An echo shows an input as it was shown where it was defined, as in Hurmet: a value defined under `f2` and echoed under `f4` shows two places.
4. **A change of display re-evaluates, never re-formats text.** The engine computes the format in force at each cell before it evaluates (`Engine::formats_in_force`); each calc's memo key already includes it. Python and Rust values keep the `Plain` form the worker sent and are rebuilt from it when the separators or the format in force at their cell change, without running the cell again. Display is not part of any code-cell input hash: `RESULT_FORMAT` is unchanged.
5. **A `format` calc whose code is invalid** (`format = "zz"`) shows its error and changes nothing below it; the cells below keep the format in force above it.
6. **A live preview** (a calc being typed, whose place isn't known to the engine) is shown in the format in force at the end of the document.
7. A Python or Rust cell that defines a name `format` defines an ordinary variable; only calcs set the display.

## Options Considered

### Option A: positional, as Hurmet and ADR-0034 have it (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Low: one pass in document order before evaluation; `format` removed from the graph's names |
| Cost | One static evaluation per `format` calc per evaluation |
| Scalability | Linear in the number of cells |
| Team familiarity | What Hurmet users expect |

**Pros:** keeps the promise of ADR-0034 and the skill; Hurmet documents mean what they meant; sections can have their own precision. **Cons:** `format` is the one exception to one definition per name (ADR-0004); a moved calc can change how it is shown.

### Option B: one document-wide `format`, a second one refused

| Dimension | Assessment |
| --- | --- |
| Complexity | Lowest: a clear message for a second `format` calc |
| Cost | None |
| Scalability | — |
| Team familiarity | Unlike Hurmet |

**Pros:** no exception to ADR-0004. **Cons:** a `format` calc applies to calcs above it, which surprises readers; ADR-0034 and the skill would have to be reversed; the document setting already covers "one format for the document", so a statement would add nothing.

### Option C: a graph edge from each calc to the nearest `format` calc above it

**Pros:** the graph knows the dependency. **Cons:** a hidden edge per cell, a name per `format` calc made up for the graph, and Python cells would need the edge too without it entering their input hashes. Rejected: the format in force is known from position alone, and the memo key already carries it.

## Trade-off Analysis

The owner accepted the report's proposed solution (ADR-0032, "The owner's decisions"). Option A is the only one that keeps ADR-0034's accepted promise and Hurmet's meaning; its cost is one named exception to ADR-0004, which is about values, not display.

## Consequences

- ADR-0034 §2's precedence is as stated in Decision 2; ADR-0034 is otherwise unchanged.
- Documents with one `format` calc at the top look the same. Documents with one lower down show the calcs above it in the document's setting, as ADR-0034 promised.
- The variable table, reports and `read_doc` follow, since they show the engine's results.
- `skills/cruncha-calc-authoring` and `skills/cruncha-code-cells` say so; `docs/design/03-hurmet-differences.md` lists the unpacking difference and the `format` exception to one definition per name.

## Action Items

1. [x] Engine: `format` out of the graph's names; the format in force per cell (`Engine::formats_in_force`); Python and Rust values rebuilt from `Plain` in it (`PyOutcome::show_in`); unpacked names in it (`cruncha_eval`). *(2026-11-29, ADR-0032 package 7: `engine.rs` tests `a_format_statement_applies_from_where_it_stands`, `two_format_statements_do_not_break_the_document`, `format_statements_start_from_the_document_setting`, `names_unpacked_from_one_calc_follow_the_format`, `python_values_follow_the_number_display`.)*
2. [x] Skills and design 03. *(2026-11-29, same change.)*
