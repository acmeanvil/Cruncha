# ADR-0045: Find, replace and rename: find looks everywhere, replace changes words, and a variable is renamed in the variable browser

**Status:** Accepted (2026-12-03, by the owner; an open calc scopes find and replace as an active code cell does)
**Date:** 2026-12-03
**Deciders:** acmeanvil

## Context

Cruncha has no find. ⌘F does nothing, and the only search boxes are in the History tab, the reference panel and the variable browser (which already filters its own table by name, description, section and type).

Three things about a Cruncha document make "find and replace" more than a text box:

- **The document isn't one stretch of text.** Prose is editable text. A calc is one block whose source is an attribute, drawn as typeset math until it is opened. A calc's description, an image's caption and its alt text are attributes too. A code cell is text of its own language. A stock editor find plugin would see prose and code only.
- **Replacing text in a calc can change a result without saying so.** Replacing `L` with `L_span` as text also hits the `L` in `L_1`, in a unit, in a string and in a function name. The document would still evaluate, to different numbers.
- **A safe rename already exists.** Pasting cells and inserting a template or a table row (ADR-0014, ADR-0024, ADR-0027) rename names with each language's own tools (`rename.rs`: calcs lexically, Python with its tokenizer, Rust with `proc_macro2`), then scan every changed cell again and refuse a rename whose result doesn't define and read exactly the old names with the new ones in their place. The same path checks a new name against the document's (`paste_clashes`) and suggests a free one.

The owner set the method (2026-12-03): the split between finding, replacing words, and renaming a variable is the centre of the feature.

> find in the document window would operate over everything, find and replace in the document window would operate on prose, descriptions and captions by default, if the find/replace action happened inside an active code block the find/replace would happen there only and renaming a variable takes place in the variable browser and propagate to the document from that. The variable browser [would] have a search bar of its own […] and would have the same variable name checks and warnings as happens in the Template and Tables insert

## Decision

Three actions, each with its own place and its own reach.

| Action | Where | Reaches | Changes |
| --- | --- | --- | --- |
| Find | The document window (⌘F) | Everything written in the document | Nothing |
| Replace | The document window (⌥⌘F; Ctrl+H) | Prose, descriptions and captions; or only the code cell the cursor is in | Words |
| Rename | The variable browser | A variable's definition and every use, in calcs, Python and Rust | A name, checked |

### 1. Find looks at everything

- **What is searched:** prose text; calc sources; calc descriptions; Python and Rust sources; image captions and alt text; the source of a block the editor shows as raw.
- **What is not:** results and values (they are computed, and the variable browser shows them), stored outputs, and other versions than the one shown.
- **The bar:** opens over the top of the document on ⌘F, with the selected text as the search. It shows the count ("3 of 17"), next and previous (⌘G, ⇧⌘G; Enter, ⇧Enter), match case and whole word. Esc closes it and leaves the cursor at the match. No regular expressions in the first version.
- **Where the matches are:** the bar says how many are in each kind ("9 in text, 5 in calcs, 2 in code, 1 in descriptions"), so a user sees at once what Replace will and won't touch.
- **Showing a match:**
  - in prose and code, the match is highlighted in place;
  - in a calc, the block is marked and the bar quotes the source line with the match, since typeset math has no place for a highlight; Enter opens the calc at the match;
  - in a description, caption or alt text, the block is marked and the bar quotes it.
- **A past version** can be searched; nothing in it can be replaced or renamed.

### 2. Replace changes words, not calculations

- **Default reach:** prose, calc descriptions, image captions and alt text. Calc sources and code are found and counted, never replaced from here. The bar says so beside the count: "5 in calcs and 2 in code are not replaced: rename a variable in Variables, or edit the cell."
- **Inside an active code cell:** when the cursor is in a Python or Rust cell as the bar opens, find and replace act on that cell only, as a code editor's would. The bar names the scope ("In this Python cell") and has a button to widen it to the document, which returns to the default reach above.
  - A changed code cell is an edit by the user: it waits for Run, as any edited code does (ADR-0038).
