# ADR conformance, Reviewer B's areas (ADR-0032)

- **Revision:** 828c1cc (main).
- **Scope:** ADR-0005, 0006, 0008, 0009, 0012, 0016, 0017, 0020, 0024, 0029, 0030, and the
  editor and agent parts of 0031: each action item's tick, and each decision my areas test.
- **Method.** Each ADR's Action Items read against the code and against the probes and tests
  of `b1`–`b5` (their IDs are cited; reproduction commands are there). "Held" means I checked
  it by a run or by reading the code named; "not checked" means neither.
- **Counts:** 12 ADRs; 47 action items looked at; 4 ticks that are not (or not fully) true;
  9 decisions the code doesn't keep. IDs are `ADR-<nnnn>-<n>` (n is my running number, not the
  item's).

## Summary table

| ADR | Ticked items true? | Decisions kept? | Findings |
| --- | --- | --- | --- |
| 0005 Python worker | 1, 5 yes; 2 yes for macOS as worded | sandbox: reads, writes, network, processes kept; "cell that runs too long … killed" not in the app | ADR-0005-1, -2, -3 |
| 0006 Rust cells | 1, 2 yes as built | "no files, environment or network" not kept at compile time | ADR-0006-1 |
| 0008 Tauri shell | yes | yes | none |
| 0009 Agents | 1–5 yes | "every agent action is mediated by the engine" kept for the built-in agent only | ADR-0009-1 |
| 0012 Svelte | yes (`npm run check` and `npm test` clean) | yes | none |
| 0016 Proposals | 1–5 yes (2 and 3 by reading and by two session tests) | yes | none (AGENT-5 is UI) |
| 0017 Figures | 1–7 yes; 4's sanitizer weaker than described | allowlist and cap kept for fresh runs, not for stored ones | ADR-0017-1, -2 |
| 0020 Figure frames | yes | yes | none |
| 0024 Tabs, clipboard | 1–4, 6 yes; 3's per-tab editor state has a hole; 5 honestly unticked | "a save never lands in another tab's" not kept | ADR-0024-1, -2 |
| 0029 Debug log | 1, 2, 4–6 yes; 3 honestly unticked | privacy rule not kept for commit lines | ADR-0029-1 |
| 0030 Windows | 1–3 not run; 4 not fully true; 5, 6 honestly unticked | read only | ADR-0030-1 |
| 0031 Images (editor, agents) | 4, 5, 8, 10–13 yes as far as read and the maths tested | §9 "agents can't add images" kept | ADR-0031-1 |

## Findings

### ADR-0005-1 (high) "Never run a document's code … without trust" is kept by id, not by content

- Decision: ADR-0005 and CLAUDE.md: code runs only in documents this computer trusts; an
  edited cell waits for Run.
- Code: trust is the manifest id; every code cell present at open is approved. A changed copy
  of a trusted document runs its new cells at open. See SBX-1.

### ADR-0005-2 (high) A cell that doesn't stop is never killed in the app

- Decision: design 02 §3.3 and the crate's contract: interrupt, then kill.
- Code: the app sets no timeout and Stop never kills; Restart, Close and Quit can wait for
  ever. See SBX-2. Action item 2's tick is about the sandbox and stands.

### ADR-0005-3 (medium) The sandbox as built lets the environment and file metadata through, and shares its scratch folder

- Decision: item 2: "reads only the environment, the worker package and system libraries and
  fonts; writes only a scratch directory; no network or subprocesses".
- Code: all four held under 28 probes. Not said and not kept in spirit: the app's environment
  variables reach the cell (SBX-4), `stat` works on every path (SBX-7), one scratch folder
  serves every document and is never removed (SBX-5). "Seccomp on Linux remains" is recorded;
  the app gives no sign of it (PLAT-1).

### ADR-0006-1 (critical) "An empty WASI context denies files, environment and network" is true of the run, not of the build

- Decision: item 1's result, and the banner the app shows.
- Code: the cell's source is compiled by cargo as the user; `include_str!` and `option_env!`
  bring host files and variables into the cell's value. See SBX-3. Item 3 (a crate allowlist)
  is unticked and is not the cause: no extra crate is needed.

### ADR-0009-1 (high) "Every agent action is mediated by the engine" holds for one of five agents

