# ADR-0033: Full help documentation: one Markdown source, a searchable PDF manual in the Help menu, and contextual help from the standard keys and right-click menus (supersedes 0026)

**Status:** Accepted (2026-11-28, by the owner, as proposed; written after the ADR-0032 design review)
**Date:** 2026-11-28
**Deciders:** acmeanvil
**Supersedes:** ADR-0026 (Proposed, never built)

## Context

Cruncha has reference material but no help. ADR-0026 (2026-11-24) designed a help system:
- Markdown pages in `help/`;
- references generated from the data that defines them;
- a help engine crate;
- a Help panel, "Why?" on errors, "?" popovers;
- an MCP `help` tool;
- a static site.

It left a PDF manual for later, and it gave inline help app-specific keys and buttons.

The owner asked (2026-11-28) for full help documentation with:

1. **A searchable PDF**, reached from the Help menu.
2. **Inline contextual help through the standard OS hotkeys and right-click menus**, so help is where an engineer already looks for it, on each platform.

This ADR keeps ADR-0026's design where it still holds (§1–§3, carried here so this record stands alone), and adds the manual (§4), the platform conventions (§5–§7) and the one command table they all depend on (§8).

**What exists today** (from ADR-0026, still true):
- the ƒx Functions palette reads `crates/cruncha-eval/reference/functions.json`, whose examples `tests/reference.rs` evaluates;
- the Units palette reads `cruncha_units::catalog`;
- the Templates tab shows each template's prose, references and worked examples;
- `skills/` is the agents' spec;
- elsewhere there are tooltips, shortcuts mentioned only in tooltips, and 94 error texts with no explanation.

New since ADR-0026:
- Settings → Images, image blocks (ADR-0031), the debug log (ADR-0029), Windows (ADR-0030).
- **The app has no right-click menus and no F1 handling today.** Typst 0.15, already embedded for reports (ADR-0015), writes tagged PDFs and can write PDF/UA-1.

**Constraints** (from ADR-0026, unchanged):
- **Offline:** help is bundled and versioned with the app.
- **No drift:** anything that exists as data is generated from it.
- **Live examples:** every calc example gives the result the help shows.
- **Safety:** the app's page never renders content as HTML.
- **Agents:** agents read the same pages.

Added here:
- **Platform conventions:** keys, menus and the manual behave as each OS's users expect.
- **Accessibility:** the PDF is tagged, so screen readers and text search work.

## Decision

### 1. One source: Markdown pages in `help/` (ADR-0026 §1, carried)

- **The files:** `help/<section>/<id>.md`.
  - TOML front matter, as templates have: `id`, `title`, `summary`, `keywords`, `related`, `context`.
  - Then the body in Markdown, read by `cruncha-prose`.
- **Four sections**, by what the reader is doing (the Diátaxis split): `tutorials/`, `how-to/`, `reference/`, `concepts/`.
- **Calc examples** are fenced `calc` blocks, with a `⇒` line giving the expected result. Tests evaluate every one.
- **Images** are image blocks (ADR-0031). The pictures live in `help/assets/`, named by hash, so the manual and the panel use the same files.
- **Links:**
  - `help:<id>` between pages;
  - `help:fn/<name>`, `help:unit/<name>`, `help:error/<code>`, `help:setting/<key>`, `help:command/<id>` into the generated reference;
  - http, https and mailto only for the outside world.
- **Lacewing Lab's guides** are reworded where a topic carries over.

### 2. Generated references, never retyped (ADR-0026 §2, extended)

| Source | Pages |
| --- | --- |
| `cruncha-eval/reference/functions.json` | functions by category, each with its checked example |
| `cruncha_units::catalog` | units by quantity, prefixes, aliases |
| `cruncha-eval`'s errors plus `help/errors.toml` | every error: meaning, usual causes, the fix; each error gains a stable code |
| `Prefs`, `ImagePrefs`, the meta cell's settings | every setting, its default, and where it lives (this computer or the document) |
| **The command table (§8)** | every command: what it does, its menu path, its shortcut on each platform, the context menus it appears in |
| The built-in template library | the template catalogue |
| `cruncha-mcp`'s tool list | the agent tools |

**Completeness is enforced by tests.** A test fails when any of these has no help:
- an error code;
- a setting;
- a command;
- a context key (§6).

### 3. The help engine: `crates/cruncha-help` (ADR-0026 §3, carried)

- **What it holds:** the pages, written and generated; an in-memory search index over titles, summaries, keywords and text (a few hundred pages, so no search crate is needed); and the context map from keys to pages (§6).
- **Rendering:** pages become `cruncha-prose` trees, never HTML.
  - Calc examples are typeset as in a document.
  - A template's help is the template itself.