- **An open calc** is treated the same way: with a calc open for editing, find and replace act on that calc's source and description only. *(This extends the owner's rule for code cells to the other cell a user edits as text; it is the one point here the owner didn't state.)*
- **Replace** changes the current match and moves to the next. **Replace all** changes every match in reach, as one edit: one undo step and one saved version, whose message says what was replaced and how many times.
- **Links:** replacing text never changes a link's address, only its words.

### 3. A variable is renamed in the variable browser

- **Where:** the Variables tab of the bottom panel. Its search box (already there) finds the variable; Rename is on its row and in its inspector, and F2 on a selected row.
- **What it does:** renames the definition and every use, in calcs, Python cells and Rust cells, through the path templates and pasted cells use:
  1. the new name is checked (below);
  2. each cell that defines or reads the name is renamed with its language's tools;
  3. each changed cell is scanned again, and must define and read exactly what it did, with the new name in place of the old;
  4. if any cell fails, nothing changes, and the message names the cell and why.
- **The checks and warnings are the insert's:**
  - a name the document already defines is refused, with a free name suggested (`M_2`), as the paste and template dialogs do: a rename never merges two variables;
  - a name that isn't a calc name, or isn't a name the reading Python or Rust cells can use, is refused with the reason;
  - a name that shadows a built-in (`e`, `j`) gets the warning a definition gets;
  - a name whose calc defines several names renames only that one.
- **One edit:** a rename is one undo step and one saved version ("Rename M_u to M_max: 1 definition, 6 uses").
- **Code cells that read the name change,** so they wait for Run and their stored results no longer match (ADR-0018). The confirmation says how many code cells will need running again before the rename is made.
- **Words are not names:** a rename doesn't touch prose, descriptions or captions. After it, the browser offers "`M_u` also appears 3 times in text: Review", which opens Replace with the old and new names filled in, whole word on.
- **Before this ships,** the leftover in `docs/TODO.md` is fixed: a rename to a name with a numeric subscript (`g_n` → `g_0`) is refused by the check, which compares `g_0` with the `g₀` the calc defines.

### 4. What a calc's source is changed by

Only two things change a calc's source: the user editing that calc (Replace inside the open calc included), and Rename. There is no "replace in all calcs". A user who wants a text change across calcs that isn't a rename (a unit, a function) makes it calc by calc with Find, or asks an agent, whose edits are proposals the user reads (ADR-0016).

### 5. How it is built

- `app/src/lib/editor/find.ts`: the matches of a search over the editor's document, each with its kind and place; pure, tested without a window.
- A decorations plugin for highlights and marked blocks; `FindBar.svelte`.
- Replace is editor transactions through `DocSync`, so a save is bound to its document and version as every edit is.
- Rename: the backend returns the renamed sources (`Session::rename_cells`, with a new `rename_variable` that finds the cells and runs the checks), and the editor applies them in one transaction, as a paste's renames are applied.
- Shortcuts and labels go through `keys()`; the commands join ADR-0033's command table when it exists.

## Options Considered

### Option A: Three actions with three reaches (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Medium: a search over attributes as well as text, a bar with scopes, a rename command over an existing path |
| Cost | One work package; find alone is a small first step |
| Scalability | Matches are computed from the open document; thousands of cells are a linear scan |
| Team familiarity | The rename, its checks and its dialogs exist; the editor's plugins and `DocSync` are the usual path |

**Pros:**
- **A replace can't change a number by accident:** it never reaches a calc or code the user isn't editing.
- **A rename is all or nothing,** and checked by scanning the result.
- **Each action is where a user looks for it:** words in the document, names in the list of names.

**Cons:**
- **No bulk text change across calcs:** a unit or a function is changed calc by calc.
- **Two places to learn:** a user who types a variable into Replace is told to go to Variables.

### Option B: One find-and-replace over everything, calcs and code as an opt-in with a list of changes

**Pros:** one tool; bulk changes across calcs.
**Cons:**
- a text replace in a calc is right only when the reader checks every line of the list, and long lists aren't read;
- it invites using Replace for renames, without the checks.

