# State of the art: Cruncha beside the tools engineers use now (Reviewer B, ADR-0032)

- **Revision:** 828c1cc (main).
- **Scope:** Mathcad Prime, SMath Studio, Calcpad, Blockpad, Hurmet, and Jupyter with handcalcs,
  against what Cruncha has at this revision; gaps worth an ADR.
- **Method.** Cruncha's side is from the code and ADRs read for this review. **Every statement
  about another product is from my knowledge** (training data, up to mid-2026) unless marked
  otherwise; I did not open their sites or documentation during the review, so versions,
  prices and recent features may be out of date. Treat each as a lead to check, not a fact.
  Hurmet's behaviour is the exception where Cruncha's own port and
  `docs/design/03-hurmet-differences.md` are the source.
- **Counts:** 9 gaps (SOTA-1 … SOTA-9), ranked by how often an engineer would feel them.

## Where each tool stands

| | Cruncha (this revision) | Mathcad Prime | SMath Studio | Calcpad | Blockpad | Hurmet | Jupyter + handcalcs |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Unit-aware maths | Always on (ADR-0007), Hurmet's unit table | Yes, the reference point | Yes | Yes | Yes | Opt-in per document | Through pint or forallpeople, by convention |
| Typeset, readable calcs | Yes (Temml in the app, Typst in reports) | Yes, WYSIWYG 2-D entry | Yes, 2-D entry | Yes, text in, HTML out | Yes | Yes | Yes (LaTeX from the Python source) |
| Entry | Text line per calc with live preview | Structured 2-D editor | Structured 2-D editor | Plain text | Spreadsheet-like and equation blocks | Text line per calc | Python cells |
| Reactive, single assignment | Yes: unique names, graph order (ADR-0004) | Top to bottom, redefinition allowed | Top to bottom | Top to bottom | Reactive, named values | Top to bottom | No: kernel state, run order |
| General programming | Sandboxed Python and Rust cells | Own programming constructs; scripting limited | Plugins, own constructs | Own constructs, macros | Limited | Small built-in language | Full Python |
| Symbolics | SymPy inside Python cells only | Yes, built in | Yes (Maxima plugin) | No | No | No | SymPy |
| Solve blocks, root finding, ODEs | Python cells; calc-language `fetch`/solvers not present | Yes, built in | Yes | Root finding, numerical integration | Limited | No | SciPy |
| Tables and lookups | Table templates (ADR-0027), data frames | Excel component, matrices | Matrices, plugins | Vectors and matrices | Tables are first-class, spreadsheet-like | Data frames | pandas |
| Plots | matplotlib PNG and Plotly figures from Python | Built-in 2-D and 3-D plots of worksheet expressions | Built-in | Built-in function plots | Charts | Draw (SVG) only | Everything Python has |
| Version history | Every save is a version; snapshots; restore; diff for agents (ADR-0003, 0010) | File-based; none in the file | None | None; plain text suits git | Document history in the product (cloud) | None; text suits git | git with noisy diffs |
| Review trail | Provenance per cell, proposals, snapshots as revisions in the report | None in the file | None | None | Comments | None | None |
| Reports | PDF with cover, summary, revisions, NOT CALCULATED and check status (ADR-0015) | Print or PDF of the worksheet | Print, export | HTML, PDF, Word export | PDF, document styles | Print from the browser | nbconvert |
| Templates, reuse | Library with worked examples run as tests, provenance on insert (ADR-0014) | Template files, include other worksheets | Snippets, includes | Includes, macros | Library, reusable frames | Imports of a module file | Functions and packages |
| AI assistance | Agents through MCP, edits as proposals a human accepts (ADR-0009, 0016) | None built in | None | None | Has announced AI features | None | Copilot-style completion, agents with full kernel access |
| Collaboration | Single writer per document; files exchanged | Files exchanged | Files exchanged | Files exchanged | Real-time, shared links | Files exchanged | JupyterHub, real-time in JupyterLab |
| Platform, licence | macOS, Windows; GPL-3 | Windows; commercial subscription | Windows (Linux through Mono); free for personal use, closed | Windows, web; MIT | Windows, Mac, web; commercial | Browser; MIT | Everywhere; BSD |

## What Cruncha does that the others don't

Listed so the gaps below are read against them, not to praise.

1. **History, snapshots and a provenance trail inside the document**, with the report's
   revision table drawn from them. None of the six carries its own audit trail.
2. **Agents that can only propose**, with "if accepted" results before the engineer decides.
   The others either have no AI or give it the kernel.
3. **Code cells that are sandboxed and need consent**, with stored results shown without
   running anything. Jupyter runs whatever the notebook holds.
4. **Templates whose worked examples are tests**, with the template version recorded on every
   inserted cell.
5. **A report that refuses to print an uncalculated value as a result.**

## Gaps worth an ADR, most felt first

### SOTA-1 No equation solving in the calc language

