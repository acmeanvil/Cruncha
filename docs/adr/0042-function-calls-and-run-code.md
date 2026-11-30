# ADR-0042: A function call needs parentheses; ▶ Run code doesn't approve code you haven't read (amends 0035 and 0038)

**Status:** Accepted (2026-11-30, by the owner, as written)
**Date:** 2026-11-30
**Deciders:** acmeanvil

## Context

The owner accepted ADR-0035 (no implied multiplication), ADR-0038 (trust and Stop) and ADR-0039 as written on 2026-11-30, and then answered two questions that change parts of 0035 and 0038. Accepted ADRs are immutable, so the two answers are recorded here.

**1. Function calls without parentheses.** ADR-0035 §2 kept Hurmet's call without parentheses, `sin x`, as "the function of the one factor after it", and made `sin x y`, `sin 2x` and `sqrt 2 x` errors so the form couldn't be misread. The owner was asked "Should `sin x` require parentheses?" and answered:

> "sin x should require parentheses"

The reason is ADR-0035's own: nothing is implied between two things written side by side. `sin x y`, `sin 2x`, `sin x^2` and `sin a + b` each need a rule the reader must remember (Hurmet: sin(x)·y, sin(2)·x, sin(x²), sin(a) + b); `sin(x)` needs none. An operator or bracket the reader can see can't be misread.

**2. ▶ Run code and code nobody has read.** ADR-0038 binds trust to the code it was given for: a cell whose code this computer hasn't approved for the document (a changed copy of a trusted document, a restore, an accepted proposal) is held as *new or changed* and runs only on Run, which approves it; "▶ Run code" in the toolbar runs every code cell, and so approved all of them at once. The owner was asked "May ▶ Run code approve new code you haven't read?" and answered:

> "no not by default, but this can be an option in settings with a warning that changing from the default is insecure."

## Decision

### 1. A function call needs parentheses, straight after the name (amends ADR-0035 §2)

A function is called with `(` written directly after its name (and after an exponent on the name, `sin^2(x)`). Anything else is an error whose message says what to write and shows the calc written out, as ADR-0035's errors do ("A function call needs parentheses: write sin(x). The calc with its operators: y = sin(x) × b = ?"). This holds for every built-in and every user-defined function, in a statement, an `@test` and a function's body. It applies to calcs only: TeX in prose (`$\sin x$`) is typeset as before.

