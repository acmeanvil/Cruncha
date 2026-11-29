# A1 Store and history (Reviewer A, ADR-0032 design review)

- Revision: 828c1cc. Machine: the owner's Mac (macOS 26, x86_64, 8 cores; heavily loaded by both reviewers' builds for most of the session, the first store build took 42 minutes).
- Scope: `crates/cruncha-store` (all of `store.rs`, `retention.rs`, `assets.rs`, `blobs.rs`, `logindex.rs`; `schema.rs`, `proposals.rs`, `results.rs` and `archive.rs` in part), `tests/crash.rs`, and the app's calls into the store for assets, prune and accept (`app/src-tauri/src/session.rs`).
- Method:
  - Read: `store.rs` line by line against CLAUDE.md's "Store invariants", one by one; the VACUUM threshold against delta-rs 1.1.4's `vacuum.rs` (`is_tombstone_expired`, strict `<`).
  - Ran: a model-based test (4 seeds × 250 random steps: commits with upserts, deletes, large sources and assets; tags; restores to a version and to a snapshot; prunes; archives; compacts; reopens; squash every 5), which after every prune and archive reads **every** available version, every snapshot and every asset they list and compares them with what was committed; and 8 single cases.
  - Ran the crate's own suite (`cargo test -p cruncha-store`; log `review/a/work/store-suite.log`): unit tests 13, archive 4, assets 4, blobs 6, crash 2 (33 s: 8 kills mid-commit, 8 mid-prune), proposals 5, results 7, retention 10, all passed. `tests/store.rs` did not run in that pass (cargo stopped at this reviewer's failing probe, which sorts before it).
- Test files added to the copy (the probes must be integration tests of the crate to share its build): `crates/cruncha-store/tests/review_a_model.rs`, `crates/cruncha-store/tests/review_a_cases.rs`. Copies: `review/a/work/probe/tests/`.
- Re-run, from the copy's root, with `CARGO_TARGET_DIR=<review/a/work>/target`:

  ```sh
  cargo test -p cruncha-store --test review_a_cases -- --nocapture   # 5 pass, 3 fail: STORE-1, STORE-2, STORE-5
  cargo test -p cruncha-store --test review_a_model                  # 4 pass (52 s)
  ```

- Counts: 0 critical, 1 high, 3 medium, 5 low.

| Measurement | Value |
| --- | --- |
| Model test, 4 seeds × 250 steps | 4 passed, 51.7 s |
| Single cases | 5 passed, 3 failed (each failure is a finding below) |
| First build of `cruncha-store` tests on this machine during the review | 42 min 07 s (load average 100 to 400) |

## Findings

### STORE-1 (high) A prune deletes the image of an open proposal once the document has been reopened

