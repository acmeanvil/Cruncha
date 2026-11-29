# Reviewer B: the app and its edges

Read `<review scratch>/brief-common.md` first: it has the rules, the finding format and what's known.

- Your copy: `<copy B>` (with `app/node_modules` in place: `npm test`, `npm run check` and
  bundling work). Your work folder: `docs/adr/0032/repro/b` (scripts, scratch documents, your cargo target
  directory `docs/adr/0032/repro/b/target`).
- Your reports (in `docs/adr/0032/`): `b1-editor.md`, `b2-usability.md`, `b3-sandboxes.md`,
  `b4-agents.md`, `b5-platforms-scale.md`, `b-adr-conformance.md`, `b-docs.md`,
  `b-state-of-the-art.md`.

**The question for you: does the app behave, and is it safe and usable where it meets the user,
other programs and other platforms?**

You cannot start the GUI app (see the common rules). You can: run the front end's tests
(`cd app && npm test`, `npm run check`), write new vitest/jsdom tests in your copy, mount the
real editor in a WKWebView as spike S8 did (`docs/spikes/s8/`: a Swift host and a bundled page),
run the backend's session tests and write new ones (`cargo test -p cruncha-app`), and run the
MCP server and the agent end to end as their tests do.

## B1 Editor and front end (IDs UI-n). Lost edits are critical.

`app/src/lib/editor/`, `DocSync` (`sync.ts`), the clipboard (ADR-0024), node views (calc, code,
image), `Editor.svelte`, `App.svelte`, the panels and settings.
- Saving: every way a block can exist in the editor and not be committed, or be committed
  wrong (the `isEmpty` bug's siblings; blocks without identity; a failed commit retried; a tab
  switch or close with a pending save; a save racing a Python run or a proposal accept; undo
  across a save).
- The new image code (`imageView.ts`, `imageEdit.ts`, `overlay.ts`, `imageRow.ts`, the crop,
  annotate, adjust and reduce dialogs): the crop and annotation coordinate maths under turns,
  mirror, free rotation and rows; rows of images through copy, paste, split and undo.
- Cell identity (ULIDs, order keys) under paste, split, join, move, and the image-row join.
- `{@html}` and `innerHTML` uses, the page's CSP, links, and anything that puts document or
  agent text into the DOM unescaped.

## B2 Usability (IDs UX-n; listed apart from defects).

You can't drive the window, so work from the code: for each core task, count the steps and
decisions a new user needs and note what they'd get stuck on (a new calc package; a template
inserted and its inputs bound; a Python cell run in a trusted and an untrusted document; a
snapshot issued as Rev A; a report exported; an image inserted, cropped and annotated; an agent
asked to propose a change and the proposal accepted). Say for each finding that it is from
reading, not from use. Rank by how often a user meets it.

## B3 Code cells and sandboxes (IDs SBX-n). An escape is critical.

`crates/cruncha-kernel-py` (the macOS `sandbox-exec` profile; the Windows AppContainer + Job
Object code, which you can read but not run), `crates/cruncha-kernel-rs` (wasmtime, the empty
WASI context, epoch timeouts), `python/cruncha_worker`, the trust rule in `session.rs` and
`python.rs`.
- One escape test per promise in CLAUDE.md, run on this Mac against the real worker: reads
  outside its environment, writes outside its scratch directory, network, subprocesses, the
  parent's environment variables and file descriptors, a cell that never ends, output as HTML,
  a figure spec that isn't on the allowlist or is over 8 MB.
- Trust: can a document's code run at open, or after an edit, without trust or without Run? Can
  a stored result be mistaken for a run?
- The worker protocol: a malformed or huge frame, a worker that dies mid-run.

## B4 Agents (IDs AGENT-n). Auth bypass or a direct write is critical.

`cruncha-mcp` (tools, HTTP: 127.0.0.1, bearer token, Host/Origin checks), `cruncha-acp`,
`cruncha-agent`, `app/src-tauri/src/agents.rs`, `agent_panel.rs`, `proposals.rs`,
`connection.rs`, `secrets.rs`.
- Auth and origins: requests without or with a wrong token, a browser Origin, DNS rebinding
  (Host), the connection file's permissions and lifetime, the stdio bridge.
- Proposals: any path by which an agent's call changes `doc/` without a human accept; staleness
  and `force`; an accept interrupted; the new `op: image`, image rows and `view_image` (ADR-0031
  §9: agents can't add, copy or replace images, by any route, including templates and copies
  between documents).
- Keys and tokens: never in `preferences.json`, the log, the page, a command line or a saved
  conversation. What ends up in saved conversations now that tool results can hold images?
- Prompt-injection surface: document text an agent reads that could make it act; what the tools
  let it do if it does.

## B5 Platforms, packaging, scale (IDs PLAT-n, PERF-n).

- Windows by reading (ADR-0030): paths, `no_window` children, key labels, the sandbox launcher;
  anything that assumes `~/Library` or a POSIX signal.
- Scale by measuring: a 1,000-cell calc document (generate it) for open, a mid-document edit,
  history and report times; the 300-image numbers are in spike S8 (its set is in
  `<scratchpad>/bench` if you want to re-run `bench.rs` with `CRUNCHA_BENCH_DIR` pointed at a
  **copy**, in release, which is a long build: only if a number matters).
- Dependency licences against the GPL-3 rule in CLAUDE.md (`cargo metadata`, `npm ls`):
  anything GPL-2.0-only, proprietary or non-commercial.

## At the end

ADR conformance for the ADRs behind your areas (at least 0005, 0006, 0008, 0009, 0012, 0016,
0017, 0020, 0024, 0029, 0030, and the editor and agent parts of 0031), docs (CLAUDE.md's app
sections, `skills/cruncha-core`, `cruncha-code-cells`, `cruncha-calc-review`), and
`b-state-of-the-art.md`: Cruncha against Mathcad Prime, SMath Studio, Calcpad, Blockpad, Hurmet,
and Jupyter with handcalcs; gaps worth an ADR; each claim about another product marked "from my
knowledge" or with the source you checked.
