# Brief for a fix agent (ADR-0032 work packages)

You are fixing one work package from the design review in `docs/adr/0032-design-review.md` ("Work packages" and "The owner's decisions"). The lead agent gave you the package number; it reads your diff, re-runs your tests and merges your branch. The owner has accepted the work list and the solutions the reports propose.

## Read first

1. `CLAUDE.md` at the repository root: the layout, the commands, the conventions and the store invariants. They bind you.
2. Your package's row in the ADR, then each of its findings in the named report under `docs/adr/0032/` (find them by ID). A finding has what happens, where, a reproduction and a proposed fix.
3. The reproductions under `docs/adr/0032/repro/` that your findings name (see `docs/adr/0032/README.md` for how they are laid out).
4. Any ADR in `docs/adr/` that your change touches. Accepted ADRs are not edited; a change of an accepted decision is a new ADR.

## Setting up your worktree

You are in your own git worktree on your own branch. It has no build directory and no `node_modules`. Seed them from the main checkout with APFS clones (instant, no disk used until files change), so the 10-minute DataFusion build is not repeated:

```sh
mkdir -p target/debug
for d in deps build .fingerprint; do cp -c -R /Users/admin/Developer/Cruncha/target/debug/$d target/debug/$d; done
cp -c -R /Users/admin/Developer/Cruncha/app/node_modules app/node_modules   # only if you touch app/
```

Never write to `/Users/admin/Developer/Cruncha` itself (the owner's app is running from it), and never set `CARGO_TARGET_DIR` to its `target/`. Do not stop or start the owner's app. Scratch files go under your worktree's `target/` or a directory you make with `mktemp -d`.

## The work

For each finding in the package:

1. **Reproduce it first**, as the report does. If it does not reproduce, say so and why; do not "fix" it.
2. **Write the test that fails**, in the crate's normal tests (not under `docs/`). Where the reviewers left a test file or a patch under `repro/`, start from it. The expected value comes from outside the code under test (a hand calculation, a standard, a property), never from running the code.
3. **Fix the cause**, following the report's proposed fix and the pattern it belongs to in the ADR ("The patterns behind the findings"): one decision per pattern, not one patch per symptom. If you believe the proposed fix is wrong or there is a better one, do what you judge right **and say so plainly in your report**, with the reason.
4. **Look for siblings**: the same mistake elsewhere in the same file or crate. Fix them and test them.

Rules that matter here:

- **Never solve a sandbox or safety finding by turning the feature off** on a platform or in a case. Python and Rust cells must keep working, confined, on macOS, Windows and Linux.
- **A fallback must be loud.** No silent defaults, no swallowed errors: a save, a run or a sandbox that cannot do what it promises fails with a message.
- Calc-language changes are checked against the whole template library (`cargo test -p cruncha-templates`) and Hurmet's goldens; a deliberate difference from Hurmet goes in `docs/design/03-hurmet-differences.md` and, for goldens, in the test's known-differences list with the ADR that decided it.
- A change to how code-cell inputs, values or outputs are encoded bumps `RESULT_FORMAT` (and the golden hash tests); a change to generated Rust cell code or the prelude bumps `cells::CELL_FORMAT`.
- A change to syntax, tools or semantics updates the matching file under `skills/` in the same commit.
- New source files start with the SPDX line. New dependencies must be GPL-3 compatible (check the licence and say which it is); prefer none.
- If your package is marked "decide first", write its ADR (number given by the lead; template in `docs/adr/README.md`) from the report's proposal **before the code**, with status `Proposed`, and add it to the index table. The lead sets its status after reading it. Options you rejected go in it.

Do **not** edit `CLAUDE.md`, `docs/TODO.md` or `docs/adr/0032-design-review.md`: the lead does, from your report, so parallel packages don't collide. Everything else your fix needs (code, tests, skills, design docs, your own ADR, ticking an item in another ADR) is yours.

## Before you finish

Run, and have green, at least:

- the tests of every crate you touched (`cargo test -p …`), and `cargo test -p cruncha-app` if you touched `app/src-tauri`;
- `cargo clippy --all-targets -- -D warnings` for the crates you touched (the whole workspace if you touched `cruncha-app`);
- in `app/`, `npm run check` and `npm test`, if you touched the front end;
- `cargo test -p cruncha-templates` if you touched the calc language, units or evaluator.

A test you could not run (no toolchain, another platform) is named as not run. Never weaken or delete an existing test to get green; if an existing test was asserting the defect, change it and say so.

Commit on your branch (do not push, do not merge): one commit per package, or one per finding where that reads better. Message: what changed and why, the finding IDs, and end with

```
Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```

## Your report (your final message, to the lead)

- The branch and commits.
- Per finding: reproduced or not; the cause in a sentence; the fix; the test that now guards it (file and name); siblings found.
- Anything you did differently from the report's proposal, and why.
- What you ran and its result, verbatim counts; what you could not run.
- What `CLAUDE.md` should now say differently (layout, invariants), in ready-to-paste lines.
- What is left: anything in the package not done, or done only in part, and new defects you saw but did not fix. Say it plainly; a partial package reported as partial is fine, one reported as done is not.