- Where: `crates/cruncha-store/src/store.rs:1782-1796` (`gc_assets`: keeps what `doc/` and `pins/` data files list, plus `fresh_assets`), `:1799-1805` (`put_asset`: `fresh_assets` is in memory only); the app path is `app/src-tauri/src/session.rs:784-793` (`store_template_assets`: "before its cells are inserted (or proposed)").
- What: an asset is protected from a prune by a row in `doc/` or `pins/`, or by having been stored in this session and not committed yet. An open proposal that inserts an image cell has neither after the document is closed: the proposal lives in `proposals/`, which `gc_assets` does not read, and the in-memory list is gone. The next prune or archive deletes the file. CLAUDE.md promises that prune deletes only assets nothing left needs, "except ones stored since the last commit (an uncommitted import)"; an open proposal is the same case and is not covered.
- Failure: an agent proposes a template that carries an image (ADR-0031 item 13). The user closes the document, reopens it, edits, and the retention policy prunes on close (or the user archives). They then accept the proposal. At the store, `accept` fails with "cell NEW uses asset …, which isn't stored"; in the app, `with_assets` (`session.rs:1727-1750`) silently leaves the hash out, so the accepted cell shows a missing image.
- Confidence: reproduced at the store (`review_a_cases.rs`, test `an_open_proposals_image_survives_a_prune_after_reopen`: "assertion `left == right` failed: the open proposal's image was deleted by the prune, left: 1, right: 0"). The app path is read only.
- Fix: in `gc_assets`, also keep every asset named by an open proposal: record the hashes in the proposal row (a nullable `assets` column on `proposals/`, like `results/`'s `blobs`), filled by `Store::propose` from a new `assets` field on `ProposedCell`; `referenced_assets` already reads any table's `assets` column, so adding `proposals` to its directory list is then enough. No format bump is needed if the column is added on open, as `base_hash` was.
- Test: the test above.

### STORE-2 (medium) An image imported again is not protected before its commit

- Where: `crates/cruncha-store/src/store.rs:1799-1805` (`if written > 0 { fresh_assets.insert(…) }`).
- What: `put_asset` marks an asset as "stored since the last commit" only when it wrote the file. If the bytes are already on disk because an older version lists them, nothing is recorded. A prune that runs before the editor commits the new block (Trim history now, or an archive, in the seconds before the idle commit) deletes the file if only prunable versions listed it and a squash has since replaced their rows.
- Failure: the user deletes a logo, works on, imports the same logo again and at once trims history. The commit of the new block then fails at the store ("uses asset …, which isn't stored"); in the app the block is saved without its asset and shows a missing image.
- Confidence: reproduced (`review_a_cases.rs`, test `a_reimported_asset_survives_a_prune_before_its_commit`, with a squash interval of 5: `MissingAsset`). With the default interval of 50 the old rows' file is usually still on disk, which keeps the asset; the window is narrow.
- Fix: insert into `fresh_assets` on every `put_asset` (with 0 bytes when nothing was written, so `cruncha.blobBytes` is still counted once).
- Test: the test above.

### STORE-3 (medium) Nothing is flushed to disk: a power cut can leave an empty manifest, asset or blob

- Where: `crates/cruncha-store/src/store.rs:475-476` and `:645-649` (manifest: write a temp file, rename), `crates/cruncha-store/src/assets.rs:71-72`, `crates/cruncha-store/src/blobs.rs:97-98`. No `sync_all` or `sync_data` anywhere in the crate.
- What: every write is "temp file, then rename", which survives a killed process (what `tests/crash.rs` tests) but not a power cut or kernel panic: without an `fsync` of the file before the rename, the rename can reach the disk before the data. The module comment says "a crash loses at most the changes not yet handed to `commit`".
- Failure: after a power cut during a prune's manifest write, `cruncha.json` is empty and the document does not open: "json: EOF while parsing a value at line 1 column 0" (reproduced by emptying the file: test `an_empty_manifest_reports_what`). An asset or blob written just before can be empty: the hash check reports it as corrupt, and the image or source is lost although its commit is in the log.
- Confidence: read only for the cause (a power cut was not simulated); the symptom is reproduced.
- Fix: `File::sync_all` on the temp file before each rename (manifest, assets, blobs), and an `fsync` of the directory after it; on open, if `cruncha.json` doesn't parse and `cruncha.json.tmp` does, say so and offer it. Whether delta-rs syncs its own log files should be checked separately.
- Test: a unit test that the manifest writer calls a sync hook before the rename (inject the file operations), plus the open-time message for an empty manifest.

### STORE-4 (medium) `tests/crash.rs` samples four versions and leaves proposals, results and deletions out

- Where: `crates/cruncha-store/tests/crash.rs:101-152` (`check`), `:42-90` (the two child processes).
- What: after each SIGKILL the check reads the latest version, the one before, the middle one and the earliest, every snapshot, and the save log. It does not read every version (a file needed only by another version could be gone unnoticed), and the children never delete a cell, restore, propose, accept or store a result, so `Store::accept`'s two writes, `put_results`' blob-then-row order, `prune_proposals` and `retain_results` are never killed mid-way. Kill points are eight fixed delays per test.
- Failure: none seen. The model test here reads every version after every prune without a kill and found nothing; with kills the wider check has not been run.
- Confidence: read only.
- Fix: in `check`, loop over `earliest..=latest` (the documents are small); have the prune child also delete and restore cells, propose and accept, and store and clear results; draw the delays from a seeded generator and print the seed.
- Test: the crash test itself, extended.

### STORE-5 (low) A manifest rewrite drops fields this build doesn't know

- Where: `crates/cruncha-store/src/store.rs:113-126` (`Manifest`, no catch-all field), `:645-649`.
- What: `set_retention`, `prune` and `migrate` write the manifest from the struct. A field added by a later Cruncha that kept the same format number is lost.
- Confidence: reproduced (`review_a_cases.rs`, test `unknown_manifest_fields_survive_a_rewrite`).
- Fix: `#[serde(flatten)] extra: serde_json::Map<String, Value>` on `Manifest`.
- Test: the test above.

### STORE-6 (low) Opening an older container upgrades it at once, with no way back

- Where: `crates/cruncha-store/src/store.rs:566-568`, `:593-611` (`migrate`).
- What: `Store::open` adds the missing columns and writes format 7 before anything is shown. Opening a format-6 document to look at it makes it unreadable by the Cruncha that wrote it (which refuses a newer format, correctly). No data is rewritten, as promised.
- Confidence: read only (no older container was built here; the crate's own format-1 migration test covers the mechanism).
- Fix: ask before the first write of a newer format, or migrate on the first commit rather than on open.
- Test: opening a format-6 container and closing it without a commit leaves `format_version` at 6.

### STORE-7 (low) The retention limits count maintenance versions

- Where: `crates/cruncha-store/src/retention.rs:185-187` (`saves`), `:214-216` (the floor).
- What: "Keep at most the last N versions" and "the newest `floor` versions are always kept" count Delta versions, which include squashes, the VACUUM commits and the prune marker. With a squash every 50 commits and several maintenance versions per prune, a limit of 100 saves keeps somewhat fewer than 100 of the user's saves.
- Confidence: read only.
- Fix: count entries with `is_edit()` (or say "versions, including maintenance" in the settings text).
- Test: a `cutoff` unit test with maintenance entries among the edits.

### STORE-8 (low) A commit whose squash fails returns an error although the version was written

- Where: `crates/cruncha-store/src/store.rs:819` (`self.maintain().await?` after the append succeeded).
- What: every 50th commit squashes after appending. If the squash fails (disk full), `commit` returns the error; the caller reports a failed save, but the version exists and a retry writes the same cells again as a second version.
- Confidence: read only.
- Fix: log a failed squash and return `Ok(rev)`; try again on the next commit.
- Test: inject a failing squash; the commit returns its version.

### STORE-9 (low) The VACUUM threshold assumes the clock never steps back

- Where: `crates/cruncha-store/src/store.rs:1238-1262` (`keep_from_ms` is the smallest Delta commit time of the kept versions).
- What: a file removed by a kept commit is spared because its deletion time is not before `keep_from_ms`. A squash whose remove actions are stamped a millisecond before its own commit time, and which is the first commit after the clock was set back, has a deletion time below the threshold; the versions between the cutoff and that squash would lose their files. It needs a clock step that lands exactly on a squash, a compact or a prune marker.
- Confidence: read only; not reproduced.
- Fix: compute the threshold from the tombstones themselves: spare every file whose remove action is in a commit at or after the cutoff (by version, not by time).
- Test: a container whose log timestamps are rewritten to step back at a squash, then pruned; every kept version still reads.

## What held

Tested by the model run (every version, snapshot and asset compared with what was committed, after every prune and archive, and again after reopening) unless marked otherwise:

- History is never rewritten: restore to a version and to a snapshot are new versions; every earlier version reads the same afterwards.
- A squash (every 5 commits in the test) and `compact` leave every earlier version identical.
- After a prune or an archive, every version from the cutoff on reads exactly as committed, large sources and assets included; every version before it is refused; history has no gap.
- Snapshots survive pruning and archiving through `pins/`, with their assets and blobs, and can be restored.
- A document nobody edits loses nothing: repeated prunes with the strictest policy, with Cruncha's clock moved forward by up to three years and reopens between, do nothing; a tag alone does not count as an edit (single case `a_dormant_document_…`).
- A container with a newer format number is refused and its manifest left byte for byte as it was (single case).
- A missing commit file in the middle of `doc/_delta_log` makes `open` fail with "Expected contiguous commit files, but found gap" (single case).
- A commit that lists an asset that isn't stored is refused and writes nothing (the crate's own test, read).
- An accept with no changes records the current version and the decision row (single case).
- By reading: one `commit` is one Delta append, with the `rev` check after it; blobs and assets are written before the commit; only `prune_to` calls VACUUM or log cleanup, with explicit parameters and a fixed clock, after the pins, the save log, the checkpoint and the manifest write in that order; Delta's retention properties are set once at table creation and never changed; `storage.forget()` follows the one URL-based delta-rs call; the VACUUM comparison in delta-rs is strict, so a file removed in the same millisecond as the cutoff's commit is kept.

## Not reached

- `tests/store.rs` (the crate's own; see Method).
- A kill between individual prune steps (only read), and any kill with the wider check of STORE-4.
- Migration from formats 2 to 6 on real older containers (none was built); only the code and the crate's format-1 test were read.
- `results.rs` (`externalize`, `internalize`, the 64 MB cap), `proposals.rs` folding, `archive.rs`, and most of `schema.rs` were read only where `store.rs` calls them.
- `stored::retain_after_prune` against a real pruned document with stored results.
- Size-based and activity-based retention in the model test (it used the `saves` limit only); the crate's own tests cover them.
- `examples/` (benchmarks) and the performance numbers of S3, S3b, S3c.
- Whether delta-rs fsyncs its log and data files.
