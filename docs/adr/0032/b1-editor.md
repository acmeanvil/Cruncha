# B1 Editor and front end (Reviewer B, ADR-0032)

- **Revision:** 828c1cc (main).
- **Scope:** `app/src/lib/editor/` (sync, cells, ids, plugins, clipboard, paste, calcView, codeView,
  imageEdit, imageRow, overlay, figures, schema), `Editor.svelte`, `App.svelte`, the page's CSP
  (`app/src-tauri/tauri.conf.json`), every `{@html}`/`innerHTML`, link opening.
- **Method.** Read the files above in full. Ran new vitest tests that mount the **real
  `App.svelte` and `Editor.svelte`** in jsdom over a fake backend with two open documents
  (`app/src/reviewb/harness.ts`: `invoke`, `listen`, the window, the webview and the file dialogs
  are replaced; ProseMirror, DocSync and all components are the real ones; the real `EditorView`
  is only remembered so a test can type into it). Ran DocSync-level tests for the round trip of
  cells, and property tests of the image maths. The GUI itself was not started (rule). The last
  step of UI-1 (the backend accepting another document's cell) is a session test with the real
  store (`app/src-tauri/src/reviewb_tests.rs`), which ran.
- **Machine:** MacBook Pro, Intel i7-1068NG7 (8 threads), 32 GB, macOS 26.6.2, node 24.21, vitest 5.1.1.
- **Counts:** critical 2, high 3, medium 4, low 5. What held: 9 items.

Files I added (all untracked, in the reviewer's copy):

| File | What |
| --- | --- |
| `app/src/reviewb/harness.ts` | the fake backend and jsdom stand-ins |
| `app/src/reviewb/tabswitch.test.ts` | UI-1, UI-2 |
| `app/src/reviewb/closetab.test.ts` | UI-3 |
| `app/src/reviewb/calcopen.test.ts` | UI-4 |
| `app/src/reviewb/roundtrip.test.ts` | UI-6, UI-7, UI-8 |
| `app/src/reviewb/imagemath.test.ts` | image maths (passes) |
| `app/src/reviewb/asyncinsert.test.ts` | UI-9 |
| `app/src/reviewb/figures.test.ts` | SBX-8 (in `b3-sandboxes.md`) |
| `app/src/reviewb/scale.test.ts` | PERF numbers (in `b5-platforms-scale.md`; passes) |

Every command below is run in
`<copy B>/app`.
The tests assert what should hold, so **they fail at this revision**; the quoted lines are their
output.

## Findings

### UI-1 (critical) A keystroke typed between a tab switch and the other document appearing is committed into the other document

- Where: `app/src/lib/editor/sync.ts:124-125,181` (the document and the document id are read when
  the commit runs, not when the edit was made); `app/src/lib/Editor.svelte:492-501`
  (`() => view!.state.doc`, `() => docId`); `app/src/App.svelte:271-280` (`load` sets `doc = info`
  first, then awaits four backend calls, then `show` → `flush`), `:288-302` (`leaveTab`,
  `switchTab`).
- What: one `DocSync` and one `EditorView` serve every tab. `switchTab` does `leaveTab` (flush,
  stash) → `activate_document` → `load`: `doc = info` (so the editor's `docId` prop is already
  the **new** document) → `open_documents`, `history`, `document_settings` → `show` → `flush` →
  fetch cells → replace the editor's state. Until that last step the screen still shows the old
  document and still takes keys. An edit made in that window marks DocSync dirty; `show`'s
  `flush` then diffs the **old** document's blocks and sends them with the **new** document's
  id. The backend has no check of its own (a cell id it doesn't know is an insert). ADR-0024
  says a save "never lands in another tab's"; this is that case.
- Failure: the engineer presses ⌘⇧] (or clicks a tab) and keeps typing for a moment, or an
  image import, a paste's name check or a template insert that was awaiting the backend lands
  after the click. Document B gains a copy of the paragraph or calc being edited in document A
  (another client's text, or a second definition of `M` that blocks B's calcs), as a version
  "edit text". Document A does not get the edit: its stash was taken before the keystroke, or,
  if the keystroke fell during `leaveTab`'s own flush, the stash holds it and A later shows it
  as "Saved" although it was never stored (UI-2). The window is the length of five backend
  round trips; they queue behind the session lock, so it is long exactly when the app is busy
  (a large document's `history`, a Python scan, an export).
- Confidence: reproduced (`app/src/reviewb/tabswitch.test.ts`, first test). Command:
  `npx vitest run src/reviewb/tabswitch.test.ts`. Output:

  ```
  commits sent: [{"doc":"DOCB","ids":["A1"],"message":"edit text"}]
  document B now holds: [ 'B1: …"Client B report"…', 'A1: …"Client A: confidential load case EXTRA"…' ]
  editor shows: [ 'B1:Client B report', 'A1:Client A: confidential load case EXTRA' ]
  AssertionError: a commit of document A's cell went to document B
  ```

  The test holds the backend's `history` reply (one of the round trips) while it types one
  word; nothing else is arranged. That the real backend takes such a commit:
  `cargo test -p cruncha-app reviewb_ui1 -- --nocapture` (test
  `reviewb_ui1_a_cell_of_another_document_is_accepted_as_a_new_cell`; `Session::commit` →
  `Store::commit` upserts by id with no knowledge of where a cell came from,
  `app/src-tauri/src/session.rs:1656-1683`). It ran: `document B (01M8…SWQ8) took document A's (01M8…FWE8) cell W: Ok(1); B's cells 0 -> 1`.
- Fix: bind a save to its document when the edit is made, not when it is sent. (1) `DocSync.load`
  takes the document id and keeps it; `commitOnce` sends that id, never a live getter. (2)
  `leaveTab` makes the editor read-only (or swaps in an empty state) **synchronously, before its
  first await**, so no transaction can be made on a document that is being left; `closeTab`,
  `openRecent`, `openDocument`, `newDocument` and `createSample` go through the same gate. (3)
  Belt and braces in the backend: `commit` takes the base version the page saw
  (`expected_version`) and refuses when the document's version differs; a cross-document commit
  would then fail loudly. Alternative for the owner: one `Editor` (view and DocSync) per tab,
  hidden when inactive, which removes the shared state altogether and keeps undo histories
  without the stash.
- Test: `src/reviewb/tabswitch.test.ts` "UI-1" passes (no commit to `DOCB`); add the mirror
  case where the edit falls inside `leaveTab`'s flush and must be committed to `DOCA`.

### UI-2 (critical) After a failed save, leaving the tab and coming back shows the unsaved edit as "Saved"; closing then loses it

- Where: `app/src/lib/editor/sync.ts:86-92` (`load` clears `dirty` and the error), `:192-196`
  (a failed commit only sets a status); `app/src/lib/Editor.svelte:728-738` (`load` restores the
  stashed state, then `sync.load(cells)`); `app/src/App.svelte:252-254,288-293` (`flush` never
  reports failure; `leaveTab` stashes regardless).
- What: `DocSync.flush()` resolves whether or not the commit succeeded, and no caller looks at
  the save state. `leaveTab` therefore stashes an editor state that holds uncommitted edits and
  switches. On return the stash is restored (the version is unchanged, so the key matches) and
  `sync.load(cells)` declares everything saved: `dirty = false`, status "saved". The edit is on
  screen, the header says **Saved**, and nothing is pending. Only a further edit makes DocSync
  diff again and pick it up. Close the tab or the window first and it is gone.
- Failure: a save fails (disk full, the container's volume unmounted, a store error, the
  backend refusing the commit); the engineer looks at another tab and comes back. The header
  now says Saved. They close the document. The edit is not in any version.
- Confidence: reproduced (`app/src/reviewb/tabswitch.test.ts`, second test; same command).
  Output:

  ```
  A shows: A1:Client A: confidential load case EDIT | status: Saved | A stored: …"Client A: confidential load case"…
  AssertionError: shown as Saved but not stored: expected false to be true
  ```

- Fix: `DocSync.flush()` returns whether everything is committed (`Promise<boolean>`, or throws).
  `leaveTab`, `show`, `closeTab`, the window-close handler, `acceptProposal`, `takeSnapshot` and
  `exportReport` stop when it is false and say so ("Couldn't save the latest edits: …. Stay
  here / Discard them"). `DocSync.load` after restoring a stash must compare the restored
  document with the committed cells (run `diff()`), not assume they agree.
- Test: the second test of `tabswitch.test.ts` passes: either the switch is refused, or on
  return the status is "Not saved"/"Editing…" and a flush commits to `DOCA`.

### UI-3 (high) A tab whose save fails closes without a word; so does the window

- Where: `app/src/App.svelte:304-318` (`closeTab`: `await flush(); await api.closeDocument(id)`),
  `:357-359` (`onCloseRequested`: `await flush()` then the window is destroyed).
- What: same root as UI-2. `closeTab` and the window-close handler call `flush()` and go on
  whatever happened. The backend then closes the document. No dialog, no error bar (the save
  error bar belongs to the editor of a document that is no longer shown).
- Failure: the last edits before ⌘W or closing the window are lost silently whenever the commit
  fails. In the test the retry even goes out again after the close, addressed to the next tab's
  document (UI-1's mechanism): `calls after the edit: [ 'commit', 'close_document', 'commit' ]`.
- Confidence: reproduced (`app/src/reviewb/closetab.test.ts`).
  `npx vitest run src/reviewb/closetab.test.ts` →
  `AssertionError: closed with an unsaved edit and no message`.
  The window-close path is read only (same two lines of code).
- Fix: as UI-2: closing waits for a successful flush; on failure it asks (Keep open / Close and
  lose the edits). In `onCloseRequested`, call `event.preventDefault()` unless the flush
  succeeded or the user chose to lose the edits.
- Test: `closetab.test.ts` passes (the tab stays open, or an alert is shown).

### UI-4 (high) A calc being typed is lost when the tab is closed or left from the keyboard (⌘W, ⌘⇧], ⌘⇧[, ⌘T)

- Where: `app/src/lib/editor/calcView.ts:166-249,268-310` (the text lives in a `<textarea>`
  until Enter or blur; `destroy` at `:320-323` discards it); `app/src/App.svelte:304-309,375-378`
  (the menu's Close Tab), `:549-553` (⌘⇧[ / ⌘⇧]).
- What: an open calc editor holds its text outside the ProseMirror document; `close(true)`
  writes it into the node on Enter, arrows or blur. `flush()` commits the document, so text
  still in the textarea isn't in it. A mouse click elsewhere blurs the textarea first, which
  saves; the keyboard and menu paths don't blur anything: ⌘W arrives as a `menu` event from the
  backend, ⌘⇧] is handled on `window`. The view is then replaced and `CalcView.destroy` drops
  the text.
- Failure: the engineer types `M = w L^2 / 8 = ?? kip·ft`, and before pressing Enter hits ⌘W
  (or switches tab with ⌘⇧]). The calc keeps its old source (a new calc vanishes altogether,
  as an empty new block is never committed). No message.
- Confidence: reproduced in jsdom (`app/src/reviewb/calcopen.test.ts`).
  `npx vitest run src/reviewb/calcopen.test.ts` →
  `document A closed: true | commits to A: 0` and
  `stored: M = 5 kN | shown after coming back: M = 5 kN | editor still open: false`.
  Caveat: WebKit may fire `blur` when a focused element is removed (a comment at
  `calcView.ts:273` says it does); if so `close(true)` runs during teardown, but `getPos()` of a
  destroyed node view is `undefined` and it returns at `:279` without saving, so the outcome is
  the same. Not confirmed in WKWebView.
- Fix: give the editor a `commitPending()` that closes any open calc editor with `save = true`
  (and finishes any other out-of-document input), and call it at the top of `Editor.flush()`.
  Every caller of `flush` then gets it. ⌘S inside the calc textarea should do the same (today
  it does nothing: `stopEvent` keeps the key from the keymap).
- Test: `calcopen.test.ts` passes: after ⌘W a commit to `DOCA` carries `M = 50 kN`.

### UI-5 (high, read only) ⌘Q never reaches the page: edits in the idle window, an open calc editor and an errored save are dropped at quit

- Where: `app/src-tauri/src/lib.rs:106-116` (`.quit()`, the predefined item),
  `:1655-1668` (`RunEvent::Exit` → `close_all`); `app/src/App.svelte:357-359` (the only flush
  on the way out is `onCloseRequested`); `app/src/lib/editor/sync.ts:9,104` (edits wait
  `IDLE_MS = 1500` before they are committed).
- What: on macOS the predefined Quit item is `terminate:` (muda 0.20 `platform_impl/macos/mod.rs:944`);
  tao's delegate then gets `applicationWillTerminate` (tao 0.37.3 `app_delegate.rs:77`) and Tauri
  delivers `RunEvent::Exit`. No `CloseRequested` goes to the window, so the page's flush never
  runs. The backend closes the stores cleanly; whatever the page had not yet sent is gone.
- Failure: type a sentence and press ⌘Q within 1.5 s; or quit with a calc editor open; or quit
  after "Not saved". Reopen: the text isn't there. Engineers quit apps by ⌘Q all day.
- Confidence: read only. I could not start the app. The two library lines are cited; nothing in
  the page listens for a quit (`grep -rn "quit\|beforeunload" app/src` finds nothing).
- Fix: replace the predefined Quit with a custom menu item (and handle
  `RunEvent::ExitRequested` with `api.prevent_exit()`): emit `menu: "quit"` to the page, which
  runs the same guarded flush as closing the window (UI-3) and then calls a `quit` command.
  A timeout (a few seconds) keeps a hung page from blocking quit.
- Test: a GUI check (script it with the S8 WKWebView host or by hand): type, ⌘Q within a
  second, reopen, the text is there. Unit: the page's `quit` handler awaits `flush`.

### UI-6 (medium) A block this build can't show exactly is rewritten when anything else is saved

- Where: `app/src/lib/editor/cells.ts:21-33` (unreadable prose becomes a paragraph holding the
  JSON as text); `app/src/lib/editor/sync.ts:86-90,135-140` (signatures come from the stored
  cells, the diff from the blocks).
- What: `cellToNode` never throws: a prose cell with a node type, mark or attribute this build
  doesn't know becomes a plain paragraph (its JSON as text) or loses the attribute. `DocSync`
  remembers the **stored** cell's signature, so on the next commit of anything the fallback
  block differs from it and is sent as an edit. The stored cell is replaced by the fallback.
- Failure: a document written by a newer Cruncha (a table block, an underline mark, a new image
  attribute) is opened in an older one; the engineer fixes a typo elsewhere; every block the
  old build couldn't read is now a paragraph of JSON text, or has lost its new attribute, in
  the latest version (history still has the original). ADR-0031 already guards its own future
  attributes against this ("so no build drops them"); the mechanism isn't general.
- Confidence: reproduced (`app/src/reviewb/roundtrip.test.ts`, test "UI-6").
  `npx vitest run src/reviewb/roundtrip.test.ts` →
  `upsert T {"type":"paragraph","content":[{"type":"text","text":"{\"type\":\"table\",…` and
  `expected [ 'P', 'T', 'U', 'I' ] to deeply equal [ 'P' ]`.
- Fix: `DocSync.load` computes each signature from the block it actually shows
  (`signature(nodeToContent(cellToNode(cell)))`), so a block changes only when the user changes
  it; and a prose cell that didn't parse is shown as a read-only `raw` block ("made by a newer
  version of Cruncha") that keeps its source. Add a `format` check on open for containers newer
  than the build.
- Test: the first test of `roundtrip.test.ts` passes (only `P` in the commit).

### UI-7 (medium) Dragging a block upwards re-keys and re-saves every block below where it lands

- Where: `app/src/lib/editor/plugins.ts:21-57` (`cellIdentity`).
- What: the plugin walks down the document and re-keys any block whose key isn't above the
  previous one. A block dragged upwards (images are `draggable`; a text selection can be dragged
  too) keeps its key, which is higher than its new neighbours', so it is kept and **every block
  after it** down to its old position is re-keyed. `moveBlock` (⌥↑) avoids this by clearing the
  moved block's key; a drop doesn't.
- Failure: in a 200-block document, dragging the last image to the top commits "edit 199
  cells". Each of those cells gets a new revision, so every open agent proposal that touches
  one becomes stale; the history shows 199 edits by this user; keys grow by a character.
- Confidence: reproduced (`roundtrip.test.ts`, "UI-7"): `blocks moved: 1; cells in the commit: 199 | message: edit 199 cells`.
- Fix: re-key the fewest blocks: keep the longest increasing run of keys and re-key the others
  between their neighbours (for one moved block, that block only). Or clear the key of dropped
  nodes in `transformPasted`/`handleDrop` as `moveBlock` does.
- Test: the third test of `roundtrip.test.ts` passes (at most 2 cells in the commit).

### UI-8 (medium) A prose cell's `attrs` are wiped by the next save of anything else

- Where: `app/src/lib/editor/cells.ts:81` (`attrs: {}` for every prose block);
  `app/src-tauri/src/proposals.rs:150-156,170` (an agent's `description` is stored on any kind).
- What: the editor has no place for a prose cell's attributes, so its content always says
  `attrs: {}`. A stored prose cell with attributes (an agent's insert or modify with a
  `description`; a template's prose cell with attributes) therefore differs from its block, and
  the next commit rewrites it with empty attributes, as an edit by this user.
- Failure: after accepting a proposal that described a paragraph, the first unrelated edit
  shows "edit 2 cells" and the description is gone; the cell's revision moves, so a later
  proposal on it is stale.
- Confidence: reproduced (`roundtrip.test.ts`, test "UI-8"): `expected [ 'P', 'Q' ] to deeply equal [ 'P' ]`.
- Fix: carry prose cells' attributes through the block (a hidden `cellAttrs` attribute as calc
  and code blocks have), or refuse `description` on prose in `to_changes`. UI-6's fix
  (signatures from the shown block) also stops the spurious edit but would still drop the
  attributes on a real edit.
- Test: the second test of `roundtrip.test.ts`.

### UI-9 (medium) An async insert lands in whichever document is on screen when it finishes

- Where: `app/src/lib/Editor.svelte:218-227` (`insertImageFiles`), `:243-253` (`pasteImages`),
  `:780-787,790-799` (paste after `paste_clashes`, Markdown paste after `markdown_cells`),
  `:518-560` (`keepImage`), `:262-281` (`pointAt`).
- What: these await the backend (an image import can take seconds; "reduce?" waits on a dialog)
  and then dispatch into `view`, which by then may show another tab or a past version. The
  import was stored in the document named when it started (`docId` is captured for the call),
  but the block is inserted into the document shown now.
- Failure: drop five large images, switch tab while they import: the image blocks appear in
  the other document. If the first document is still open the backend copies the assets across
  on commit (`session.rs:1757-1770`), so the wrong document silently gains five images; if it
  was closed, they show as missing.
- Confidence: reproduced for a pasted image (`app/src/reviewb/asyncinsert.test.ts`):
  `npx vitest run src/reviewb/asyncinsert.test.ts` →
  `image blocks stored: in A (where it was pasted): 0 | in B (the tab showing when the import finished): 1`.
  The other paths (file dialog, drop, Keep as image, Replace, paste after the name check) are
  read only; they have the same shape.
- Fix: capture `docId` and `loadKey` before the first await and drop (or queue for that tab)
  the insert if either changed; UI-1's "editor per tab" alternative removes the class.
- Test: mount the app (harness), start an image paste with the import held, switch tab,
  release: no block is added to `DOCB`.

### UI-10 (low, read only) An edited cell keeps the provenance it had: an imported or AI-accepted cell changed by hand still says so

- Where: `app/src/lib/editor/sync.ts:146-162` (`...prev` carries `provenance`);
  `crates/cruncha-store/src/cell.rs:60-68` ("who produced or last approved a cell's content").
- What: an edit sends the previous provenance back. A calc inserted from
  `template:structural.bolts@1.2` whose formula the engineer then changes is still
  `imported(template:…)`; an `ai_accepted` cell rewritten by hand is still `ai_accepted`.
  `modified_by` does change. ADR-0024 §1 says an edit by a partial paste "doesn't change" the
  provenance, so this is by decision for pastes; for template cells and AI cells nothing says
  what an edit means, and a checker reading "from template X" would take the formula as the
  library's.
- Fix (owner's choice): a fourth state such as `imported … · edited by` / `ai_accepted … · edited by`,
  set by the backend when the source of such a cell changes; or document that provenance is
  origin, not approval, and show `modified_by` beside it.
- Test: a session test: insert a template cell, change its source, the provenance says edited.

### UI-11 (low, read only) An image block copied from a document that is then closed pastes as a missing image, silently

- Where: `app/src-tauri/src/session.rs:1728-1770` (`with_assets`, `copy_asset_from_open`).
- What: a pasted image block's pixels are fetched at commit time from "another open document
  that has it". If the source tab was closed between copy and paste (or the copy came from
  another running Cruncha, which ADR-0024 §1 allows for cells), the hash isn't listed and the
  block shows as missing; nothing tells the user why.
- Fix: say so when a pasted block's asset can't be found ("the image's file wasn't copied:
  open the document it came from and paste again"), or put the bytes on the clipboard for
  small images.
- Test: a session test: commit an image block whose asset no open document has; the commit
  result carries a warning.

### UI-12 (low, read only) A template insert after a failed save marks the user's own unsaved new cells as imported

- Where: `app/src/lib/editor/sync.ts:116-122,174`.
- What: `insertAs` flushes, inserts, then commits every new block as `Imported` from the
  template. If the first flush failed, the user's own new blocks are still uncommitted and are
  stamped with the template's provenance too.
- Fix: `insertAs` stops when the first flush fails (UI-2's return value); or stamp only the
  inserted nodes (give them `from` as pasted cells have).
- Test: DocSync test: a failing first commit, then `insertAs`; the user's block is `human`.

### UI-13 (low, read only) The agent's and the Proposals tab's text hide a link's address

- Where: `app/src/lib/ProposalsPanel.svelte:37-48` (`proseText` drops marks);
  `app/src/lib/editor/cells.ts:119-120`.
- What: a proposed prose cell is shown as plain text. A link's address isn't shown, so a
  proposal "See the [vendor data sheet](https://…)" is reviewed without its target. Links are
  http/https/mailto only and open only on ⌘-click, so the harm is a misleading link in an
  issued report, not code.
- Fix: show links as `text (address)` in `proseText`.
- Test: `proseText` of a paragraph with a link includes the address.

### UI-14 (low) `fractional-indexing` is a dependency nobody imports; the page's CSP has no `base-uri`/`form-action`

- Where: `app/package.json:28` (no import in `app/src`: order keys are `ids.ts`'s own
  `keyBetween`); `app/src-tauri/tauri.conf.json:24`.
- What: an unused runtime dependency (CC0-1.0, harmless); and the CSP relies on `default-src`
  for everything, which doesn't cover `base-uri` or `form-action`. Neither is exploitable today
  (nothing injects markup).
- Fix: drop the dependency; add `base-uri 'none'; form-action 'none'; object-src 'none'`.
- Test: none needed.

## What held

- **The image maths.** 3,000 random frames per angle (0°, 7.5°, −33°): frame ↔ source are
  inverses to < 0.01 px; a crop shows the same part of the stored picture after a quarter turn
  or a mirror to < 1.5 px (rounding); crops stay inside the frame; an annotation stays on its
  source point through turn, mirror and uncrop to < 2 px (`imagemath.test.ts`, passes).
- **No document or agent text reaches the DOM as markup.** The six `{@html}`/`innerHTML` uses:
  Temml output (`calcView.ts:84`, `VariableTable`, `VariableInspector`; trust off), markdown-it
  with `html: false` for agent text (`agentText.ts`), and the annotation SVG, whose colours are
  checked against `#rrggbb`, numbers formatted by `num()` and text escaped
  (`overlay.ts:47-60,76,113-150`). Python output is built with `textContent` and `<img>` only
  (`codeView.ts:64-94`).
- **Links.** `safeHref` (http, https, mailto) on parse and input; the page never navigates;
  the backend's `open_url` checks again (`lib.rs:1167-1168`).
- **The page's CSP** has no `unsafe-eval` and no remote sources; figure frames get only
  `frame-src` for their own scheme.
- **Identity under split, join, paste and image rows:** ids stay unique and keys increasing in
  the existing tests plus mine; an image leaving a row gets a new id, the row keeps its cell.
- **The `isEmpty` pattern:** I found no other place that treats "no text" as "nothing to save".
  `isEmpty` now covers only empty paragraphs, headings and empty code/calc sources.
- **A save racing a Python run:** `runPython` flushes first; background results are applied
  against the committed sources (`Results.set(r, sync.sources())`), so a result is never shown
  against an edited source.
- **Proposal accept:** the page flushes before `accept_proposal` and reloads after; the
  accepted change can't be overwritten by a stale editor state unless the user types in the
  same cell during the round trip (not tested).
- **Undo across a save** is an ordinary edit (a new version); identity fixes are kept out of
  the undo history.

## Not reached

- The real WKWebView: focus and blur on ⌘W, drag and drop of blocks, IME input, the window
  close and quit paths (UI-5 is read only for that reason).
- `CropDialog`, `AnnotateDialog`, `AdjustDialog`, `ReduceDialog` and `cropper.ts` beyond the
  maths they call; `imageView.ts`'s toolbar and resize handle.
- `SettingsPage`, `DocumentSettings`, `HistoryPanel`, `ArchiveDialog`, `LibraryDialog`,
  `TablePicker`, `VariableTable`, `LogViewer`: not read for defects.
- Paste from Word or a web page into lists and quotes; Markdown paste of large documents.
- Undo after a stash is restored in a tab whose document changed version underneath.
