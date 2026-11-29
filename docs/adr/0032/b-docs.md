# Docs and skills against the code, Reviewer B's areas (ADR-0032)

- **Revision:** 828c1cc (main).
- **Scope:** CLAUDE.md's app, code-cell and agent sections and invariants; `skills/cruncha-core`,
  `skills/cruncha-code-cells`, `skills/cruncha-calc-review` (skimmed); the text the app itself
  shows about trust, sandboxes and agents (it is documentation the user reads first).
- **Method.** Read the documents beside the code read for B1–B5. Each item cites the test or
  finding that shows the difference; nothing was run for this report alone.
- **Counts:** high 0, medium 5, low 6 (DOC-1 … DOC-11). The medium ones are statements a
  reader would rely on for safety.

## Findings

### DOC-1 (medium) CLAUDE.md and the skill say Rust cells have no files; their source is compiled on the host, where it can read any file

- Where: CLAUDE.md "Rust cells … run in wasmtime with an empty WASI context";
  `skills/cruncha-code-cells/SKILL.md:104` ("compiled to WebAssembly and run sandboxed, with no
  files, network or clock"); `app/src/App.svelte:704` (the setup banner: "Cells run sandboxed,
  with no access to files or the network").
- What: true of the run, not of the build (`include_str!`, `option_env!`; SBX-3 in
  `b3-sandboxes.md`). Until SBX-3 is fixed the three texts should say "run sandboxed; compiled
  on this computer with your permissions".
- Fix: fix SBX-3, or change the three sentences. Test: none (text).

### DOC-2 (medium) "Agents touch a document only through `cruncha-mcp`" is true of the built-in agent only

- Where: CLAUDE.md, Store invariants; `crates/cruncha-acp/src/lib.rs:3-5`;
  `skills/cruncha-core/SKILL.md:66` ("don't create files or run commands there").
- What: Claude Code, Codex, Gemini CLI and Qwen Code keep their own file and shell tools; the
  skill asks them not to use them, which is an instruction, not a guarantee (AGENT-1).
- Fix: reword the invariant to what is enforced, and say what isn't.

### DOC-3 (medium) The agent panel's first sentence says agents can't change the document

- Where: `app/src/lib/AgentPanel.svelte:329-334`.
- What: "It can't change the document yet: it explains, reviews and suggests, and you make the
  changes." Proposals (ADR-0016) exist. (UX-7.)
- Fix: the sentence in UX-7.

### DOC-4 (medium) The trust banner says Python runs "with your permissions, like any program"

- Where: `app/src/App.svelte:710`.
- What: on macOS and Windows the worker is sandboxed (CLAUDE.md, ADR-0005, ADR-0030); the
  sentence describes Linux only. For Rust the banner says "run sandboxed", which SBX-3
  qualifies. The two sentences are each wrong in the other's direction. (UX-4.)
- Fix: per-platform text from one place (`python_status` can carry `sandboxed: bool`).

### DOC-5 (medium) The skill says code that ignores Stop "gets the worker restarted"; in the app nothing restarts it

- Where: `skills/cruncha-code-cells/SKILL.md:46`; `app/src-tauri/src/python.rs:67,196-204`.
- What: the kernel can kill after a timeout, but the app runs cells with no timeout and Stop is
  one interrupt (SBX-2). CLAUDE.md's layout line "Kernel (… run with timeout, interrupt/kill …)"
  is true of the crate and reads as if the app used it.
- Fix: fix SBX-2; the sentence then becomes true.

### DOC-6 (low) "Specs are sanitized … (no `config`, no links, data-URI images only)" overstates the sanitizer

- Where: CLAUDE.md, Interactive figures; `app/src/lib/editor/figures.ts:25-48`.
- What: nested markup leaves a link and a `javascript:` URL in the spec, and an `image` trace's
  `source` URL isn't looked at (SBX-8). The frame's sandbox and CSP are what hold.
- Fix: fix SBX-8, or say "links are stripped best-effort; the frame is the boundary".

### DOC-7 (low) "The log never holds document contents" isn't true of commit lines

- Where: CLAUDE.md, the debug-log rule; ADR-0029 Privacy; `session.rs:1657`. (AGENT-2.)
- Fix: AGENT-2's fix.

### DOC-8 (low) CLAUDE.md's layout is behind ADR-0031's later items

- Where: CLAUDE.md "Layout".
- What: not listed: `app/src-tauri/src/overlay.rs`, `image_sources.rs`, `bench.rs`;
  `app/src/lib/editor/overlay.ts`, `imageRow.ts`; `AnnotateDialog.svelte`,
  `AdjustDialog.svelte`. `cruncha-mcp`'s tool list lacks `view_image`. The editor line lists
  `cropper.ts`, `CropDialog` and `ReduceDialog` but not the annotate and adjust dialogs.
- Fix: add them (the file says "keep this file current when layout … change").

### DOC-9 (low) `skills/cruncha-core` and the tools disagree in small ways

- Where: `skills/cruncha-core/SKILL.md:21-36,57,77`.
- What: (a) the table says `run(cell_ids?)` "evaluates the given cells (or everything stale)";
  eleven lines later (and in the code) `run` only returns current results. (b) `insert`'s kinds
  are "calc, python or prose"; the code also takes `rust` (`proposals.rs:86-93`). (c) "report
  how many results rest on cells still `ai:proposed`": no cell in `doc/` ever has that
  provenance (proposals live in their own table; `ai:proposed` is used only for the what-if
  copy). (d) The table lists `query_data`, which doesn't exist; the note below says so.
- Fix: one table of what exists; move the rest to a "planned" line.

### DOC-10 (low) ADR-0030's section headings still say the Windows sandbox isn't built

- Where: `docs/adr/0030-windows-port.md:42,48` ("No Python cell runs on Windows until the
  sandbox exists (done with this ADR)", "The Windows sandbox (proposed; not built)") against its
  action item 3 ("Delivered…").
- What: accepted ADRs are immutable, so this is for the summary: a reader of the decision text
  alone concludes Python is off on Windows.
- Fix: a dated note under the ticked item 3 already exists; add "§2 and §3's headings describe
  the state at acceptance".

### DOC-11 (low) Nothing documents that trust follows the document's identity

- Where: CLAUDE.md "Python runs only in documents this computer trusts (`Prefs.trusted`: created
  here or confirmed by the user)"; `skills/cruncha-code-cells/SKILL.md:45`.
- What: neither says that trust is the manifest's id and so travels with every copy of the
  file, nor that every code cell present at open is approved to run (SBX-1).
- Fix: fix SBX-1 and document the rule that results.

## What held

- CLAUDE.md's description of the macOS worker sandbox (reads, writes, network, subprocesses)
  matches the probes, with the additions in SBX-4 and SBX-5.
- Its account of proposals, staleness, `force`, what-if and the image rule for agents matches
  the code and the probes (B4, "What held").
- The connection file, the bearer token, the Host and Origin checks are as described.
- `skills/cruncha-code-cells` on stored results, other environments and labels matches
  `engine.rs` and `codeView.ts` (with AGENT-3's caveat about what the label proves).
- The commands in CLAUDE.md that I ran (`npm test`, the vitest suites) work as written.

## Not reached

- `skills/cruncha-calc-authoring`, `cruncha-history`, `cruncha-templates`,
  `skills/cruncha-calc-review` beyond a skim; `docs/design/02-document-model.md` and
  `03-hurmet-differences.md` (Reviewer A's side); `docs/spikes/`.
- Whether `npm run check` (svelte-check) is clean at this revision (not run).