### Option C: The editor's stock search plugin

**Pros:** little code.
**Cons:** it sees prose and code only: calcs, descriptions and captions are attributes. Find would miss most of a calculation document.

### Option D: Rename from the find bar (type a name, tick "as a variable")

**Pros:** one place.
**Cons:** the bar would need the browser's knowledge of what is a variable, its clashes and its uses; and a tick box is easy to leave in the wrong state. The variable browser already lists exactly the things that can be renamed.

## Trade-off Analysis

The risk in this feature is one sentence: a replace that changes what a document computes without anyone deciding it should. Option A removes it by reach, not by warnings: the document bar can't write to a calc or to code it isn't inside. What is given up is bulk text edits across calcs, which are rare next to renames and are the case where a reader's check matters most.

## Consequences

- ⌘F, ⌘G and ⌥⌘F (Ctrl+F, F3, Ctrl+H) are taken by Cruncha in the document window.
- The variable browser becomes a place where the document is changed, not only read; its rename needs the same care in past versions (off) and while a save is failing (off) as the editor's edits.
- A rename of a name code cells read costs the user a Run of those cells.
- The rename check's numeric-subscript gap must be closed first.
- Help (ADR-0033) gets a page on the three actions, since "why didn't Replace change my calcs?" will be asked.

## Action Items

1. [x] The owner accepts or amends this ADR, and says whether an open calc scopes find and replace as an active code cell does (§2). *(Accepted 2026-12-03: "extending to open calc cells is correct"; results aren't searched, the review of the old name in text after a rename, the Run of code cells that read a renamed name and no regular expressions in the first version were each confirmed.)*
2. [x] Find: `find.ts`, the decorations, the bar, the counts by kind, opening a calc at a match; a past version is find-only. *(Built 2026-12-03. Enter and ⇧Enter go to the next and previous match; a calc opens at the match when the bar closes (Esc, or "Go there"), since Enter can't do both. Regular expressions were added on 2026-12-03, after the owner had tried the first version: matched in the backend by the `regex` crate (`find.rs`), whose time is linear in the text, so a pattern can't hang the window; no look-around or back-references; `$1` groups in the replacement, shown per match before replacing; a match stays in its block; the same reach as plain text.)*
3. [x] Replace: the default reach, the active code cell and open calc scopes, Replace all as one edit and one version. *(Built 2026-12-03: `canReplace`, `replaceMatches`, `DocSync.editAs`. A replace that would empty a calc's source is skipped. A calc open as ⌘F is pressed closes and saves as the bar takes the focus; the search stays on that calc.)*
4. [x] Fix the rename check for numeric subscripts (`docs/TODO.md`). *(Done 2026-12-03: `rename::check` compares a calc's names as the engine reports them.)*
5. [x] Rename in the variable browser: `rename_variable`, the checks and warnings of the insert, the confirmation with the code cells to run again, one edit; "also appears in text: Review". *(Built 2026-12-03: `RenameDialog.svelte`, the Rename button and F2. Two refusals beyond the ADR's list: a name code cells use can't be renamed to one they can't spell, a numeric subscript included (a calc's `g_0` is the name `g₀`), and a cell that mentions the name but can't be scanned (a calc with an error; a Python cell where Python isn't set up) stops the rename, which would otherwise leave it behind.)*
6. [x] Tests: matches of every kind; Replace never changes a calc or code outside its scope; a rename changes every definition and use or nothing; a clash, a bad name and a shadowed built-in are refused or warned as at insert. *(`find.test.ts`, `findBar.test.ts` over the real editor component, `session.rs` `a_variable_is_renamed_everywhere_or_not_at_all`, `rename.rs` The owner tried find, replace and rename in the macOS build, 2026-12-03: "this all works great".)*
7. [x] `docs/CHANGES.md`, CLAUDE.md (an invariant with its tests), the skills where they describe the editor. *(Done 2026-12-03; the skills describe agents' tools, which this doesn't change, except the note on numeric renames, removed.)*
