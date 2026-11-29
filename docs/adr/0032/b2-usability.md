# B2 Usability (Reviewer B, ADR-0032)

- **Revision:** 828c1cc (main).
- **Scope:** the seven core tasks of ADR-0032 §2 (B2), as a new user would meet them.
- **Method.** **Everything here is from reading the code, not from use**: I was not allowed to
  start the app, so there are no screenshots and no timings. For each task I followed the
  components the user passes through (`App.svelte`, `Editor.svelte`, `calcView.ts`,
  `codeView.ts`, `TemplateLibrary.svelte`, `PasteClashDialog.svelte`, `SnapshotDialog.svelte`,
  `AgentPanel.svelte`, `ProposalsPanel.svelte`, `imageView.ts`) and counted the actions and the
  decisions. A count is the shortest path; "decisions" are the points where the user must know
  something the screen doesn't say. These are usability findings, listed apart from defects, and
  ranked by how often a user would meet them.
- **Machine:** not relevant (no runs).
- **Counts:** 14 findings (UX-1 … UX-14). No severities: the order is the ranking.

## The tasks, counted

| Task | Shortest path (actions) | Decisions the screen doesn't answer |
| --- | --- | --- |
| A new calc package | Welcome → New document… → name and place it in the save dialog → type a heading (`# `) → `= ` → type the calc → Enter (6) | That a document is a folder chosen **before** anything is typed; that `= ?` shows a result and `= ?? unit` picks its unit (only in the hint under an open calc); where the title block lives (File ▾ → Report settings…) |
| A template inserted, its inputs bound | Templates (⌘⇧T) → search → pick → Insert → (clash dialog: rename or "use the document's") → Insert (4–6) | How to feed the template the document's own values when the names differ (it can't be done here: UX-2) |
| A Python cell, trusted document | Python (⌘⌥P) → type → ⇧↵ (3); first time on a computer: + Set up Python, a 500 MB download | That a typed cell doesn't run until Run, and re-runs by itself afterwards |
| A Python cell, untrusted document | Open → banner → Trust and run (1) | What will run (the banner doesn't say how many cells or show them); that trust is for good and where to take it back (Settings → Trusted documents) |
| A snapshot issued as Rev A | Take snapshot… → type "Rev A" → Take snapshot (3) | That a snapshot is the app's word for an issue or revision; that its name can't be reused or changed |
| A report exported | File ▾ → Export report (PDF)… → save dialog → Open (4) | That the cover and title block are empty until Report settings… is filled in; what "N cells need attention" refers to |
| An image inserted, cropped, annotated | Image (⌘⇧I) → pick file(s) → (Reduce? dialog) → select the image → Crop… → drag → Apply → Annotate… → draw → Apply (8–9) | Nothing found from reading |
| An agent asked to propose, the proposal accepted | Agent → choose an agent → (first time: Settings → a connection and a key, or install Node.js for the `npx` adapters) → Start → type the request → wait → bottom panel → Proposals → read → Accept (7 + setup) | Which agent to choose and what each needs; that the proposal appears in another panel (⌘J → Proposals) |

## Findings, most often met first

### UX-1 Nothing on screen says how a calc shows its result until a calc is open

- Where: `app/src/lib/editor/calcView.ts:185,196`; the editor's placeholder at
  `app/src/lib/Editor.svelte:657`.
- What: the empty document says "Type = and a space for a calculation". The two things a new
  user must learn next (`M = … = ?` shows the result; `= ?? kip·ft` chooses the unit; a name
  with no `= ?` is an assignment that shows nothing) are in a one-line hint under the open calc
  editor, with the keys, and in the function reference. A first calc typed as `M = w L^2/8`
  shows no number and no reason.
- Fix: when a calc that assigns a value has no display request, show a quiet affordance beside
  it ("show result: add `= ?`", one click adds it); put a three-line "how calcs read" card in
  the empty document; ADR-0033's help can link from the hint.

### UX-2 A template's inputs can be bound to the document's values only when the names are the same

- Where: `app/src/lib/Editor.svelte:359-378,405-433` (`insertTemplate`, `finishTemplate`);
  `app/src/lib/PasteClashDialog.svelte:95-110`; compare `crates/cruncha-mcp/src/lib.rs`
  `TemplateInsert.bindings`.
- What: the clash dialog offers "use the document's" for a template input whose name the
  document already defines. If the document calls the bolt's shear `V` and the template's input
  is `V_u`, the human flow inserts `V_u = <the example's number>` and the user must delete that
  line and rename by hand. Agents have exactly this (`propose_template(bindings: {"V_u": "V"})`);
  the person doesn't.
- Fix: on a template's page, list its inputs with a field each: "value" (the example's, editable)
  or "use" with a picker of the document's names of compatible units. It is the same data
  `template_edits` already takes.

