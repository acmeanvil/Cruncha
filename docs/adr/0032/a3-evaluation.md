# A3 Evaluation and staleness (Reviewer A, ADR-0032 design review)

- Revision: 828c1cc. Machine: the owner's Mac (macOS 26, x86_64, 8 cores).
- Scope: `app/src-tauri/src/engine.rs`, `app/src-tauri/src/stored.rs`, `app/src-tauri/src/python.rs` (the run loop), `python/cruncha_worker/main.py` (the value store), `crates/cruncha-graph`, and the Session paths that drive them (`latest_results`, `run_python`).
- Method:
  - Read: `engine.rs` (all but its tests), `stored.rs`, the run loop, the graph crate, the worker's `run`.
  - Ran: a probe of the real worker's value store (`review/a/work/eng/worker_store.py`, with the Python of the owner's environment, read only), and a probe of which names a calc reads (`review/a/work/calc/names.txt` through the A2 probe).
  - Written, **not run when this report was written**: six tests in `app/src-tauri/src/review_a.rs` (a temporary module in the copy, wired by one `#[cfg(test)] mod review_a;` line in `app/src-tauri/src/lib.rs`; patch `review/a/work/review_a_lib.patch`). The app crate's test build had not finished (the machine was at a load average of 100 to 400 for most of the session). Each test asserts the promised behaviour, so a failure confirms the finding. The lead should run them:

    ```sh
    cd <review/a>/Cruncha && CARGO_TARGET_DIR=<review/a/work>/target cargo test -p cruncha-app review_a -- --nocapture --test-threads=1
    ```

    The three Python tests need the Python environment and skip without it. If a result is appended below under "Runs", it supersedes the "not run" notes.
- Counts: 1 critical (mechanism reproduced, app path read; see ENG-1), 3 high, 3 medium, 2 low.

## Findings

### ENG-1 (critical) A Python cell can be computed from an upstream Python value the document doesn't show