- **Agents:** `cruncha-mcp` gains `help(query?, id?)`, and the `cruncha-core` skill points to it. A test checks that the skills' and the help's examples of the same syntax agree.

### 4. The manual: a searchable, tagged PDF, built by Cruncha's own Typst

**What it is.** *The Cruncha Manual*: every page of `help/` in one book, typeset by the report engine's in-memory Typst world (ADR-0015).
- **Parts:** getting started, then how-to, concepts and reference.
- **Generated references included:** functions, units, errors, settings, commands, templates and agent tools.
- **Front:** a contents list and a page of keyboard shortcuts for each platform.
- **Back:** an index built from the pages' `keywords`.

**Searchable and accessible:**
- Typst writes real text, so the system viewer's search finds any word: ⌘F in Preview, Ctrl+F in Edge or Acrobat.
- The PDF is **tagged** (Typst's default) and built to **PDF/UA-1**, so screen readers, reflow and copy-and-paste work. The build fails if Typst's PDF/UA validator reports an error.
- The outline (bookmarks) mirrors the sections and pages.
- Every page starts at a **named destination equal to its id**, and every `help:` link is an internal link, so the PDF navigates like the panel.

**Built once per version, not per user:**
- `cargo run -p cruncha-help --example manual -- <out>` builds it. The release build bundles it as a resource (`Cruncha Manual.pdf`), so it always matches the installed app.
- The same input gives the same bytes (no timestamps; the version comes from the app). A CI job builds it and checks that every page id is in its outline.
- Calc examples are typeset with their checked results, exactly as a report prints a calc. A broken example fails the build, never prints.
- Images in pages print at their `dpi` (ADR-0031 §6).

**Opened from the Help menu:**
- "Cruncha Manual (PDF)" opens the bundled file in the system's PDF viewer, through the opener the app already uses for links. It isn't drawn in the app's page.
- From a help page in the panel, "Open in the manual" opens the PDF at that page: the page number is shown beside the link, and viewers that honour `#nameddest=` (Edge, Acrobat, Chrome) jump there.
- "Save a copy…" writes the PDF elsewhere, to send to a colleague or print.

### 5. The Help menu, per platform

The Help menu is the last menu on every platform. Its items:

| Item | macOS | Windows / Linux |
| --- | --- | --- |
| Search field (menus and help topics) | macOS's own, at the top of the Help menu: ⌘? (the system's shortcut) | "Search Help…", Ctrl+F1 |
| Cruncha Help (the Help panel; on what has focus, §6) | ⌃⌘? (also F1 where the keyboard sends it) | F1 |
| What's This? | (menu item only) | Shift+F1 |
| Cruncha Manual (PDF) | — | — |
| Keyboard Shortcuts | ⌘/ | Ctrl+/ |
| Function Reference, Units, Templates (the palettes) | ⌘⇧F, ⌘⇧U, ⌘⇧T | Ctrl+Shift+F, U, T |
| What's New in this version | — | — |
| Show Debug Log (ADR-0029) | ⌘⌥L | Ctrl+Alt+L |
| Report a Problem… (opens the issue page with the version, never the document) | — | — |
| Licences | — | — |

On **macOS** the menu is registered as the application's Help menu (Tauri's help-menu hook for `NSApp`). macOS then adds its standard search field there:
- typing in it finds menu items, with the arrow pointing at each, as in every Mac app;
- Cruncha also lists matching help topics under it, from the help engine's index.

Apple Help Books (the Help Viewer format) aren't used: they're macOS-only HTML. The PDF and the panel serve both platforms from one source.

On **Windows and Linux**, the menu reads `&Help`, and its accelerators follow the platform. F1 is the Windows help key; Shift+F1 is the long-standing "What's This?" key.

### 6. Contextual help from the standard keys