| Written | Reading |
| --- | --- |
| `sin(x)`, `f(x, y)`, `sqrt(2)`, `log10(x)`, `ln(x)`, `max(a, b)` | a call (unchanged; `sin(x)` typesets exactly as before) |
| `sin x`, `cos θ`, `ln x`, `log10 x`, `sind x`, `\sin x` | error: "A function call needs parentheses: write sin(x)." (Hurmet: the function of the one factor after it; `\sin x` gave x) |
| `sin 2 x`, `sin x y` | error: write `sin(2)`; the calc written out is `sin(2) × x`, `sin(x) × y` (Hurmet's sin(2)·x and sin(x)·y). `sin 2x` is also a number against a name (ADR-0035) |
| `sin x^2`, `sin x!`, `sin 30°`, `sin |x|` | error: write `sin(x^2)`, `sin(x!)`, `sin(30°)`, `sin(|x|)` (what Hurmet computed; it typeset `sin x!` as sin(x)!) |
| `sin a + b`, `sin x/2`, `2 × sin x`, `sin sin x` | error: written out `sin(a) + b`, `sin(x)/2`, `2 × sin(x)`, `sin(sin(x))` |
| `sqrt 2` | error: write `sqrt(2)`. (The editor turns a typed `sqrt` into `√`.) |
| `√x`, `√(a + b)`, `√x^2` | **the radical sign is an operator**, like `-x`: its bar shows what it covers, so it needs no parentheses for one factor (`√x^2` is √(x²), as Hurmet read it). `√2 x` is an implied product (ADR-0035) |
| `sin^2 x`, `sin²x`, `sin^-1 x` | error: write `sin^2(x)`, `sin²(x)`, `sin^-1(x)` |
| `sin^2(x)`, `sin²(x)`, `sin(x)^2` | **all three are accepted and mean (sin x)²**, as in mathematics and as Hurmet computed them; `sin^-1(x)` is asin(x) |
| `sin (x)`, `sqrt (2)` | error: "A function call needs its parenthesis right after the name: write sin(x)." (Hurmet called the function) |
| `exp x`, `abs a`, `max (a, b)` (built-ins Hurmet called only with `(` straight after the name) | error: "A function call needs parentheses straight after the name: write exp(x) to call exp, or exp × x to multiply a value named exp." (Hurmet read a value named exp times x) |
| `f x`, `f (x)` for a user function | error: ADR-0035's "no implied multiplication: write f × x". The parser can't tell a user function's name from a value's, and Hurmet multiplied too |
| `log_10 x`, `log_10(x)` | `log_10` is a name (log with a subscript 10), not a function: an implied product, or "Unrecognized function name", as in Hurmet. Write `log10(x)` (typeset log₁₀) |
| `g()` (a function with no parameters), `rand()`, `today()` | a call (unchanged) |
| `sin` alone, `y = sin = ?` | error: "sin is a function: call it with its argument in parentheses, sin(…)." |
| `max = 3`, `y = max × 2 = ?` | a name: a built-in's name not followed by `(` is a value's name, as before. `sin`, `cos`, `tan`, `ln`, `log`, `log10`, `log2` and the degree forms are reserved words in Hurmet's lexer and can't be read as names |
| `-x`, `|x|`, `‖v‖`, `5!`, `50%`, `∑_(i=1)^n …`, `∫`, `¬p` | operators and brackets, not functions: unchanged |
| `f′(x)`, `x̂(t)` (primed or accented names) | a primed or accented name is a variable, never a function, as in Hurmet (`f′(x)` was and is an error) |

**Existing calcs.** The rewriter (`cruncha_eval::explicit_products`, ADR-0035 §8) also writes the parentheses a call without them needs, exactly around what Hurmet took as the argument, so the value stays: `sin x y` → `sin(x) × y`, `sin x^2` → `sin(x^2)`, `sin^2 x` → `sin^2(x)`, `ln b/ln 2` → `ln(b)/ln(2)`, `sin (x)` → `sin(x)`. The parser records where each call's argument starts and ends in Hurmet's reading (`ImpliedKind::CallOpen`, `CallClose`, `CallSpace`); a factorial after the argument (`sin x!`) moves the end past it, since Hurmet's RPN applied it first. The document command is renamed **"Make multiplication and function calls explicit"** (File menu; `Session::make_products_explicit`), still one commit, with the message "Make multiplication and function calls explicit (ADR-0035, ADR-0042): n calcs". `exp x` and `f x` are left as ADR-0035 left them (Hurmet's value was a product).

The repository was converted with the tool (`cargo run -p cruncha-templates --example explicit`): no calc in the template library, the table-template generator, the skills, the function reference or the sample documents called a function without parentheses (0 calcs changed, 0 values changed across 377 templates); the only paren-less calls were test strings in `crates/cruncha-eval/tests/numbers.rs`, rewritten by hand into the new cases. Hurmet's goldens are unchanged: the parser goldens run in Hurmet's reading, and the evaluator goldens run through the rewriter, which now also adds the parentheses; none of them differs.

### 2. ▶ Run code runs only code this computer has approved, by default (amends ADR-0038)

- **"▶ Run code"** (the toolbar's run-all) runs every code cell whose code this computer has approved for the document, and **does not run or approve** the new or changed ones (ADR-0038's list: a changed copy, a restore, an accepted proposal). It says so plainly: "2 code cells are new or changed and were not run: read them, then Run them. The rest of the document's code ran.", with the list of cells and links the banner already has.
- A cell's own **Run**, and the banner's explicit **"Run it/them"** after the list is shown, still approve, as ADR-0038 says. Running code the user wrote in this session is unchanged.
- **Every other route**: "Run all here" takes the same path as Run code. An agent's MCP `run` tool never runs or approves code: it reads results and waits for cells already running, with the setting on or off. Accepting a proposal and restoring mark cells new or changed and run nothing. Restart reruns approved code only. There is no run-all keyboard shortcut or menu item; Shift+Enter in a cell is that cell's Run.
- **The option**: Settings → Trusted documents → New or changed code, "▶ Run code also runs new or changed code without asking" (`Prefs.run_code_runs_new_code`, `runCodeRunsNewCode` in `preferences.json`), **off by default**. It is a setting of this computer only: never in a document, never settable by an agent or a document. Beside it, always shown: "Insecure: off is the safe setting. With this on, ▶ Run code runs, and approves, any code cell this computer hasn't approved for the document, so a changed copy of a trusted document runs whatever code it contains when you press Run code. With it off, new or changed code is listed and runs only when you Run it after reading it." Turning it on asks first ("Run new or changed code without asking? …" [Keep it off] [Turn it on]); turning it off doesn't. The debug log records the change (the setting's name and value only). With it on, Run code runs and approves new or changed code, as ADR-0038 had it.

