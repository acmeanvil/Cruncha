# ADR-0032 design review of Cruncha: rules for both reviewers

You are one of two reviewers in a design review of Cruncha (an engineering calculation and
report tool: unit-aware calcs, Python and Rust cells, a versioned document store, Typst
reports, an agent interface). A lead agent wrote this brief, will re-run every critical finding
you report, and will merge your reports. The process is ADR-0032: read
`docs/adr/0032-design-review.md` in your copy first (§2 areas, §3 the finding format and
severities), then `CLAUDE.md` (layout, commands, and the invariants: "Store invariants (do not
break)" is a checklist of promises to test).

## The revision and your copy

- Revision under review: **828c1cc** (main). Name it in every report.
- Your own copy of the repository is given below. Work **only** there and in your work folder.
- **Never** read-write, commit to, or run builds in `<owner's working tree>` (the owner's
  working tree; their app is running from it). Never push anywhere. Never edit your copy's
  tracked files to "fix" something: you are read-only on the code. Temporary test files and
  scripts are fine in your copy if a test must live inside a crate; list every one in the report
  and prefer your work folder.
- Build with your own target directory: prefix cargo with
  `CARGO_TARGET_DIR=<your work folder>/target`. The first build compiles DataFusion and takes
  10 to 15 minutes; start it early (e.g. `cargo test -p cruncha-store --no-run`) and read code
  while it runs. Rust on PATH is Homebrew's. Do not `brew install` anything.
- The owner's app data is `~/Library/Application Support/io.github.acmeanvil.cruncha`. You may
  **read** the Python environment and Rust toolchain there (tests use them). Never write there,
  never touch `preferences.json`, never start the GUI app (it would share that data), never kill
  a process you didn't start.
- Do not open any file named `EUC-EAR signed*.pdf`. Material under
  `/Volumes/data/nate/Engineering Info` (if mounted; it may not be) is copyrighted reference
  material: you may read it to check an equation and cite it (work, edition, clause), never copy
  its text or tables into a report.
- Run any Python on downloaded content with `-I`.

## What a report is

One Markdown file per area in `docs/adr/0032/`, named as below. **Write each area's report as you
finish that area**, so finished work survives if you run out of room. Each report starts with:
scope, method (what you ran, what you only read), the machine, the revision, and counts by
severity. Measurements go in a table. Each finding uses exactly the form in ADR-0032 §3:

```markdown
### STORE-3 (high) One-line statement of the defect

- Where: `path/from/repo/root.rs:120-140`
- What: what the code does, and what it should do (name the ADR or invariant it breaks).
- Failure: a concrete case a user meets, and what they see.
- Confidence: reproduced (script `<path in your work folder>`, the output quoted) | read only.
- Fix: the change, specific enough to start on; alternatives if the owner must choose.
- Test: the test that fails now and passes after the fix.
```

- Severities are ADR-0032 §3's (critical: a wrong result shown as right, lost or corrupted work,
  a sandbox or auth escape; high; medium; low). Be strict: a critical must be **reproduced**, with
  a script the lead can re-run by one command, quoted in the finding.
- "Read only" findings are leads, and welcome; say so plainly.
- A finding must be real: check the line numbers, re-read the code path, and try to disprove it
  before writing it down. A wrong finding costs more than a missed one.
- Also write **what held**: promises you tested and found kept, in a short list per area. It says
  where not to spend time.
- End each report with **Not reached**: files and behaviours in the area you did not look at.
- Don't pad. No praise, no restating the design. Plain words, complete sentences.

## Depth

Areas are in priority order: the first are those where a defect gives a wrong number or loses
work. Go deep there (run things, write small tests and scripts, compare with hand calculations)
before moving on, and say in "Not reached" what the later areas lost.

## Already known (don't re-report as new; do dig further if you find more)

- `agents_read_archived_snapshots_and_the_save_log` (cruncha-app) has failed intermittently.
  Nobody has found why. If your area touches it, find the cause.
- Fixed just before this revision: new image, rule and page-break blocks were never saved
  (`app/src/lib/editor/sync.ts` `isEmpty`). Look for the same pattern elsewhere: code that
  treats "no content" or "no text" as "nothing to do".
- Spike S8 (`docs/spikes/S8-images.md`) measured a 300-image document; ADR-0031 was built in
  one day (2026-11-28) and is the least-settled code in the tree.

## When you finish

After the area reports, write `<prefix>-adr-conformance.md` (each ADR your areas implement,
action item by action item: is each "done" tick true, is each decision kept; IDs
`ADR-<nnnn>-<n>`) and `<prefix>-docs.md` (does CLAUDE.md, `skills/`, the design docs say what
the code does; IDs `DOC-<n>`).

Your final message to the lead (it is all the lead sees besides the files): the report files
written; counts by area and severity; every critical and high finding as one line each with its
ID and how to re-run it; what you did not reach; anything you want the lead to check.
