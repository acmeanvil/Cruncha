---
name: cruncha-history
description: Use a Cruncha document's version history, which is kept automatically because every change is committed with no Save step. Covers listing versions and who made them, what changed since a version, explaining what changed since a revision and which results moved, and proposing a rollback. Use it for questions like "what changed since rev A?", "who changed this load?", or "undo yesterday's edits".
---

# Document history

Every change to a Cruncha document is an atomic, versioned commit (ADR-0003):
- Versions are numbered `0, 1, 2…`.
- Each records its **actor** (`user:<name>`), a message, a timestamp, and a kind (`create`, `edit`, `restore`, `maintenance`). Agents never commit: an accepted proposal is the engineer's commit, and its message names the proposal.
- **Snapshots** (tags, or refs, in the store) name known-good versions between major changes, such as "Checked" or "Rev A, issued for review", with an optional note. Users take them from the History panel. Snapshot names are unique within a document. A snapshot is the natural baseline for "what changed since…?". Snapshots are also the **revisions** on a report's cover (name, date, note, who took it), oldest first, so short names like `A`, `B`, `IFC` read well there. Any snapshot or past version can be printed again (Export report… while viewing it): it uses that version's cells, title block and stored Python results, lists only the snapshots taken up to it, and runs nothing, so the same version gives the same PDF.

History is never rewritten:
- A rollback is a **new** version, so it can itself be undone.
- `maintenance` versions (compaction) don't change content. Leave them out of summaries.
- **Retention:** a document may have a history-retention policy, set in Preferences or in the document's settings (ADR-0011): a cap on saves, on size, or on days of *activity*, counted back from the last edit, not from today. Pruning happens only after new edits, so a document nobody is editing never loses history. Versions past the cutoff can be pruned, and a maintenance version marks where (its message reads "history before version *v* (*date*) pruned"). History then starts at the earliest available version, and asking for anything older fails with "pruned". **Snapshots (tags) are always kept**, and can still be viewed and restored after their version is trimmed. If a request reaches past the earliest available version, say so plainly and offer the nearest snapshot instead. Never imply the older history still exists.
- **Archive** (ADR-0023): the user can archive the oldest snapshot groups from the History tab. Their snapshots are kept (readable, printable, restorable), and every removed save stays in the **save log**: version, time, actor, message, kind (`create`, `edit`, `restore`, `proposal`), its snapshot group and the IDs of the cells it changed. Trimming by a retention policy writes the save log too. The individual saves can't be read any more: answer "who changed this, and when?" from the save log, and "what was it at Rev A?" by reading the snapshot.

## Tools

- `history(cell_id?, since?)`: the version list, newest first, or the versions that touched one cell. With `since` (a version number), also the cells that changed from that version to the latest, with their sources before and after. A last line says how much was archived, if anything.
- `history(archived: true, cell_id?)`: the archive: snapshots kept from removed history, and the save log (newest first; with `cell_id`, the saves that changed that cell).
- `read_doc(snapshot: "Rev A")`: the document as it was at a snapshot, archived or not, read-only, with its results. Edits are still proposed against the latest version.
- There is no diff between two arbitrary versions or tags yet: use `history(since: v)` with a snapshot's version (from `history()`), and `read_doc(snapshot: …)` for the snapshot's results.
- *(Planned, not available yet)* `propose_edit(restore: version | snapshot)`: proposes a rollback as a normal proposal, which the user accepts. For now, tell the user which version or snapshot to restore from the History tab. Restoring adds a new version with the old content (message "restore to version *v*" or "restore to “*name*”").
- Agents don't take snapshots: a snapshot asserts that a human considers the version good. Suggest one when a check is complete instead.

## Answering "what changed?"

1. Resolve the baseline: a tag name, a date (the latest version at or before it), or "my last session".
2. `history(since: <its version>)` for the changed cells, and `read_doc(snapshot: …)` beside `read_doc()` for the results.
3. Report in this order:
   1. **Changed inputs.** Old → new value, with the actor and version.
   2. **Results that moved.** Old → new, with the percentage change. Lead with those that affect `@test`s, and any test that changed between pass and fail.
   3. Structural changes (cells added or removed), and prose edits (summarized).
4. Point out cells that came from accepted AI proposals (`ai:accepted`), and open proposals that would change the result (`proposals()`).

## Rollback

- Rolling back the whole document is a big step. Confirm the target version with the user, and list what will be lost compared with now.
- Prefer restoring **specific cells** to an older version over a whole-document rollback, when only a few cells are wrong.
- Never use rollback to hide a change. The history keeps both, and that's intended.
