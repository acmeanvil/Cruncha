# ADR-0038: Trust is bound to the code it was given for; Stop always stops, and nothing waits on a running cell under the session lock

**Status:** Accepted (2026-11-30, by the owner, as written)
**Date:** 2026-11-29
**Deciders:** acmeanvil

## Context

The design review (ADR-0032, [`b3-sandboxes.md`](0032/b3-sandboxes.md), package 9) found two high-severity gaps in how a document's code is allowed to run and how it is stopped:

- **SBX-1. Trust follows the document's id.** `Prefs.trusted` held manifest ids. At open, every Python and Rust cell of a trusted document was approved (`session.rs` `opened` → `Engine::approve`) and ran unless a stored result matched. The id lives inside the folder, so every copy carries it: a document sent for checking that comes back with one more cell, a copy from a shared drive, a file replaced on disk, an older version restored. The reviewer's session test opened such a copy and the added cell ran before anything was drawn. The rule "an edited cell runs only on Run" covered edits made in this session, not edits made elsewhere. A sibling in the engine: `may_run` also accepted a cell whose source matched a *stored result*, and anyone with the document can write `results/` rows, so a planted row made new code run by itself when its inputs changed.
- **SBX-2, PLAT-2, UX-5. Stop is one interrupt.** ■ Stop sent SIGINT (on Windows an `interrupt` message, read by a Python thread) once. A cell that sets `SIG_IGN`, catches `KeyboardInterrupt` in a loop, or is inside a C call that doesn't check signals (`sum(range(10**13))`, a large `numpy.linalg` call, a catastrophic regular expression; on Windows any call holding the GIL, so the message isn't even read) kept running. The run loop held the runner's lock while it waited; ↻ Restart, closing the tab and quitting all waited for that lock **inside a Tauri command holding the session lock**, so every other command, saves included, queued behind them: the window was alive and nothing worked. The reviewer's session test: 8 s after Stop pressed twice the cell still ran; Restart and Close were still waiting after 10 s.
- **UX-4.** The banner offered one button, "Trust and run", for two decisions (run this document now; trust it for good), said "Python cells run with your permissions, like any program" (true only on Linux; on macOS and Windows the worker is sandboxed), gave no count of the cells and no way to look first.

The review's pattern 4 decides the shape of the first: *whatever stands for content carries a hash of it, and the check happens at the point of use*. Pattern 5 decides the second: *the boundary is the life of the code (compile, run, stop, output)*. The owner accepted the report's proposals (ADR-0032, "The owner's decisions").

## Decision

### 1. What trust follows

**Trust is bound to the code it was given for.** A document can be *trusted* on this computer (as before, `Prefs.trusted`, by id: the Settings page lists and forgets them), and a trusted document runs on its own **only code this computer approved for it**.

- **What is hashed: each code cell's code, separately.** `trusted_code::code_hash(kind, source)`: SHA-256 (64 hex digits) over a tag (`cruncha-trusted-code/1`), the cell's kind and its source, length-prefixed. Not the cell's id, its place or the document's other cells: the same code is the same code, a moved or duplicated cell isn't new, and one changed cell among fifty asks about one. Calc values a cell reads are data and aren't hashed; Python and Rust inputs are checked by package 6's input hashes.
- **Where it is kept: on this computer, never in the document.** `trusted-code.json` beside `preferences.json`: `{version: 1, documents: {<id>: [hash, …]}}`, newest last, at most 1,000 per document (the oldest go first; a code whose hash has gone asks again). Written atomically (temporary file and rename). Not in `Prefs` itself because the page reads and writes `Prefs` (`get_prefs`/`set_prefs`) and has no use for hashes; `ran_here.rs` keeps its digests beside it the same way. An unreadable file approves nothing and is logged.
- **When code is approved** (its hash added for a trusted document):
  - the document was created here (new or sample): all its code;
  - **Always trust this document**: all its code as it is now;
  - **Run** on a cell (or ▶ Run code): that cell's code. Run is the approval; it was already the rule that an edited cell runs only on Run.
- **When code runs on its own:** the engine's approved set (`Engine::approved`, now a set of code hashes rather than id → source) is seeded at open from `trusted-code.json` for a trusted document; a cell runs by itself only when its code's hash is in the set. A stored result is never an approval (the `may_run` sibling is removed). Everything else that held before holds: an untrusted document runs nothing; past versions run nothing; stored results are shown as data without trust.
- **What waits for Run** (state `edited`, with the note "new or changed since this document last ran on this computer: read it, then Run to approve it"), and is listed by the page: a code cell whose code isn't approved when the document is **opened** (a changed copy, a file replaced on disk, a synced folder), **restored** to another version (restore no longer approves the restored sources; code this computer ran before is in the set and runs), or added by an **accepted proposal** (it already waited for Run; now it is listed too).
- **What the user sees.**
  - *An untrusted document with code:* "This document has N code cells that haven't run on this computer." Then the truth about the sandbox for the platform: "Python and Rust cells run in a sandbox: they can't read your files, use the network or start programs. They can still produce wrong numbers and use your computer's time" on macOS and Windows; on Linux, where package 17 hasn't landed, "Python cells run with your permissions, like any program" (Rust cells refuse to build there). The cells are listed (kind, first line), each a link that scrolls to it, and the choices are **Run this time** (approves the code for this session only; nothing is remembered and the next open asks again) and **Always trust this document** (trusts it and approves its current code).
  - *A trusted document with code it hasn't approved:* "N code cells are new or changed since this document last ran on this computer", the same list, and **Run them** (Run on those cells, which approves them). The rest of the document runs as before.
