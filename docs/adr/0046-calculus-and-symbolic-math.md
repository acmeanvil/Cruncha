# ADR-0046: Calculus and symbolic math in calcs: numeric integrals and derivatives in the engine, symbolic results from SymPy, kept with the document

**Status:** Accepted (2026-12-03, by the owner, as written; SymPy is the symbolic engine)
**Date:** 2026-12-03
**Deciders:** acmeanvil

## Context

A calc can't integrate or differentiate, numerically or symbolically. The calc language is Hurmet's function set, which has neither. Today a user reaches both through a Python cell: the environment Cruncha sets up has SciPy and SymPy. That works, but it is code, not typeset math; the cell has to be approved and run (ADR-0038); and units are the code's business.

The owner set the direction (2026-12-03): "ideally the next phase of Cruncha's development would include both numeric and symbolic integration and derivatives, and general symbolic math as well."

What the project has already said:

- **Design 02 §3.2** lists numeric built-ins beyond Hurmet's (solve, root, integrate, ODE, optimize) on Rust crates. None is built.
- **Design 02 §3.5** sketches symbolic results in calcs (`= ?sym`) through a `SymbolicEngine` trait, SymPy first and Giac later. ADR-0005 item 4 names SymPy as the symbolic engine. Nothing is built.
- **The landscape survey** rates SymPy (BSD-3) the best first symbolic engine and Giac (GPL-3.0-or-later) a second, linkable one; Symbolica is excluded by its licence.

Five things about Cruncha as built decide the design:

- **A calc is evaluated wherever the document is opened, with no code run.** Reports evaluate the calcs of a past version (the Reports invariant), on any computer, and the same version gives the same PDF. Python may not be set up at all.
- **A symbolic engine is slow, can hang, and changes its answers' form between versions.** SymPy's `integrate` can take seconds or never return; two releases may print the same result differently.
- **SymPy's own parsers run code.** `sympify` and `parse_expr` evaluate their input. A calc's text is the document's, and code runs only where this computer approved it (ADR-0038).
- **Calcs are unit-aware and exact.** Numbers are rationals; quantities carry units; transcendentals go through `jsmath` so results are the same on every platform.
- **Names are checked.** A calc's `defines` and `reads` drive the dependency graph; a variable of integration is neither.

## Decision

Two layers. Numeric calculus is part of the calc engine. Symbolic math is done by an engine outside it, and what it returns is an ordinary calc expression kept with the document.

### 1. Numeric integrals and derivatives are built-ins of the engine

- **Forms.** The expression, the variable, then where:
  - `integral(w × x, x, 0 'ft', L)`: the definite integral of `w × x` for `x` from 0 to `L`;
  - `derivative(M(x), x, L / 2)`: the derivative with respect to `x` at `x = L / 2`.

  They show as mathematics: ∫ with its limits and `dx`; d/dx with its point.
- **The variable is bound.** `x` here is the built-in's own: it is not a name the document defines, isn't read from the document, and isn't in the cell's `reads`. A document variable of the same name is shadowed inside the expression, with the warning a shadowed name gets.
- **Units follow from the mathematics.** An integral has the integrand's unit times the variable's; a derivative the expression's unit over the variable's. The limits must have one dimension. An offset scale (°C, psig) can't be a variable of integration, as it can't be added or scaled.
- **Method.** Adaptive Gauss–Kronrod quadrature for integrals, and Ridders' extrapolation of central differences for derivatives, written in the engine: no new dependency, and every function value comes from the engine's own evaluator, so `jsmath`'s determinism carries over.
- **Accuracy is shown, not assumed.** Each returns its value and keeps an error estimate. A result that doesn't reach the tolerance (a relative 1e-10 by default) is a warning on the cell that gives the estimate; an integrand that is infinite or not a number at a sample is an error that says where. A tolerance can be given as a last argument.
- **Each has a hand-worked row** in `units_of_builtins.rs` and an example in the function reference, as every built-in does.
- **Later in this layer:** improper integrals with infinite limits, `root`, `solve`, ODEs and optimization (design 02 §3.2). They are not part of this ADR.

### 2. Symbolic results are calc expressions, kept with the document

