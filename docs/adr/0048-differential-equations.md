# ADR-0048: Differential equations: ODEs, then the engineering PDEs, solved by the calc engine and checked for accuracy

**Status:** Proposed
**Date:** 2026-12-04
**Deciders:** acmeanvil

## Context

The owner asked (2026-12-04) to move on to partial differential equations, after ADR-0046 (numeric and symbolic calculus) and ADR-0047.

What Cruncha has to build on:

- **Numeric `integral` and `derivative`** (ADR-0046 §1): a call binds its own variable, its expression is a body evaluated later, units follow from the mathematics, and a result is shown to the digits its error estimate supports, with a warning when it falls short.
- **One-line functions** (`f(x) = …`, ADR-0047) and **`symbolic(…)`** through SymPy (ADR-0046 §2).
- **Python cells** with SciPy (`solve_ivp`, sparse solvers) and plots. They need approval and Run (ADR-0038), and units are the code's business.
- **No ODE solver in calcs.** Design 02 §3.2 lists ODEs among the planned built-ins.
- **No plots from calcs.** Figures come only from Python cells (ADR-0017).

What engineering documents need, from Lacewing Lab's calculators (research 02, "Differential equations" and "Partial differential equations", after Farlow):

| Lacewing calculator | Equation | Engineering uses |
| --- | --- | --- |
| Numerical ODE solver | y′ = f(t, y), y″ = … (Dormand–Prince 5(4)) | Dynamics, cooling, kinetics |
| Heat equation (1-D) | u_t = α u_xx (eigenfunction series, Crank–Nicolson) | Transient conduction, diffusion, consolidation |
| Wave equation (1-D) | u_tt = c² u_xx (D'Alembert, standing waves) | Strings, axial bars, pipe surge |
| Laplace and Poisson | ∇²u = f on a rectangle, disk, annulus (series, relaxation) | Torsion (Prandtl's stress function), seepage, steady conduction, potential flow |

Four facts shape the design:

- **A general PDE solver is a research project.** Free-form PDEs on arbitrary geometry need meshing and finite elements; that is FEniCS's or COMSOL's job, not a calc's. The engineering cases above are a few canonical forms on simple domains.
- **A PDE's answer is a field, not a number.** u(x, t) is read at points, along lines and as a picture. A calc today yields numbers, vectors, matrices and frames.
- **Accuracy matters more than for an integral.** A coarse grid gives a smooth, plausible, wrong answer. The engine must say how far to trust it, as `integral` does.
- **ODEs come first.** The method of lines turns the 1-D heat and wave equations into ODE systems, so the ODE solver is the core of the time-dependent cases.

## Decision (proposed)

### 1. Solved by the calc engine, in Rust

As `integral` is (ADR-0046 §1): no Python, no approval, units throughout, the same answer on every computer (jsmath's determinism), and evaluated wherever the document opens, reports included. The methods are written in `cruncha-eval`, with a sparse solver from `faer` (MIT) if one is needed (its licence and size checked first); SciPy stays available in Python cells for anything beyond these forms.

### 2. In stages

1. **ODEs:** initial value problems, first order and systems (higher order by the usual reduction). Dormand–Prince 5(4) with adaptive steps; an implicit method (Radau or BDF) for stiff problems, chosen automatically or by a flag.
2. **1-D time-dependent PDEs** by the method of lines on a uniform grid: the heat equation (Crank–Nicolson or BDF) and the wave equation; Dirichlet, Neumann and Robin (convection) conditions at each end; a source term and coefficients that may depend on x, t and u.
3. **2-D steady PDEs:** Laplace and Poisson on a rectangle (finite differences, a sparse direct solve), then a disk and an annulus (polar grids).
4. **Symbolic** separation-of-variables answers through `symbolic(…)`, where SymPy's `pdsolve` and Fourier series give one (later; the numeric stages don't wait for it).

### 3. A solution is a function

A solver returns a **sampled function**: a new value kind that is called like a function and interpolates its samples (cubic in each variable), carries its units, and knows its own accuracy.

```text
T = heat(α, x, 0 'm', L, t, 0 's', 600 's', T_0, left: T_s, right: insulated)
T_mid = T(L / 2, 300 's') = ?? °C
```

- **It is the document's value**, used by later calcs like any function (`T(x, t)`), and shown in the variable browser with its grid and range.
- **Its samples are reachable** as vectors and a matrix (`T.x`, `T.t`, `T.values`) for a Python cell to plot or a table to show.
- **The exact syntax** (how boundary conditions are named, whether arguments are named) is settled by a spike, as ADR-0046's was, and goes to the owner before it is built.

### 4. Accuracy is estimated, not assumed

Each solve is repeated on a grid (or tolerance) twice as fine, and the difference estimates the error (Richardson). The result is shown to the digits that supports, and a warning gives the estimate when it falls short of the tolerance. An ODE's error comes from its adaptive steps. A solve that is too large (more than about 10⁶ unknowns, or a time limit) is an error that says what to coarsen.

### 5. Plots

A field needs a picture, and calcs have none. This ADR doesn't add plots; it makes the samples available to Python cells (§3), which can draw them now. Plots from calcs (a curve, a heat map, a line along a section) are a separate decision, raised here because PDEs make the need concrete.

## Options Considered

### Option A: Canonical forms solved by the engine, in stages (proposed)

| Dimension | Assessment |
| --- | --- |
| Complexity | Medium per stage; the sampled-function value is new to the language |
| Cost | ODE integrators, a method-of-lines driver, finite differences, a sparse solve; tests against closed forms |
| Scalability | New forms (a cylinder, an annulus, a beam on an elastic foundation) are new solvers on the same pieces |
| Team familiarity | `integral`'s bound variables, units and accuracy rules carry over |

**Pros:** no Python, deterministic, unit-aware, reports work, accuracy stated.
**Cons:** only the forms provided; each new form is code.

### Option B: A Python helper (`cruncha.pde`) over SciPy, used from Python cells

**Pros:** quick to write; SciPy's integrators are mature; plots already work there.
**Cons:** needs Python, approval and Run; units are by hand in pint; not usable from calcs or reports without a Python run.

### Option C: Free-form PDEs with finite elements (scikit-fem, BSD, in the worker; or a Rust FEM crate)

**Pros:** arbitrary equations and geometry.
**Cons:** meshing, geometry input and element choice are a product of their own; far beyond a calc; results hard to check by hand.

### Option D: Symbolic only, through SymPy's `pdsolve`

**Pros:** exact formulas.
**Cons:** SymPy solves few PDEs with boundary conditions; engineering answers are mostly numeric.

## Trade-off Analysis

Option A keeps what made `integral` work: the engine owns the numbers, units and accuracy, so a document is reviewable and prints the same everywhere. The price is a fixed list of equations; the list is the one engineering calculation packages actually use (Lacewing's own). Option B is the fallback that already exists for anything else.

## Consequences

- The calc language gains a value kind (a sampled function) and solver built-ins with bound variables.
- Large solves take time: they need the time limit and Stop that code cells have, or a size cap.
- The need for plots from calcs becomes pressing.
- Lacewing's ODE and PDE calculators can become templates once the solvers exist.

## Action Items

1. [x] The owner decides: Option A or another; the order of the stages; whether plots from calcs come first or alongside. *(Decided 2026-12-04: Option A, solved by the calc engine in Rust; stages in the order of §2 (ODEs, 1-D PDEs, 2-D); plots through Python cells for now, plots from calcs a later ADR.)*
2. [x] A syntax spike for `ode(…)` and `heat(…)`: arguments, boundary conditions, the sampled-function value and how it is shown; to the owner before building. *(Decided by the owner 2026-12-04: `T = ode(rate, t, y, t0, y0, t1)`, the variables the call's own as in `integral`, a system as vectors (`x, v = ode([v; -k / m × x], t, [x; v], 0 's', [0.1 'm'; 0 'm/s'], 5 's')`, a higher order written as a system); the heat equation's ends as constructor functions passed in order, `fixed(…)`, `insulated()`, `flux(…)`, `convection(h, T∞)` (`T = heat(α, x, 0 'm', L, t, 600 's', T_0, fixed(80 '°C'), insulated())`). Calcs have no named arguments, and `left: …` would read as a range.)*
3. [ ] Stage 1: ODEs (Dormand–Prince 5(4), an implicit method), sampled functions, accuracy, tests against closed forms. *(Partial, 2026-12-04. Built: `ode(rate, t, y, t0, y0, t1[, tolerance])` and systems (`cruncha-lang` `bind_ode`; `cruncha-eval/src/ode.rs`): Dormand–Prince 5(4) with adaptive steps and its own dense output, so a solution is as accurate between steps as at them; a solution is a user function with a `sampled` body, called like any function and refusing values outside the range solved; a vector rate or start value is read element by element, each with its own unit; an unknown is bound in the unit its start was stated in, so `T - T_a` in °C works; accuracy estimated by a second solve a hundred times tighter, values read shown to the digits it supports; `T = ode(…)` defines T without a selector. Tests: `tests/ode.rs` against closed forms (growth, Newton cooling, a spring-mass system, solving backwards), `units_of_builtins.rs` `ode`. Not built: the implicit method for stiff equations (a stiff equation runs into the step limit and says it may be stiff), and the samples as vectors for Python (`T.t`, `T.values`).)*
4. [ ] Stage 2: the heat and wave equations in 1-D. *(The owner's decision, 2026-12-04: the conductivity goes in the conditions that need it, `flux(q, k)` and `convection(h, T∞, k)`; `fixed(…)` and `insulated()` as agreed. **Partial**, 2026-12-04: the heat equation is built (`cruncha-eval/src/pde.rs`; the parser's general `bind_spec`): Crank–Nicolson on a uniform grid started with backward-Euler half steps (Rannacher), the four end conditions with ghost nodes, α, the start and the ends may depend on x and t, the error estimated by solving again on a grid twice as fine in x and t (Richardson), the answer a function T(x, t) interpolated (Catmull–Rom) from the finer grid. Tests: `tests/heat.rs` (a sine between fixed ends, a cosine between insulated ones, a flux's energy balance, convection's steady profile, refusals). Not built: the wave equation; coefficients that depend on u. The owner chose the wave equation's form, 2026-12-04: `wave(c, x, x0, x1, t, t1, u0, v0, left, right)`, ends `fixed(u_s)` or `free()`. Built the same day: the trapezoidal rule on the displacement and velocity (energy-conserving, stable at any step), enough steps that a wave crosses at most a grid interval per step (up to 4000 on the coarse grid), the same field, error estimate and interpolation as `heat`; tests: a plucked string, a string started by a velocity, a fixed-free bar.)*
5. [ ] Stage 3: Laplace and Poisson in 2-D. *(The owner chose the form, 2026-12-04: `poisson(f, x, x0, x1, y, y0, y1, left, right, bottom, top)` for ∇²u = f as written, f = 0 for Laplace; the edges take heat's conditions. **Partial**, 2026-12-04: the rectangle is built (`pde.rs` `poisson`): the five-point Laplacian with ghost nodes for the derivative conditions, a fixed edge winning at a corner (two: their mean), a banded direct solve with no dependency, a zero in any unit taken as zero, the field's unit learned from f or the first non-zero edge value, the grid halved (32 to 64) to estimate the error; refused with only derivative edges (no unique answer). Tests: one hot edge (25 at the centre), a varying source the scheme is exact for, a linear profile between insulated edges, refusals. Not built: the disk and the annulus.)*
6. [ ] Docs, skills and templates (Lacewing's ODE and PDE calculators).