- Where: `python/cruncha_worker/main.py:33` and `:86-89` (values of other Python cells are kept by name in `STORE` and handed over by name), `app/src-tauri/src/engine.rs:1188-1203` (a Python cell reading another Python cell only checks that the upstream outcome is `Done`), `engine.rs:814-826` (`use_stored` makes a stored run the upstream cell's outcome without anything running), `app/src-tauri/src/stored.rs:50-77`.
- What: a Python cell B that reads `a` from Python cell A gets `a` from the worker's memory, whatever run put it there. The engine keys B's result by A's input hash and assumes the worker holds A's value for that hash. That is true only if A's last run in this worker was the one the document shows. When A's shown outcome comes from the stored results (ADR-0018) the worker was not involved, and it may hold `a` from another run. ADR-0018 says a stored hit's "later reads then see those values"; that is so for calcs, not for Python cells.
- Failure: `x = 1` (calc), A: `a = x * 2`, B: `b = a + 1`. Run: a = 2, b = 3. Change x to 2: both re-run, a = 4, b = 5; the worker holds a = 4. Change x back to 1: A and B are shown from their stored runs, a = 2, b = 3, and nothing runs. Now edit B to `b = a + 10` and press Run. B runs in the worker with a = 4 and shows b = 14 beside a = 2. The wrong result is also stored under the key of (B's source, A's hash for x = 1), so it is shown again on every reopen, on other computers, and in reports of that version.
- Confidence: the worker half is reproduced: `"<env>/bin/python" -B review/a/work/eng/worker_store.py <copy>/python` prints "1. A with x = 1: ['2']", "2. A with x = 2: ['4']", "3. B = a + 10, reading a from the worker: done ['14'] (the document shows a = 2, so b should be 12)". The engine half (that the app shows A from the store and sends B without running A) is read only; the test `review_a::a_python_cell_reads_the_upstream_value_the_document_shows` asserts it end to end and was not run.
- Fix: make the worker's values addressable by the run that made them. Either (a) send, with each name in `python_inputs`, the upstream cell's input hash, have the worker keep `STORE[name] = (hash, value)` and refuse a mismatch ("a is from another run"), and have the engine queue the upstream cell (ignoring its stored result) when a downstream cell must run and the worker doesn't hold that hash; or (b) pass upstream Python values as `Plain` whenever the upstream outcome came from the store, as values already travel between Python and Rust, and block when the value has no `Plain` form. (a) keeps arbitrary Python objects working.
- Test: the test named above; and a kernel test that a `run` naming an input with a different hash is an error.

### ENG-2 (high) After a reopen or a worker restart, a downstream Python cell cannot run, and Run doesn't help

- Where: as ENG-1; `app/src-tauri/src/session.rs:1473-1491` (`run_python`), `:1384-1407` (`latest_results` looks up stored results before queuing anything), `engine.rs:683-687` (`rerun` only forgets the memo).
- What: after reopening, A's outcome is read from the store and the worker is empty. An edited B (or a B whose own stored result is missing) runs and fails with "NameError: a hasn't been computed (its cell hasn't run)". Run on A, Run all and Restart all drop A's memo, look A up in the store again, find it, and do not run it. The way out is to edit A's source.
- Failure: the first edit to a downstream Python cell in a reopened document ends in a NameError that no Run button clears.
- Confidence: the worker's error is reproduced (step 4 of `worker_store.py`: "error a hasn't been computed (its cell hasn't run)"); that Run does not run A is read only (test `review_a::a_downstream_python_cell_runs_after_reopening`, not run).
- Fix: with ENG-1's fix (a), the engine queues A when B needs a value the worker lacks. Independently, see ENG-3.
- Test: the test named above.

### ENG-3 (high) Run on a cell that has a stored result doesn't run it

- Where: `app/src-tauri/src/session.rs:1473-1491` ("They run even if nothing changed"), `:1384-1391`, `app/src-tauri/src/stored.rs:50-77`.
- What: `run_python` approves the cells and drops their memo, then calls `latest_results`, which first flushes finished runs to the store and then looks up every missing cell there. The run just dropped is found again by its input hash and used; no job is queued.
- Failure: a cell that reads the clock, a random number, or anything the hash doesn't cover shows the first run's output however often Run is pressed, with the "stored result" marking. Together with ENG-2 it leaves no way to refill the worker.
- Confidence: read only (test `review_a::run_runs_a_cell_again`, with `random.random()`, not run).
- Fix: `Engine::rerun` records the ids as "must run"; `stored::evaluate` skips the lookup for those until they have run once.
- Test: the test named above.

### ENG-4 (high) A `format` statement applies to the whole document, and a second one breaks every calc

- Where: `app/src-tauri/src/engine.rs:899-908` (if any cell defines `format`, every calc reads it), the test `format_statements_apply_everywhere` (`engine.rs:1729-1736`); `crates/cruncha-graph/src/lib.rs` (a name defined twice breaks its readers).
- What: ADR-0034 §2 says "a `format = "…"` calc in the document applies from where it stands, as in Hurmet", and the calc-authoring skill says it "changes the places for the calcs after it" and suggests one "for a section that needs different precision". In the engine `format` is an ordinary name: every calc depends on its one definition, so it applies to calcs above it too, and two `format` calcs are a duplicate definition, which makes every calc in the document an error ("format has an error where it is defined").
- Failure: a user adds `format = "f2"` half-way down to round one section: the calcs above change as well. They add a second for the next section: every result in the document becomes an error.
- Confidence: read only for the engine (the tests `review_a::a_format_statement_applies_from_where_it_stands` and `review_a::two_format_statements_do_not_break_the_document` were not run); the existing test's name states the first half.
- Fix: treat `format` positionally in the engine: exempt it from the one-definition rule, and give each calc the nearest `format` above it in document order (the memo key already includes the value). Or, if "everywhere" is what the owner wants, say so in ADR-0034 and the skill and refuse a second one with a clear message.
- Test: the two tests named above.

### ENG-5 (medium) Python values keep the separators they were converted with

- Where: `app/src-tauri/src/engine.rs:700-714` (`values_of` builds each value's display with `self.opts`), `:939-944` (a change of separators clears `prepared` and `memo`, not `py_memo`).
- What: a value from a Python cell carries its typeset form from the moment its run was recorded. After the document's separator style changes, calcs are re-prepared, but the Python values' own forms, which calcs echo and the variable table shows, keep the old style until the cell runs again.
- Failure: in a document switched to `1.234,56`, a calc's echo shows a Python input as `1,234.56` beside results in the new style. ADR-0034's header note exists because such a mix can be misread by a factor of a thousand.
- Confidence: read only.
- Fix: on a separator change, rebuild `py_memo` values from their stored `Plain` (keep the `Plain` in `PyOutcome`).
- Test: an engine test: record a Python value 1234.5, change `numbers.separators`, and the calc echo shows `1.234,5`.

### ENG-6 (medium) Names unpacked from one calc ignore the number format

- Where: `crates/cruncha-eval/src/lib.rs:594` and `:626` (`let spec = "h15"` for each name of a multiple assignment).
- What: `A, I_x = beam["A", "Ix"] = !` gives each name a display built with `h15`, whatever the document's places. Later echoes of those names show up to 15 digits in a document set to two places.
- Confidence: read only.
- Fix: use the statement's format spec (`ctx_for(opts, format_spec)`), as single assignments do.
- Test: with `format = "f2"`, the echo of a name unpacked from a vector shows two places.

### ENG-7 (medium) The hash of a code cell does not cover the worker's own code

- Where: `app/src-tauri/src/engine.rs:1411` (`RESULT_FORMAT = 1`), `app/src-tauri/src/python.rs` (`env_label`: the lockfile).
- What: a stored result is reused when source, inputs, environment label and `RESULT_FORMAT` match. The worker package (`python/cruncha_worker/values.py`, `outputs.py`, the `cruncha` module with the unit registry) is not in the label; a change there relies on someone bumping `RESULT_FORMAT` by hand, as CLAUDE.md says. Nothing checks it.
- Failure: a fix to how a quantity is passed to Python ships without the bump; documents keep showing results computed with the old conversion, marked as current.
- Confidence: read only.
- Fix: include a hash of the worker package's sources (computed at build time) in the environment label, or add a test that fails when those files change without a `RESULT_FORMAT` or golden-hash change.
- Test: a build-script constant compared in a unit test with a recorded value beside `RESULT_FORMAT`.

### ENG-8 (low) The engine's header comment says Rust cells don't run

- Where: `app/src-tauri/src/engine.rs:15` ("Rust cells take part in the graph but don't run yet").
- Confidence: read only.
- Fix: correct the comment.
- Test: none.

### ENG-9 (low) A calc that reads its own name is not a cycle

- Where: `crates/cruncha-graph/src/lib.rs` `:138` (`ds[0] != i` when building dependencies).
- What: `x = x + 1 = ?` has no graph issue; the evaluator then reports "Variable x not found", which is true but doesn't say why.
- Confidence: read only.
- Fix: an issue "x is defined from itself".
- Test: a graph test.

## What held

- Every name a calc uses is in its `reads`, so the graph orders it and the memo key covers it: variables, subscripted and primed names, matrix indices, data-frame keys held in variables, names in piecewise conditions, `e` and `j` when the document defines them, and user functions called (with the functions those call, through `Value::calls`) (`names.txt`, 30 statements, run).
- The calc memo key includes the source, each read's value and the `format` value; a change of separators clears the memo; `what_if` puts the memo, the variables and the Python outcomes back (read).
- `py_input_hash` and `py_base_hash` length-prefix every field, sort and de-duplicate the inputs, and include the cell kind, the source and (input hash only) the environment label of the cell's own language; calc inputs enter as canonical `Plain` JSON, code-cell inputs as the upstream hash. Two different inputs cannot give one hash short of a SHA-256 collision (read).
- Nothing is queued for a past version, without the environment, or in an untrusted document; an edited cell waits for Run; a result from another environment is used only while the cell can't run here, and is labelled (read).
- An errored calc's value reaches a code cell as `Plain::Unsupported("error")` and blocks it; it is never passed as a value (read, `exchange.rs:352-357`).
- Graph: a name defined twice breaks both definers and their readers; a cycle marks every cell in it; use above definition is a lint only; the order is stable (read).

## Not reached

- Running the six tests in `review_a.rs` (see Method), and `cargo test -p cruncha-app` and `-p cruncha-graph` themselves.
- The intermittent failure of `agents_read_archived_snapshots_and_the_save_log`: not looked at.
- Rust cells end to end (`cruncha-kernel-rs`), and values passed between Python and Rust.
- `stored::retain_after_prune` on a real document; the 16-round limit in `stored::evaluate` with a deep Python → calc → Python chain.
- The golden hash tests for `py_input_hash` and `py_base_hash` (read as existing, not run).
- Interrupts, timeouts and worker crashes during a run, and what the memo holds afterwards.
- `Graph::affected` (it has no caller in the engine that this reviewer found).

## Runs

None. The app crate's test build was started twice and stopped by this reviewer: in the store build's target directory it began compiling Arrow and DataFusion again (the app's feature set differs), which at this machine's load meant another 40 minutes or more. The six tests in `review_a.rs` are therefore unrun; none of them has even been compiled, so a compile error in the test module is possible and would need a small fix before they say anything.