- Decision: ADR-0009 Consequences; CLAUDE.md "agents touch a document only through `cruncha-mcp`".
- Code: the four adapter agents keep their own file and shell tools behind a permission
  prompt the user can grant, once or always. Item 3 says prompts are "marked when a tool acts
  outside the document", which is accurate and is the gap. See AGENT-1.

### ADR-0017-1 (medium) The MIME allowlist and the 8 MB cap don't apply to stored results

- Decision: item 2 ("MIME allowlist, 8 MB cap"), CLAUDE.md "at most 8 MB".
- Code: `parse_run` applies both to a fresh run (held under a hostile cell); `outcome_of`
  deserializes a stored run's outputs unchecked. The page's `canDraw` and sanitizer still
  apply. See SBX-6.

### ADR-0017-2 (medium) Item 4's sanitizer doesn't do what CLAUDE.md says of it

- Decision: "no `config`, no links, data-URI images only".
- Code: `config` is dropped; links and `javascript:` survive nesting; `image` traces' URLs are
  untouched. Contained by the frame. See SBX-8.

### ADR-0024-1 (critical) A save can land in another tab's document

- Decision: §2 and the `DocSync` comment "so a save never lands in another tab's"; item 3
  "per-tab editor state".
- Code: one DocSync and one view for all tabs; the document id is read when the commit is
  sent. A keystroke during a tab switch is committed into the other document. See UI-1; UI-2
  for the stash showing unsaved edits as saved.

### ADR-0024-2 (low) Item 5 is unticked and says "mostly done"; what remains isn't in `docs/TODO.md`'s terms I could check

- I did not read `docs/TODO.md`. The code has `documents`, `document` on every tool,
  `propose_copy` with `rename`, badges for background tabs and conversations per tab; the
  ADR's own note should say what is left.

### ADR-0029-1 (medium) The privacy rule is broken by the commit line

- Decision: "the log has no document contents (no sources, values or prose)"; item 1 ticks
  "tests for … the privacy filter".
- Code: `redact` masks secrets; nothing masks contents, and `Session::commit` logs the commit
  message, which the editor builds from a calc's source. See AGENT-2. Item 3 (operation lines)
  is unticked, correctly.

### ADR-0030-1 (low) Item 4 is ticked; three later key labels skip `keys()`

- See PLAT-3. Items 1–3 I could not run; item 3's claim that the sandbox test passes on
  Windows CI was not checked. Items 5 and 6 are open and listed as such (PLAT-4 is item 6).

### ADR-0031-1 (low) Items 4 and 11–13: what I tested held; three things beside them

- Held: the crop, turn, mirror, free-angle and annotation maths (property tests in
  `app/src/reviewb/imagemath.test.ts`); image rows keep one cell and unique ids; agents can
  change only caption, alt, width and crop, and can't add an image by any Markdown route, by
  copy or by template (B4 "What held"); asset names are checked before they are paths; SVG is
  drawn only as pixels.
- Beside the items: a dragged image re-keys every block below where it lands (UI-7); an image
  copied from a document that is then closed pastes as "missing" without a word (UI-11); an
  async import finishes into whichever tab is showing (UI-9); the three key labels (PLAT-3).

## Ticks that are not true as written

1. ADR-0030 item 4 ("shortcut labels per platform"): three labels since (PLAT-3).
2. ADR-0017 item 4 ("sanitizer"): present, weaker than its description (SBX-8).
3. ADR-0024 item 3 ("per-tab editor state"): present, with UI-1 and UI-2.
4. ADR-0029 item 1 ("the privacy filter"): the filter is for secrets; the privacy decision
   covers contents too (AGENT-2).

## Not reached

- ADR-0008 and ADR-0012 beyond their two and three items (nothing to test).
- ADR-0016's crash recovery between the accept commit and the status row, and prune of decided
  proposals (the store; Reviewer A).
- ADR-0031 items 1–3, 6, 7, 9 (store, prose, backend import, report, reload, measurements):
  Reviewer A's side or not in my brief; items 5 and 10 only through the maths.
- ADR-0030 on a Windows machine.
- `docs/TODO.md` against the unticked items (ADR-0005 3 and 4, ADR-0006 3, ADR-0024 5,
  ADR-0029 3, ADR-0030 5 and 6).