**Help on what has focus** is F1 on Windows and Linux, and ⌃⌘? on macOS (Xcode's "Quick Help for Selected Item"; F1 also works there where the keyboard sends it, fn-F1). On macOS ⌘? is not used for this: it is the system's shortcut for the Help menu's search field (§5), in every app. ⌥-click on a name in a calc is the Mac shortcut for its quick help, as in Xcode.
- It opens the Help panel at the page for what the user is working on, never a generic index, unless nothing has a page.
- The context comes from the focus and the caret:

| Where | Context key | Opens |
| --- | --- | --- |
| A function name under the caret in a calc | `fn:<name>` | its reference entry, with its example |
| A unit under the caret | `unit:<name>` | its unit entry (quantity, SI size, aliases) |
| A variable under the caret | `var:<name>` | a quick view of its defining cell, description and value, then the page on names and the graph |
| A calc showing an error | `error:<code>` | the error page: causes and the fix |
| A cell of a kind (calc, Python, Rust, prose, image, table) | `cell:<kind>` | that kind's page |
| A setting field or dialog | `setting:<key>`, `ui:<dialog>` | its page |
| A toolbar button, panel or menu item | `command:<id>` | the command's page |
| A history entry, snapshot, proposal card | `ui:history`, `ui:snapshot`, `ui:proposal` | the concept page |
| A template in the library | `template:<id>` | the template's own help |

**What's This?** (Shift+F1 on Windows and Linux; the Help menu item on macOS, which has no standard key for it) turns the pointer into a help pointer. The next click on any element opens that element's help instead of acting, and Esc cancels. This is the Windows convention and is useful on both platforms for a toolbar or a dialog full of unfamiliar fields.

**Quick help, without leaving the field:**
- Hovering a function name in a calc shows its signature and summary after a short delay. This is ADR-0026's hover, kept.
- Tooltips on buttons name the command and its shortcut, and end with "F1 for help" (⌃⌘? on macOS) where the command has a page.
- A calc's error line gets a "Why?" link, as in ADR-0026.
- Settings and dialogs no longer need a "?" on every field. F1 on the focused field, or its right-click menu (§7), is the standard way in. A "?" stays only on dialog headings, for the mouse-only path.

### 7. Right-click menus, native, each ending in help

- **Native menus.** Cruncha gains context menus, built with Tauri's native menus (`Menu::popup`), so they look, behave and are read aloud as each OS's menus are.
  - They open on a right-click, a two-finger click or Ctrl-click on macOS, and the Menu key or Shift+F10 on Windows and Linux, so the keyboard reaches them too.
  - Their items come from the command table (§8), so a context menu, a menu bar item and a shortcut can't disagree.
- **The rule:** every context menu ends, after a separator, with **Help on _<the thing>_**. Examples:
  - "Help on hypot()", "Help on ksi", "Help on this error";
  - "Help on Python cells", "Help on images", "Help on snapshots".

  Choosing it does what F1 does with that thing focused. This is the macOS and Windows convention for contextual help in a context menu.
- **The first menus:**

| Over | Items (before Help) |
| --- | --- |
| A calc | Cut, Copy, Paste; Insert Above/Below ▸ (calc, text, Python, Rust, image, page break); Move Up/Down; Delete; Copy as Markdown; Show in Variables |
| A name or unit in a calc | Go to Definition; Show in Variables; Insert into Calc ▸ (from the palettes) |
| A code cell | Run; Stop; Show Stored Result; plus the calc items |
| An image (ADR-0031) | Crop and Rotate…; Rotate Left/Right; Flip; Reset Edits; Reduce Stored Size…; Reload from File; Copy Image; Replace… |
| Prose | the editor's own text items (Spelling, Look Up on macOS, where the platform offers them), then the cell items |
| A history entry | Show This Version; Compare with Current; Restore…; Make Snapshot…; Export Report… |
| A proposal card | Accept; Reject; Show Changes |
| A template | Insert; Duplicate; Edit; Move to Trash |
| A setting field | Reset to Default |

- **Text in fields** keeps the system's own edit menu (Cut, Copy, Paste, Look Up) wherever the webview provides it. Cruncha adds its Help item only where it knows the context.

### 8. One command table feeds menus, shortcuts, context menus and help

`app/src/lib/commands.ts` (ADR-0026's `shortcuts.ts`, widened) lists every command:
- id, label and help id;
- its shortcut on each platform, through `keys()` (ADR-0030);
- where it appears: the menu bar path, the context menus, the toolbar.

Everything reads it:
- the menu bar (built by the backend from the same table, exported at build time);
- the context menus;
- the shortcut sheet (⌘/);
- the generated command reference (§2);
- the manual's shortcut pages.

A test fails when:
- a command has no help id;
- a shortcut is taken twice on one platform;
- a menu item in the backend isn't in the table.

### 9. The static site (ADR-0026 §5, carried, after the manual)

- **The site:** the same pages also build into a static HTML site with search, published per release to GitHub Pages.
- **From the app:** "Open in browser" in the Help panel goes to the matching version's site.
- **Order:** the site comes after the manual. The manual is the offline, citable form; the site is the linkable one.

### 10. Licence of the documentation (ADR-0026 §6)

Help pages and the manual are **GPL-3.0-or-later**, like the code and templates, so pages, examples and generated references move freely between them. The owner decided (2026-11-28): GPL-3.0-or-later unless a compelling reason for CC BY-SA 4.0 comes up later. CC BY-SA 4.0 is one-way compatible (it can flow into GPLv3, not back), so it remains an option for future pages.

## Options Considered

### Option A: One Markdown source; the Help panel, a Typst-built PDF manual and native context menus with OS-standard keys (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Medium-high: the help crate, the manual template, native context menus, the command table |
| Cost | Writing the pages; references come from data; the PDF comes from the engine Cruncha already has |
| Scalability | A few hundred pages; templates bring their own help |
| Familiarity | The same Markdown, front matter and Typst as templates and reports |

**Pros:**
- one source for the panel, the manual, the site and agents;
- the PDF is searchable, tagged and versioned with the app, with no new dependency;
- help is reached the way each OS teaches users to reach it.

**Cons:**
- native context menus are new to the app, and every surface needs its menu;
- the manual adds a build step and a CI job.

### Option B: Platform help formats (Apple Help Book, Windows HTML Help/CHM)

**Pros:** integrated with each OS's help viewer.
**Cons:**
- two formats to build and keep in step;
- both are HTML, which conflicts with the app's no-HTML-content rule;
- CHM is a legacy format, and recent Windows versions block it when it's downloaded;
- neither is a document an engineer can attach or print.

Rejected.

### Option C: The PDF manual only

**Pros:** least work.
**Cons:** no help where the user is (on the error, the field, the function). Searching a 300-page PDF for one error is the experience the owner wants to avoid.

Rejected; the PDF is the companion, not the help.

### Option D: HTML context menus drawn by the page

**Pros:** full control of their look; rich previews in the menu.
**Cons:**
- they don't look, behave or read aloud as each OS's menus do;
- keyboard access (Menu key, Shift+F10) and accessibility would be reimplemented.

Rejected. Quick help keeps the page's own popovers where a menu isn't the right shape (hover, "Why?").

### Option E: A PDF from another tool (pandoc + LaTeX, mdBook's print view)

**Pros:** familiar pipelines.
**Cons:**
- a second Markdown dialect and renderer;
- LaTeX is a large external toolchain;
- calc examples wouldn't be typeset or checked by Cruncha's engine.

Rejected. The report engine already does exactly this for calculation packages.

## Consequences

- **For users:** a manual they can search, print, save and send, matching their version; F1 (⌃⌘? on macOS) and right-click give help on whatever they're working on; the Help menu works as it does in every other app on their platform.
- **For the code:**
  - the app gains native context menus and one command table;
  - errors gain stable codes;
  - completeness tests mean a new command, setting or error can't ship without help.
- **For the writing:** the hand-written pages are the main cost: the tutorial, the document model, units, history and snapshots, trust and code cells, templates, reports, images and agents. ADR-0032's review comes first, so the manual describes fixed behaviour.
- **ADR-0026** is superseded (its status line says so). Its design lives on in §1–§3 and §9–§10 here.
- **To revisit:**
  - a guided first-run tour;
  - translations (front matter leaves room for `lang`);
  - a "copy this example into my document" button on calc examples in the panel.

## Action Items

1. [ ] `crates/cruncha-help`: the page format (with image blocks), loading, search, the context map; tests that every page parses, every `help:` link resolves and every calc example gives its `⇒` result.
2. [ ] The command table (`commands.ts`) with per-platform shortcuts; the backend's menu bar built from it; tests for missing help ids, double-booked shortcuts and menu items outside the table.
3. [ ] Generated references: functions, units, errors (stable codes, `help/errors.toml`, completeness test), settings, commands, templates, MCP tools.
4. [ ] The Help panel; F1 (⌃⌘? and ⌥-click on macOS) on what has focus, with the context keys of §6; What's This? (Shift+F1; a menu item on macOS); hover help in calcs; "Why?" on errors; tooltips naming shortcut and help.
5. [ ] Native context menus (Tauri `Menu::popup`, Menu key and Shift+F10) for the surfaces in §7, each ending in "Help on …".
6. [ ] The Help menu per platform: macOS help menu registration (system search field, plus help topics in its results), Windows/Linux accelerators, every item of §5.
7. [ ] The manual: the Typst template, `--example manual`, PDF/UA-1 with the validator in the build, outline and named destinations per page, index from keywords; bundled as a resource; "Cruncha Manual (PDF)", "Open in the manual" and "Save a copy…"; a CI job that builds it and checks its outline.
8. [ ] The first hand-written pages: getting started; the document model; units; history, snapshots and archive; trust, Python and Rust cells; templates and tables; reports; images; agents. Then MCP `help` and the skills pointer.
9. [x] The owner confirms the documentation licence (§10). *(2026-11-28: GPL-3.0-or-later.)*
10. [ ] The static site and its release workflow (after the manual).