### UX-3 An unsubmitted calc and a failed save look the same as saved work until it is too late

- Where: `app/src/App.svelte:510-512,579` (the status word), `calcView.ts:210-214`.
- What: the header shows Saved / Editing… / Saving… / Not saved in small text; an open calc
  editor's text is in none of those states (it isn't in the document yet). See the defects
  UI-2 to UI-5 in `b1-editor.md`: this is their usability side. There is no "unsaved" mark on
  a tab, and the save error bar sits above the page of the document it belongs to only.
- Fix: a dot on the tab for "not yet saved" and "not saved"; the error bar in the app's frame,
  not the page's; an open calc editor counts as an unsaved edit.

### UX-4 "Trust and run" is one button for two decisions, and its text is wrong on macOS and Windows

- Where: `app/src/App.svelte:710-711`.
- What: the banner says "Python cells run with your permissions, like any program." On macOS
  and Windows the worker is sandboxed (no user files, no network, no other programs); the
  sentence is true only on Linux. It makes a careful user refuse documents that would be safe
  to run, and it gives no way to look first: no count of the cells, no "show me the code", no
  "trust once". Trust is remembered for the document's identity for good (see SBX-1 in
  `b3-sandboxes.md` for what that implies), and taking it back is three screens away.
- Fix: say what is true per platform ("Python cells run in a sandbox: they can't read your
  files or use the network"); list the cells that would run, with a link to each; offer "Run
  this time" beside "Always trust this document".

### UX-5 A code cell that can't be stopped has no way out but force-quitting

- Where: `app/src/App.svelte:691-693`; see SBX-2 in `b3-sandboxes.md`.
- What: Stop sends one interrupt. A cell stuck in a library call (a large solve, a regular
  expression) or one that ignores the interrupt keeps "running…"; ↻ Restart then never returns
  and the app stops responding. The user's unsaved typing goes with the force-quit.
- Fix: Stop escalates by itself ("Stopping… → the worker was restarted"); Restart always works.

### UX-6 The proposal an agent makes appears in a panel the user may not have open

- Where: `app/src/App.svelte:138-141` (`showProposals` is called only when a marker is
  clicked), `:366-369`.
- What: the agent says "I've proposed…"; the proposal is in the bottom panel's Proposals tab,
  which may be closed (⌘J), and in a marker beside the cell, which may be scrolled away. A
  background tab gets a dot; the active tab gets nothing in the agent panel itself.
- Fix: a card in the agent panel's transcript for each proposal the conversation made
  ("Proposal: 2 changes · Review"), which opens the Proposals tab at it; open the bottom panel
  the first time a document gets a proposal.

### UX-7 The agent panel's first words say agents can't change the document

- Where: `app/src/lib/AgentPanel.svelte:329-334`.
- What: "It can't change the document yet: it explains, reviews and suggests, and you make the
  changes." Since ADR-0016 agents propose edits that the user accepts. A new user reads that
  proposals don't exist. (Also DOC-3 in `b-docs.md`.)
- Fix: "It can't change the document itself: it proposes changes, and you accept or reject
  each one in Proposals."

### UX-8 Choosing an agent needs knowledge the panel doesn't give

- Where: `app/src/lib/AgentPanel.svelte:419-447`; `app/src-tauri/src/agent_panel.rs:43-66`.
- What: the first-run panel is a list of five agents, a model menu that is empty until "Load
  models" is pressed, and one grey line ("your Claude login or ANTHROPIC_API_KEY. The adapters
  run with npx (Node.js)"). The built-in agent is last in the list and is in "demo mode until
  it has a connection in Settings". A structural engineer has no way to know which of these
  works without installing Node.js, or that the built-in one needs a key.
- Fix: put the built-in agent first; show each agent's state as a sentence ("Ready", "Needs a
  key: Add one…", "Needs Node.js"); check for `npx` before offering the adapters.

### UX-9 A changed cell in a proposal is shown as two whole blocks, not as what changed

- Where: `app/src/lib/ProposalsPanel.svelte:102-107`.
- What: a modify shows the whole old source struck and the whole new source. For a forty-line
  Python cell with one changed line the reviewer must find the line by eye; this is the step
  that guards the document against a wrong or injected change.
- Fix: a line diff for code and calc cells (changed lines marked, unchanged lines folded); a
  word diff for prose; show a link's address (UI-13).

### UX-10 A snapshot isn't called what engineers call it

- Where: `app/src/lib/SnapshotDialog.svelte:46-56`; `app/src/App.svelte:695`.
- What: an issued calculation has revisions ("Rev A", "Issued for construction"). The button is
  "Take snapshot…", the placeholder gives "Checked, Issued for review, Rev B", and the History
  tab then groups versions as "Rev A · 3". Nothing ties a snapshot to the report's revision
  table until the report is exported, and nothing says the name is permanent.
- Fix: label it "Issue a revision / take a snapshot…"; say in the dialog "appears in the
  report's revision table" and "the name can't be changed later"; offer the next letter.

### UX-11 Export is in a menu, the title block in another dialog, and the first report has an empty cover

- Where: `app/src/App.svelte:599-600` (File ▾ → Export report, Report settings…).
- What: the product is a report tool, yet Export report is the fourth item of a File menu and
  nothing asks for the project, the author and the checker before the first export. The
  notice after export ("3 cells need attention (see its summary)") points into the PDF, not at
  the cells.
- Fix: an Export button beside Take snapshot; the first export of a document opens Report
  settings if the title block is empty; the "need attention" count is a link that lists the
  cells (the `check` data the agents already get).

### UX-12 Dragging a block is possible, moving one by the handle isn't

- Where: `app/src/lib/Editor.svelte:931-960,1115` (the handle's menu: Text, Calc, Python, Up, Down,
  Delete); `plugins.ts:144-161`.
- What: blocks move one place at a time (⌥↑/⌥↓, the toolbar arrows, the handle's menu). Moving
  a calc from the end of a long document to the top is dozens of key presses; a text drag does
  it but re-keys every block passed (UI-7). The handle looks like a drag handle and isn't one.
- Fix: make the handle draggable (with UI-7 fixed), or add "Move to…" (after the heading
  chosen from the outline).

### UX-13 Rust and Python setup are large downloads announced only when a cell needs them

- Where: `app/src/App.svelte:702-708`.
- What: "about 500 MB" (Python) and "about 650 MB" (Rust) are downloaded from the network on a
  click in a banner. On an office network with a proxy, or offline on site, the failure text is
  whatever the installer printed. There is no place to do this ahead of time except Settings →
  Python, and nothing for Rust.
- Fix: a "Code cells" page in Settings with both set-ups, their state, their size and a
  "Check" button; say in the banner that it needs the network once.

### UX-14 Keyboard-only users can't reach the block handle or the image toolbar

- Where: `app/src/lib/Editor.svelte:857-890` (the handle follows the pointer);
  `app/src/lib/editor/imageView.ts` (the toolbar shows on selection, its buttons are plain
  buttons inside a node view).
- What: from reading, the handle and its menu appear only on pointer hover; I found no key that
  opens it (delete and insert have keys, "insert below this block" does not). Not confirmed by
  use; `design:accessibility-review` on the running app would settle it.
- Fix: a key for the block menu (for example ⌘.) and arrow-key movement inside it.

## What reads well

- Saving needs no thought when it works: no Save button, a clear sentence on the welcome screen.
- The clash dialog explains itself ("A name is defined once per document…") and offers one
  suffix for all names.
- Image import asks once for all large files, with before and after sizes.
- A past version is plainly read-only, with Restore and Export beside it.
- Errors from Python keep the cell's own line numbers.

## Not reached

- Anything that needs the window: reading order, contrast, focus rings, how long each step
  takes, whether dialogs trap focus, screen-reader output. ADR-0032 §2 asks for screenshots
  from a fresh install; that part of B2 was not done and needs a person or a later pass with
  the app running against scratch data.
- Settings and Document settings pages, the History tab's archive dialog, the Variables panel,
  the function and unit references, the table picker.