- **The user's own edits.** Editing a code cell in the app does not ask anything: the cell is `edited · Run to update`, as before; Run runs it and approves the new code, so the next open runs it without asking. A cell typed and never run shows as new or changed at the next open, which is true. A cell edited back to code that was approved before runs on its own again.
- **Migration.** A `Prefs.trusted` entry written before this ADR has no `trusted-code.json` entry, so none of its code is approved: the first open after the upgrade lists every code cell and offers **Run them** once. It never becomes "trusted for any content". Nothing in the document changes; no format bump.
- **Rejected for now:** comparing the path with `trusted_paths` and asking again when a trusted id turns up elsewhere (the report's second proposal). With code hashes, where the folder is doesn't change what runs: the same code is approved anywhere, and different code asks anywhere. `trusted_paths` stays what it was, the Settings page's "last opened at".

### 2. What Stop guarantees

**■ Stop always stops, within 3 s, on every platform.**

- **Python.** Stop interrupts the running cell (SIGINT on Unix, an `interrupt` message on Windows, as before). If the same run is still going **3 s** later (`python::STOP_GRACE`), the worker process is killed (`Interrupter::kill`: SIGKILL on Unix; `TerminateProcess` on the `--py-sandbox` launcher on Windows, whose Job Object has `KILL_ON_JOB_CLOSE`, so the worker and anything it started die with it, ADR-0030). Why 3 s: an interruptible cell stops in well under a second (the review measured 0.8 s including cleanup); 3 s leaves room for `finally` blocks and for library calls that check for signals between chunks, and is short enough that Stop is seen to work before the user reaches for Force Quit. It is the kernel's existing grace period (`Config::kill_after`) for timeouts and shutdown.
- **After a kill the engine knows the worker holds nothing.** The cell shows *stopped* with the reason: "the cell didn't respond to Stop within 3 s, so Python was restarted; values from other Python cells are recomputed when a cell needs them". The engine's `held` map is cleared (`Engine::python_lost`), and package 6's refill does the rest: a cell that reads another Python cell's value makes that cell run again first. What the document shows stays; nothing reruns at once.
- **A cell can't make the next one unstoppable.** The worker restores the default SIGINT handler and unblocks SIGINT after every cell (a cell may set `SIG_IGN` for itself; Stop then kills its worker).
- **Rust.** Stop (`Cells::stop`, `Runtime::stop`) advances wasmtime's epoch; the cell traps at its next check (loop back-edges and function entries). A host call never reaches a check, and the one blocking call an empty WASI context leaves is a sleep (`std::thread::sleep` → `wasi:clocks/monotonic-clock` `subscribe-duration` + `poll`): measured here, a stopped cell asleep for 20 s ended only when its sleep did. So the runtime replaces the clock's two subscriptions with a sleep Stop wakes (a `Pollable` that waits on the deadline or a stop signal); woken, the cell traps at its next check. A sleep nobody stops still lasts as long as it asked. A tight loop, a growing allocation and a sleep each end within 0.1 s of Stop (`crates/cruncha-kernel-rs/tests/stop.rs`). A cell Stop catches while it is still being *built* doesn't start when the build ends (the build itself finishes, ADR-0037, off the session lock).
- **A cell caught between "running" and the worker.** The page is told a cell is running before the worker has it (a worker may be starting). A run begins only after checking, under the same lock Stop and Restart look at, that nothing stopped it; one they caught first shows "stopped before it started".
- **Nothing waits on a running cell while holding the session lock.** Each worker (runner, scanner) can be killed without its lock: the kernel's killer is kept beside the slot and cleared, under its own lock, before the process is dropped or reaped, so a kill never reaches a recycled process id.
  - ↻ **Restart** kills a running cell's worker at once (the user asked for a new worker; its cell shows "stopped by Restart"), waits at most 2 s (`RELEASE_WAIT`) for the run loop to let go, and returns. A cell the user stopped keeps its stopped outcome and runs again only on Run, so Restart doesn't restart a cell that never ends.
  - **Close tab, Close window, Quit** (`close_tab` → `Python::shutdown`): an idle worker is shut down politely; a busy one is killed at once; each waits at most 2 s. A worker the loop still holds (a Rust build) ends when the loop does.
  - Bound: Restart and Close return within 3 s of being pressed whatever a cell is doing; the tests (`app/src-tauri/src/stop_tests.rs`, a cell that ignores SIGINT) allow 5 s and measured 0.01 s for Restart, 0.02 s for Close and 0.03 s for Quit with stuck cells in two documents; Stop killed each of the three unstoppable cells (SIGINT ignored, `KeyboardInterrupt` swallowed, `sum(range(10**15))`) at 3.0 s.
- **The worker can't make the app allocate what it announces.** A frame is read as its bytes arrive (at most 1 MiB reserved up front), so a header announcing 2 GiB costs nothing until Stop kills the worker. Frame and value limits stay package 10's (SBX-6).
- **No default cell timeout.** A long fit or optimisation is legitimate; with Stop reliable there is no need to cut runs off.

## Options Considered

### Trust: A. Per-cell code hashes kept on this computer (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Small: one file of hashes, the engine's approved map becomes a set of hashes |
| Cost | A SHA-256 per code cell per evaluation (microseconds) |
| Scalability | 1,000 hashes per document, 64 KB |
| Team familiarity | The same shape as `ran_here.rs` |

**Pros:** asks about exactly the code that changed; the user's own Run approves; no format change. **Cons:** a document's first open after the upgrade asks once.

### Trust: B. One hash over the set of the document's code

**Pros:** one value per document. **Cons:** any change, including the user's own unrun edit, asks about the whole document again; can't say which cells changed.

### Trust: C. Keep the id, compare the path and the commit actors

**Pros:** no hashing. **Cons:** `cruncha.actor` is whatever the writer put there, and a copy can sit at the trusted path (a synced folder, a file replaced on disk): identity again where content should be checked (pattern 4).

### Trust: D. Sign the document's code

**Pros:** could carry trust between computers. **Cons:** keys, a format change, and no one to sign for; the question here is what *this* computer approved.

### Stop: A. Interrupt, then kill after a grace period; nothing waits under the lock (chosen)

**Pros:** works for every way a cell can hang, on every platform; uses the kernel's existing kill. **Cons:** a killed worker loses every value it held (recomputed when needed).

### Stop: B. A default cell timeout (an hour, as Rust has)

**Pros:** bounds a run nobody is watching. **Cons:** cuts off legitimate long runs, and doesn't make Stop or Restart work any sooner.

### Stop: C. Run each cell in its own process

**Pros:** a kill loses only that cell. **Cons:** values between cells would cross processes (copies, pickling), a start-up per cell (about 150 ms with NumPy), a large change for little gain over A.

## Trade-off Analysis

Per-cell hashes put the question where the risk is: new code. A changed copy, a restore or a proposal asks about the cells that changed and nothing else, and the user's own work keeps flowing because Run, which they press anyway, is the approval. The cost is one extra confirmation per document after the upgrade, which is the honest answer for trust that was given to an id.

For Stop, a kill after a grace period is the only thing that reaches every case (`SIG_IGN`, a caught interrupt, a C call, a held GIL on Windows); the price, the other cells' values, is the price Restart already had, and package 6's refill makes it cheap.

## Consequences

- A changed copy of a trusted document opens with its new code waiting, listed in the banner; nothing runs until Run.
- Settings → Trusted documents → Forget also forgets the document's approved code.
- `Prefs.trusted` still says which documents are trusted; `trusted-code.json` says which code. Agents' `documents` tool still reports `can_run` by `Prefs.trusted`.
- ■ Stop is always enabled while code runs and always ends the cell within 3 s; Restart, Close and Quit never hang on a cell.
- The worker's sources change (the SIGINT restore), so its label changes (ENG-7) and stored results show as from another environment until rerun; `RESULT_FORMAT` is unchanged.

## Action Items

1. [x] `trusted_code.rs`: per-document code hashes in `trusted-code.json`; `Engine::approved` a set of code hashes; `may_run` by approval only.
2. [x] Open, restore and accepted proposals mark unapproved code (`Engine::mark_unvetted`); `PythonStatus.unvetted`; the note on such cells.
3. [x] `trust_document(remember)`: Run this time / Always trust; Run in a trusted document remembers its code.
4. [x] The banner (UX-4): per-platform sandbox text, the list of cells with links, the two choices; "Run them" for a trusted document.
5. [x] Stop escalates to a kill after 3 s; the cell's message; `Engine::python_lost`; Restart and Close kill without waiting under the session lock (`python.rs`).
6. [x] The worker restores SIGINT after each cell; frames read as they arrive.
7. [x] Tests: a changed copy waits for Run and the user's own edit doesn't ask (`trust_tests.rs`); a cell ignoring SIGINT and a C-level loop are killed after the grace period, refill after the kill, Restart and Close return within the bound (`stop_tests.rs`); Rust stop cases (`cruncha-kernel-rs/tests/stop.rs`).
8. [ ] Windows: CI's `windows` job runs `stop_tests.rs` (the kill path on Windows is `TerminateProcess` on the launcher, whose Job Object takes the worker with it; written against `sandbox::windows`, not run here), including PLAT-2's GIL-holding regular expression `re.match(r'(a+)+$', 'a'*40 + 'b')`, which on macOS stops within the bound (`a_cell_that_ignores_stop_is_killed_after_the_grace_period`).