- **What the user writes.** A symbolic operation is a calc whose result is asked for with `= ?sym`:
  - `V(x) = derivative(M(x), x) = ?sym`
  - `A = integral(b × y, y, 0, h) = ?sym`
  - `x_1 = solve(a × x^2 + b × x + c = 0, x) = ?sym`
  - `simplify(…)`, `expand(…)`, `factor(…)`, `limit(…, x, 0)`, `series(…, x, 0, 4)`, `substitute(…, x, a + b)`.

  Without `= ?sym`, `integral` and `derivative` with a point or limits are §1's numeric ones.
- **What comes back** is an expression in the calc language, shown as the calc's result: `V(x) = w × (L − 2 × x) / 2`. It defines what the calc names (a function `V`, a value `A`), and the engine evaluates that expression like any other: unit-aware, exact, no engine needed.
- **It is kept, not recomputed.** The expression is stored in the `results/` table (ADR-0018), keyed by the calc, the definitions it reads and the engine's label (`sympy-<version>+bridge-<hash>`). Opening the document, a past version or a report uses the stored expression and runs nothing. This is ADR-0018's rule for code cells applied to symbolic calcs: a stored result is data, shown without trust and for past versions.
  - With no stored expression and a symbolic engine here, the calc is computed (in the background, like a code cell) and stored.
  - With none stored and no engine here, the calc says so: "symbolic result not available on this computer" (and NOT CALCULATED in a report), never a guess.
  - A result stored under another engine version is shown and labelled, as ADR-0019 labels a result from another Python environment, until it is computed here.