- What others do: Mathcad has solve blocks (`Given` … `Find`), `root` and `polyroots`; SMath
  has `solve` and `roots`; Calcpad has `$Root`, `$Find`, `$Sup`, `$Inf`; handcalcs users call
  SciPy. Sizing problems ("the depth `d` for which `M_u ≤ ϕM_n`") are everyday work.
- Cruncha: only by writing a Python cell and passing values across, which loses the typeset,
  unit-checked line and needs trust and Run.
- ADR: a `solve`/`root` form in the calc language (one unknown first), unit-aware, with the
  bracket and tolerance shown in the typeset line; decide whether iteration belongs in
  `cruncha-eval` or is delegated.

### SOTA-2 No plot of a calc expression without Python

- What others do: Mathcad, SMath and Calcpad plot `f(x)` over a range directly from worksheet
  functions.
- Cruncha: plots exist only as Python output; a document that otherwise needs no code must be
  trusted and run to show a moment diagram. Hurmet's `draw` was not ported.
- ADR: a calc-side plot block (function or data frame, units on the axes) rendered by the
  existing figure frame and report path, with no code cell.

### SOTA-3 No structured (2-D) entry of maths

- What others do: Mathcad and SMath type fractions, roots and integrals as they look; engineers
  coming from them expect it.
- Cruncha: a text line with a live typeset preview (Hurmet's model). It is faster once learnt
  and diffs well, but it is the first thing a Mathcad user meets.
- ADR: probably not a 2-D editor. Decide the mitigations instead: palette insertion (present),
  automatic `·` and bracket help, an import path (SOTA-8) and help pages written for people
  arriving from Mathcad (ADR-0033).

### SOTA-4 No tables the engineer can type into

- What others do: Blockpad's tables behave like a spreadsheet inside the document; Mathcad
  embeds Excel; Calcpad and SMath have matrices with literal entry. Load take-downs, bolt
  schedules and section lists are tables.
- Cruncha: a data frame literal in a calc, a table template's fixed rows, or a Polars frame
  from Python. There is no grid to edit, and prose has no table block (the editor schema has
  none; see UI-6 for what an unknown block does today).
- ADR: a table block: either a prose table (text only) or a data-frame editor whose cells are
  unit-aware values with names; decide which before the help is written.

### SOTA-5 Symbolics are a Python cell away

- What others do: Mathcad's symbolic evaluation (`→`) and SMath's Maxima plugin simplify and
  differentiate in place.
- Cruncha: SymPy in a Python cell; the result can't come back as a typeset calc.
- ADR: low priority for design checks; decide whether a SymPy expression may be returned to
  the calc layer as TeX (display only).

### SOTA-6 No conditional text or report logic

- What others do: Calcpad has `#if`/`#else` that show or hide report text with the result ("OK"
  or "increase the section"); Blockpad and Mathcad can show pass/fail text from a condition.
- Cruncha: `@test` gives pass/fail and the report summarises checks, but prose can't quote a
  value or switch with a result. Inline calcs in prose (Hurmet has them) are in the model
  (`parent_id`) and not built.
- ADR: inline values in prose first (the model already allows them), then conditional blocks.

### SOTA-7 No real-time collaboration and no review comments

- What others do: Blockpad and JupyterLab edit together; Blockpad has comments.
- Cruncha: one writer per document by design (ADR-0003), files exchanged. A checker has
  nowhere to write "why 0.9 here?" except in prose or a snapshot's note. Trust follows the
  file's identity when it comes back (SBX-1).
- ADR: review comments as a table beside `proposals/` (anchored to a cell revision, resolved
  by a human commit), and a "compare with the copy I sent" flow for returned files. Real-time
  editing stays out.

### SOTA-8 No way in from Mathcad, SMath, Excel or a notebook

- What others do: SMath opens Mathcad files (older XMCD); Blockpad imports Excel; Jupyter
  imports nothing but everything exports to it.
- Cruncha: Markdown paste (fenced calc, python, rust) and the template format. An office with
  years of Mathcad sheets has no migration path.
- ADR: importers by text first (Mathcad Prime's XML worksheet to Markdown with calc fences,
  flagged for review; `.ipynb` to Python cells), each producing `Imported` provenance.

### SOTA-9 Linux runs code cells unsandboxed; no web or tablet form

- What others do: Calcpad, Blockpad and Hurmet run in a browser; Jupyter anywhere.
- Cruncha: macOS and Windows desktop. On Linux the Python worker has no sandbox
  (`crates/cruncha-kernel-py/src/sandbox.rs:18`), so the trust prompt there is all there is.
- ADR: the Linux sandbox (bubblewrap or seccomp + Landlock) before any Linux build is offered;
  a read-only web viewer of a version (the report's data, no engine) is a cheap first step
  toward sharing.

## Not reached

- No product was run or re-checked against its current documentation; version-specific claims
  (what Blockpad's AI does, whether SMath's free licence still excludes commercial use, Calcpad's
  latest export formats) need a check before any of this is quoted outside the project.
- Tools not compared: Excel itself, Maple Flow, TEDDS, PTC's cloud offerings, Python with
  `efficalc`, Julia's Pluto and Handcalcs.jl.
