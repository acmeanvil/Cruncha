# ADR-0047: Symbolic results are asked for with `symbolic(…)`; one-line function definitions; a sum's index is its own

**Status:** Accepted (2026-12-04, by the owner)
**Date:** 2026-12-04
**Deciders:** acmeanvil
**Amends:** ADR-0046 §2 (how a symbolic result is asked for, and how one defines a function)

## Context

ADR-0046's syntax spike (its item 2) found two forms of §2 that clash with the calc language as it is:

- **`= ?sym` already means something.** `sym` is a unit in the table (an amount), so `= ?sym` today means "show the result in sym".
- **`V(x) = expression` defines nothing.** A function is defined only by a `function V(x) … end` block; a line shaped like a definition is an expression with no selector, which defines nothing.

The spike also found that Hurmet's sum, `∑_(i=1)^n …`, lists its index as something the calc reads, so a document's own `i` became a false dependency of every sum over `i`.

The owner decided (2026-12-04): "1) let's try the wrapper 2) add one line function definitions, then let's fix Hurmet's summation index handling".

## Decision

### 1. A symbolic result is asked for with a wrapper (amends ADR-0046 §2)

- **The form:** `V = symbolic(derivative(M(x), x))`, `A = symbolic(integral(b × y, y, 0, h))`, `x_1 = symbolic(solve(a × x^2 + b × x + c == 0, x))`. The wrapper takes one expression; inside it, `derivative` without a point and `integral` without limits are symbolic, and `simplify`, `expand`, `factor`, `limit`, `series`, `substitute` and `solve` are available.
- **Why a wrapper:** it can't collide with a unit or a selector, it is typed like any function, and it says what it does where it is used. `= ?sym` is not used.
- Everything else in ADR-0046 §2 and §3 stands: the result is a calc expression, stored in `results/`, checked numerically, built through the allowlisted bridge.

### 2. One-line function definitions

- **The form:** `f(x) = 3 × x^2`, `M(w, L) = w × L^2 / 8`. It defines the function `f`, exactly as `function f(x) return 3 × x^2 end` does, and is shown as the mathematics it was written as.
- **What is not one:**
  - a subscript in parentheses: `S_(u,r) = 106 kpsi` is a name (the `(` straight after `_`); 24 lines of the built-in templates are of this shape, and all read as before;
  - a statement that shows a result: `f(2) = ?`, `f(2) = @`, `f(2) = ?? kN`;
  - a comparison: `f(x) == 2`.
- **Functions stay pure** (ADR-0025): a function sees its parameters, not the document's other values. `f(x) = w × x` with a document `w` is "Variable w not found" when called; write `f(x, w) = w × x`. This matters for ADR-0046's symbolic results, whose expressions read document values (`V(x) = w × (L − 2 × x) / 2`); how a symbolic result that defines a function reads them is decided when that step is built.

### 3. A sum's index is its own

- **The index isn't a dependency** from the first `∑` of a calc on: `y = ∑_(i=1)^3 w × i` reads `w` only. A name read before the sum is still read (`y = i + ∑_(j=1)^3 j` reads the document's `i`).
- **Every sum's index is shown as its name** in the echo (Hurmet did this for one sum only).
- **Not changed here:** a sum's body is evaluated without units (Hurmet's rule), so `∑_(i=1)^3 2 'kN' × i` is an error, and with a unit-carrying document value the sum loses the unit. That is a separate change to results, left for the owner (`docs/TODO.md`).

## Options Considered

### Option A: `symbolic(…)`, one-line definitions, the sum fixed (chosen by the owner)

| Dimension | Assessment |
| --- | --- |
| Complexity | Low: a compile-time rewrite of one line to a function block; a filter over the parser's dependencies |
| Cost | Small; no change to stored documents |
| Scalability | `symbolic(…)` takes any operation the bridge adds |
| Team familiarity | Function blocks and the sum exist; this is their spelling and bookkeeping |

**Pros:** no clash with units or selectors; Mathcad-style definitions users expect; a false dependency removed.
**Cons:** `symbolic(…)` is longer than a selector; a one-line definition is pure, which may surprise a user who writes `f(x) = w × x`.

### Option B: Another selector (`= ?ˢ`, `= ?=`)

**Pros:** shorter.
**Cons:** another marker to learn, close to the existing ones, and hard to type.

### Option C: Symbolic results write a `function … end` block

**Pros:** no new definition syntax.
**Cons:** a derivative shown as a five-line program; and users can't write the same thing by hand on one line.

## Consequences

- A line of the shape `name(names) = expression` now defines a function. No built-in template has one; a document with an equation written that way, meant only for display, now defines a function of that name (and the duplicate-name check applies).
- Sums no longer make a calc depend on a document variable named like their index.
- `derivative` without a point is still an error outside `symbolic(…)`; its message will point to the wrapper when the symbolic step is built.

## Action Items

1. [x] The owner accepts or amends this ADR. *(Accepted 2026-12-04.)*
2. [x] One-line function definitions (§2). *(Built 2026-12-04: `compile.rs` `one_line_function`, compiled as a function block and shown as written; `tests/one_line_functions.rs`.)*
3. [x] A sum's index kept out of the dependencies, every index shown as its name (§3). *(Built 2026-12-04: `parser.rs`, `sum_dep_start`; `tests/one_line_functions.rs` `a_sums_index_is_its_own`.)*
4. [x] `symbolic(…)` with ADR-0046's symbolic step. *(Built 2026-12-04: the parser quotes its argument, the app puts the stored answer in its place; outside it, `simplify` and the others say they work only inside `symbolic(…)`.)*
5. [x] The owner decides whether a sum's body is evaluated with units. *(Decided 2026-12-04: "lets fix the summation units". Built the same day: a sum adds its terms as `+` does, in the calc's unit-awareness, so a quantity keeps its unit, terms must share one, and values on an offset scale can't be summed; an empty sum is 0. `tests/one_line_functions.rs` `a_sum_keeps_units`.)*