- **It is checked.** After the engine answers, Cruncha evaluates the original and the result numerically at several points (with §1's built-ins where the operation is a derivative or an integral) and compares. A mismatch is a warning on the cell with the points and both values; it doesn't hide the result. This catches a branch chosen wrongly and a translation error, on any engine.

### 3. The symbolic engine and its bridge

- **A `SymbolicEngine` trait** in a new crate, `cruncha-symbolic`: an operation and expressions in, an expression or a reason out. The first engine is SymPy in the document's Python worker (ADR-0005), which is already sandboxed, has SymPy in its lock, and can be killed.
- **No text is parsed by SymPy.** The bridge sends the calc's parsed form (the RPN the evaluator runs), and the worker builds the SymPy tree node by node from an allowlist: numbers as exact rationals, names as symbols, the arithmetic operators, powers, and the built-in functions SymPy has. `sympify`, `parse_expr`, `lambdify` and `eval` are never called, and a test in the worker's suite fails if the bridge imports them. The result comes back the same way, as a tree of allowlisted nodes, and Cruncha writes the calc source. A node with no calc spelling (a special function, a piecewise answer the language can't write) is "the result can't be written as a calc", with what SymPy gave as text for the user to read.
- **It is not document code.** The bridge is Cruncha's, so a symbolic calc needs no approval under ADR-0038 and runs without Run. It gets a time limit (10 s, a document setting), after which the worker is stopped as Stop stops a cell (ADR-0038) and the calc says it took too long.
- **Quantities are symbols.** A literal with a unit (`9.81 'm/s²'`) and a document value travel as symbols and are written back as they were; the stored expression is unit-aware again when the engine evaluates it. Units never go into SymPy.
- **Assumptions.** Symbols are real by default. `= ?sym` takes an optional statement of what is positive or an integer (`assume(L > 0, n is integer)`), since many integrals and simplifications depend on it; the assumptions are part of the stored result's key and print with it.
- **A second engine later.** Giac (GPL-3.0-or-later) can be linked for symbolic results where Python isn't set up, behind the same trait and the same check. It is not part of this ADR.

### 4. Order of work

1. **Numeric** `integral` and `derivative` (§1): self-contained, no Python.
2. **The symbolic path** end to end with `derivative`, `simplify`, `expand`: `= ?sym`, the bridge, the stored expression, the check.
3. **Symbolic** `integral`, `solve`, `factor`, `substitute`, `limit`, `series`; assumptions.
4. **Agents:** the skills, and whether `explain` and `check` report a symbolic calc's check.

Each step is usable on its own and is tried by the owner before the next.

## Options Considered

### Option A: Numeric in the engine; symbolic results as stored calc expressions (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | High overall; step 1 is medium and independent |
| Cost | A bound-variable form in the parser and graph; two numeric methods; a bridge both ways; a new use of `results/` |
| Scalability | New operations are bridge entries; a second engine fits the trait |
| Team familiarity | The worker, its sandbox, stored results and their labels exist |

**Pros:**
- **A document with symbolic results opens, evaluates and prints anywhere,** with no engine and no code run.
- **The result is reviewable math** in the calc language, not an opaque value.
- **Every symbolic result is checked numerically** by an independent method.

**Cons:**
- **A two-way translation** between the calc language and SymPy's trees, limited to what both can spell.
- **Symbolic calcs need Python once,** on the computer where they are first computed.

### Option B: Symbolic results computed live at every evaluation

**Pros:** no stored results; always the installed engine's answer.
**Cons:** a report or a past version would need SymPy and would run it; a document opened without Python shows nothing; results change form when SymPy is updated; every open pays seconds per symbolic calc.

### Option C: A menu command that replaces the calc with its symbolic result (as constants are inserted)

**Pros:** the simplest: the result is a plain calc in the document, with no stored-result machinery.
**Cons:** the result no longer follows its source: change `M(x)` and `V(x)` is silently stale. A link and a "derive again" lint would rebuild most of Option A by hand.

### Option D: Leave calculus to Python cells

**Pros:** nothing to build; SciPy and SymPy are already there.
**Cons:** not typeset, not unit-aware, needs approval and Run, and not what the owner asked for.

### Option E: A native Rust symbolic engine

**Pros:** no Python; deterministic by construction.
**Cons:** Symbolica is excluded by its licence; nothing else in Rust comes near SymPy's integration and solving; writing one is years. Giac behind the trait is the realistic route to symbolic math without Python.

## Trade-off Analysis

The numeric layer is ordinary work with one new idea, a bound variable. The symbolic layer has one real choice: where the answer lives. Computing it live (B) breaks what reports and history promise. Pasting it into the document (C) breaks the link to its source. Storing it as data beside the document (A) costs the bridge and reuses a table, a key and a set of labels that code cells already have. The numeric check is cheap once §1 exists, and it is the only defence against an engine that returns a confident wrong branch.

## Consequences

- The calc language gains bound variables, a `?sym` result form and a dozen built-ins; each is a deliberate difference from Hurmet and goes in design 03.
- `results/` holds a second kind of row; `RESULT_FORMAT`-style versioning applies to the bridge.
- Symbolic calcs depend on the Python environment's SymPy version; a new lock means results labelled as from another environment until computed again.
- The template library can use integrals and derivatives; Lacewing calculators that integrate numerically by hand can be written as mathematics.
- Help (ADR-0033) needs pages for both layers, and what "symbolic result not available on this computer" means.

## Action Items

1. [x] The owner accepts or amends this ADR: the forms of §1 and §2, storing symbolic results (§2), the numeric check, and the order of work. *(Accepted 2026-12-03, as written. The owner confirmed storing symbolic results with the document (§2), building SymPy's expressions from an allowlist and never from text (§3), and the numeric check of every symbolic result (§2), and chose SymPy over Giac as the engine ("Sympy works for me"). Two alternatives discussed before acceptance were not taken: a Rust CAS (Symbolica is excluded by its licence; Savage is AGPL and experimental; rssn, symrust and others are young), and symbolic derivatives written natively in the engine with egg for simplification. §1's forms are still subject to item 2's spike.)*
2. [x] A syntax spike: bound variables in the parser, the graph and the echo; `= ?sym` beside the existing result forms; what ∫ and d/dx print as. Its findings go back into this ADR's forms before they are built. *(Done 2026-12-03, by probing today's parser and evaluator. Findings:*
   - *§1's function forms parse today, as calls of an unknown function. The arguments' RPN is contiguous, so the parser can do for `integral` and `derivative` what it does for Hurmet's `∑_(i=1)^n …`: quote the first argument as a body evaluated later, and turn the second into the variable's name. Without that, the bound `x` is read from the document ("Variable x not found") and is in the cell's `reads`.*
   - *`∑` already binds its index this way, but leaks it into `reads` (`∑_(i=1)^3 i` reads `i`, so a document's own `i` becomes a false dependency) and evaluates its body without units (`∑_(i=1)^3 2 'kN' × i` is an error). Both are left for later (`docs/TODO.md`): neither was asked for, and units in `∑` change results.*
   - *An anonymous function (`x → w × x`) can't see document values, so it can't carry an integrand that reads `w`.*
   - *`∫` isn't an operator in calcs (`∫_0^L w × x` reads as an implied product); the TeX side prints `∫_{0}^{L} … \,\mathrm{dx}` and `\dfrac{d}{d x}` correctly, so §1's display is TeX the parser already makes.*
   - *`= ?sym` collides with a unit: `sym` is in the unit table (an amount), so `= ?sym` means "show in sym" today. §2's marker needs another spelling.*
   - *`V(x) = expression` defines nothing today: a function is defined with a `function V(x) … end` block. §2's examples that define a function need a one-line definition, or a symbolic result that writes such a block.*
   *The last two change §2's forms, which this ADR can't change once accepted: they go to the owner. §1 is unchanged.)*
3. [x] Numeric `integral` and `derivative`: methods, units, error estimates and warnings; rows in `units_of_builtins.rs`; reference examples; the template library still passes. *(Built 2026-12-03: `cruncha-lang` `bind_variable` and `calculus_tex` (the call shown as ∫ and d/dx, the arguments' TeX kept for the echo), `cruncha-eval/src/calculus.rs` (adaptive Gauss–Kronrod 7–15 with QUADPACK's error estimate, at most 200 subintervals; Ridders' method), `Outcome.warnings` to the app's cell warnings. Choices the ADR left open: tolerances 1e-10 (integral) and 1e-8 (derivative); a result is shown to the significant digits its estimate supports, at most 14, by limiting an automatic display (rounding the SI value would show noise after conversion); an error inside the expression says where ("Divide by zero. (where x is 0)"); a derivative's first step is a tenth of |x|, or 0.1 in SI at zero. Not built: infinite limits. The owner tried it in the macOS build, 2026-12-04 (`f(x) = x^2 + x + 34`, ∫₀⁴⁵ f(x) dx = 32,917.5): "works well".)*
4. [x] `cruncha-symbolic`: the trait, the SymPy bridge in the worker (allowlisted both ways; no parser of SymPy's), the time limit. *(Built 2026-12-04 without a separate crate or trait: the calc side is `cruncha-eval/src/symbolic.rs` (RPN to tree, one-`return` user functions inlined, quantities as symbols; tree to calc source; `span`; `verify`), the SymPy side `python/cruncha_worker/symbolic.py` (`test_worker.py` `Symbolic` checks the file never calls `sympify`, `parse_expr`, `lambdify`, `eval` or `exec`), `Kernel::symbolic` with a 10 s limit after which the worker is killed. Requests go to the scanner's worker, which holds no cell values. A second engine (Giac) would add the trait.)*
5. [x] Stored symbolic results in `results/`: the key, the labels, the background computation, "not available on this computer"; reports print the stored expression. *(Built 2026-12-04: a row whose `values` is `{"symbolic": expr}` (or null with the refusal as its error), keyed by `engine::sym_hashes` (`SYMBOLIC_FORMAT`, the tree and its quantities, the Python environment; the base key without it); worked out by the Python run loop before code cells, with no approval and no Run; a worker failure is remembered for the session, not stored. A report evaluates a past version from stored rows and so prints the stored answer, or NOT CALCULATED.)*
6. [x] The numeric check of every symbolic result. *(Built 2026-12-04: `symbolic::verify`, at three sets of sample values for the variables the document doesn't define, evaluated without units, agreement to 1e-6; a solution is put back into its equation. `limit`, `series` and `substitute` say they aren't checked.)*
7. [x] The operations of step 2, then of step 3, with assumptions. *(Built 2026-12-04: derivative, integral (indefinite and definite), simplify, expand, factor, limit, series, substitute, solve, through `symbolic(…)` (ADR-0047). Not built: assumptions (symbols are real); `docs/TODO.md`.)*
8. [x] The skills (`cruncha-calc-authoring`), `docs/CHANGES.md`, design 03, CLAUDE.md (invariants with their tests). *(Done 2026-12-04. Tests: `cruncha-eval/tests/symbolic.rs`, `python/tests/test_worker.py` `Symbolic`, `cruncha-kernel-py/tests/kernel.rs` `symbolic_requests_are_trees_in_and_out`, `code_cell_tests.rs` `symbolic_results_are_worked_out_stored_and_reused` (real SymPy: a derivative defining a function, a definite integral with units, an answer with no calc spelling, the stored answers used after reopening without Python). The owner tried it in the macOS build, 2026-12-04; fixes from that: the open calc keeps its focus while its preview's scroll bar is used, the preview shows a known symbolic answer, an answer without names is shown once, the numeric check uses units where the calc has them.)*