## Options Considered

### Option A: Parentheses required; Run code skips unread code, with a setting (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Low: two more parser checks and the rewriter's parentheses; one branch in the run-all path, one setting |
| Cost | `sin x` documents need the command once; a user who pressed Run code to approve everything now reads the list or turns the setting on |
| Scalability | n/a |
| Team familiarity | Mathcad, Excel, Python and MATLAB all require the parentheses |

**Pros:** every call is read one way, with no precedence rule for the argument; Run code can't run code nobody has read. **Cons:** Hurmet's terse `sin θ` is gone; Run code needs a second click for new code.

### Option B: Keep `sin x` for one factor (ADR-0035 as accepted)

**Rejected by the owner:** `sin x^2`, `sin a + b` and `sin x!` still need a rule the reader must remember.

### Option C: Accept `sin (x)` with a space as a call

The parentheses are visible, so it can't be misread. **Rejected:** a user function's `f (x)` and a built-in's `max (a, b)` can't be calls (the parser can't tell `f (x)` from a value times a group), so one rule, the parenthesis straight after the name, is simpler to state and to check. The rewriter removes the space.

### Option D: Require parentheses for `√` too

**Rejected:** `√` is an operator symbol whose typeset bar covers exactly its argument, like `-` or `|…|`; `sqrt` (the name) needs its parentheses, and the editor turns a typed `sqrt` into `√`.

### Option E: Run code asks for confirmation instead of skipping

A dialog listing the new code with "Run anyway". **Rejected:** a confirmation is clicked through; the owner asked that the default not approve, and the list the banner already shows is where the user reads the code before running it.

### Option F: No setting

**Rejected by the owner:** "this can be an option in settings", with the warning.

## Trade-off Analysis

Both decisions trade a little convenience for a reading and a run that can't surprise: a call's argument is what its parentheses hold, and the code that runs is the code someone approved. The calc change is paid once per document by the command; the Run code change costs a second click on new code, or the setting for a user who accepts the risk.

## Consequences

- `cruncha_lang`: a call without parentheses is `Error::Syntax` with the call to write; `ImpliedKind` gains `CallOpen`, `CallClose`, `CallSpace`, and `Implied` an `open` offset (not a stable API); `hurmet::CALL_NEEDS_PARENS`.
- `cruncha_eval::prepare` appends the calc written out to a call error, as to an implied product.
- `docs/design/03-hurmet-differences.md`, `skills/cruncha-calc-authoring` (agents always write `f(x)`), the function reference (sin, ×, /) and `skills/cruncha-code-cells` say so.
- Users' documents with `sin x` show an error until "Make multiplication and function calls explicit" is run; the release note for ADR-0035 says the command's new name.
- A user used to Run code approving everything sees the list of new or changed cells after it.

## Action Items

1. [x] §1 in the parser (`parser.rs` `check_call`, `close_calls`, `call_error`; built-in names in `implied_product`) and the rewriter (`explicit.rs`); `tests/numbers.rs` `function_calls_need_parentheses`, `rewriter_adds_call_parentheses`.
2. [x] §1: "Make multiplication and function calls explicit" (label, commit message; `session.rs` test).
3. [x] §1: the repository converted with the tool (nothing to convert outside the tests); differences doc, skill, function reference.
4. [x] §2: run-all skips and lists unvetted cells; `Prefs.run_code_runs_new_code` with its warning and confirmation; `trust_tests.rs` and `App.trust.test.ts`.
5. [x] The release note says that Run code no longer runs new or changed code by default, and the command's new name. *(2026-11-30: `docs/CHANGES.md`, the first entry.)*
