// SPDX-License-Identifier: GPL-3.0-or-later
//! Reviewer A's single cases against the store invariants (ADR-0032, `docs/adr/0032/repro/a`),
//! kept as the guards of package 11 (STORE-1 to STORE-9). Each test asserts the promise.
use cruncha_store::{Cell, CellKind, Change, ProposalStatus, ProposedCell, ProposedChange, Retention, Store};

fn image(tag: &str) -> Vec<u8> { let mut b = format!("\u{89}PNG {tag} ").into_bytes(); b.resize(4096, 3); b }
fn image_cell(id: &str, key: &str, asset: &str) -> Cell {
    let mut c = Cell::new(CellKind::Prose, key, format!(r#"{{"type":"image","attrs":{{"asset":"{asset}"}}}}"#));
    c.id = id.into(); c.assets = vec![asset.to_owned()]; c
}
fn text(id: &str, key: &str, s: &str) -> Cell { let mut c = Cell::new(CellKind::Prose, key, s); c.id = id.into(); c }
async fn edits(store: &mut Store, n: usize) {
    for i in 0..n { store.commit(&[Change::Upsert(text("E", "z0", &format!("edit {i} at v{}", store.version())))], "user:test", "edit").await.unwrap(); }
}
fn tight() -> Retention { Retention { saves: Some(10), floor: 10, ..Retention::keep_everything() } }

/// An open proposal that inserts an image (a template with images, proposed by an agent:
/// `Session::store_template_assets` then `propose`). The asset is stored, the document is
/// closed and reopened, edited, and pruned. Accepting the proposal must still find the image.
#[tokio::test]
async fn an_open_proposals_image_survives_a_prune_after_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.cruncha");
    let mut store = Store::create(&path, "user:test").await.unwrap();
    edits(&mut store, 3).await;
    let h = store.put_asset(&image("proposed")).await.unwrap();
    let cell = image_cell("NEW", "a5", &h);
    let p = store.propose(vec![ProposedChange::Insert { after: None, cell: ProposedCell { id: "NEW".into(), kind: CellKind::Prose, source: cell.source.clone(), attrs: serde_json::json!({}), assets: vec![h.clone()] } }], "add the figure", "ai:agent").await.unwrap();
    drop(store);
    let mut store = Store::open(&path).await.unwrap();
    edits(&mut store, 15).await;
    let r = store.prune(&tight(), "system").await.unwrap().expect("pruned");
    assert_eq!(r.assets_deleted, 0, "the open proposal's image was deleted by the prune");
    store.accept(&p.id, &[Change::Upsert(cell)], "user:test", "accept").await.expect("accept the proposal with its image");
}

/// The same image imported again (already on disk because an old version lists it) and not
/// committed yet: "stored since the last commit" must protect it from a prune.
#[tokio::test]
async fn a_reimported_asset_survives_a_prune_before_its_commit() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::create(dir.path().join("r.cruncha"), "user:test").await.unwrap();
    store.set_squash_interval(5); // the default is 50: the same happens once a squash has replaced the old rows
    let h = store.put_asset(&image("logo")).await.unwrap();
    store.commit(&[Change::Upsert(image_cell("I", "a0", &h))], "user:test", "add").await.unwrap();
    store.commit(&[Change::Delete("I".into())], "user:test", "remove").await.unwrap();
    edits(&mut store, 20).await;
    // The user imports the same file again; the editor has the block but hasn't committed.
    assert_eq!(store.put_asset(&image("logo")).await.unwrap(), h);
    store.prune(&tight(), "system").await.unwrap().expect("pruned");
    store.commit(&[Change::Upsert(image_cell("I2", "a1", &h))], "user:test", "add again").await.expect("commit the re-imported image");
}

/// A document nobody edits never loses history, whatever is asked of prune, and reopening
/// (migration checks, recover) adds no version.
#[tokio::test]
async fn a_dormant_document_keeps_everything_across_prunes_and_reopens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d.cruncha");
    let mut store = Store::create(&path, "user:test").await.unwrap();
    edits(&mut store, 40).await;
    let first = store.prune(&tight(), "system").await.unwrap().expect("first prune");
    let (e, v) = (store.earliest_version(), store.version());
    assert_eq!(e, first.pruned_before);
    for round in 0..3 {
        store.set_clock_offset_us((round + 1) * 400 * 86_400_000_000);
        assert!(store.prune(&tight(), "system").await.unwrap().is_none(), "pruned with no new edits");
        let strict = Retention { saves: Some(1), activity_days: Some(1), size_bytes: Some(1), floor: 0 };
        assert!(store.prune(&strict, "system").await.unwrap().is_none(), "pruned with no new edits");
        drop(store);
        store = Store::open(&path).await.unwrap();
        assert_eq!((store.earliest_version(), store.version()), (e, v), "reopen changed the history");
    }
    // A tag is not an edit.
    store.tag("Rev A", "", "user:test").await.unwrap();
    assert!(store.prune(&tight(), "system").await.unwrap().is_none(), "a tag alone let prune act");
    for ver in e..=v { store.cells_at(ver).await.unwrap(); }
}

/// A container with a newer format number is refused and left untouched.
#[tokio::test]
async fn a_future_format_is_refused_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("f.cruncha");
    let mut store = Store::create(&path, "user:test").await.unwrap();
    edits(&mut store, 2).await;
    drop(store);
    let mf = path.join("cruncha.json");
    let mut m: serde_json::Value = serde_json::from_slice(&std::fs::read(&mf).unwrap()).unwrap();
    m["format_version"] = serde_json::json!(8);
    m["future_field"] = serde_json::json!("kept?");
    std::fs::write(&mf, serde_json::to_vec_pretty(&m).unwrap()).unwrap();
    let before = std::fs::read(&mf).unwrap();
    assert!(matches!(Store::open(&path).await, Err(cruncha_store::Error::UnsupportedFormat(8))));
    assert_eq!(std::fs::read(&mf).unwrap(), before);
}

/// A manifest field this build doesn't know (written by a later Cruncha at the same format)
/// should survive a manifest rewrite (set_retention, prune).
#[tokio::test]
async fn unknown_manifest_fields_survive_a_rewrite() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("u.cruncha");
    let store = Store::create(&path, "user:test").await.unwrap();
    drop(store);
    let mf = path.join("cruncha.json");
    let mut m: serde_json::Value = serde_json::from_slice(&std::fs::read(&mf).unwrap()).unwrap();
    m["future_field"] = serde_json::json!("kept?");
    std::fs::write(&mf, serde_json::to_vec_pretty(&m).unwrap()).unwrap();
    let mut store = Store::open(&path).await.unwrap();
    store.set_retention(Some(tight())).unwrap();
    let m: serde_json::Value = serde_json::from_slice(&std::fs::read(&mf).unwrap()).unwrap();
    assert_eq!(m["future_field"], "kept?", "set_retention dropped a manifest field it didn't know");
}

/// A missing commit in the middle of the log is reported, by open or by history, not skipped.
#[tokio::test]
async fn a_gap_in_the_log_fails_loudly() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("g.cruncha");
    let mut store = Store::create(&path, "user:test").await.unwrap();
    edits(&mut store, 12).await;
    drop(store);
    std::fs::remove_file(path.join("doc/_delta_log/00000000000000000006.json")).unwrap();
    match Store::open(&path).await {
        Err(e) => eprintln!("open refused: {e}"),
        Ok(store) => {
            let h = store.history().await;
            assert!(h.is_err(), "history returned {} entries over a gap", h.unwrap().len());
            eprintln!("open succeeded at version {}; history refused: {}", store.version(), h.err().unwrap());
            let c = store.cells().await;
            eprintln!("cells(): {:?}", c.map(|c| c.iter().map(|c| c.source.clone()).collect::<Vec<_>>()));
        }
    }
}

/// A truncated (zero-length) manifest, as a power cut between write and rename-without-fsync
/// could leave: what does the user get?
#[tokio::test]
async fn an_empty_manifest_reports_what() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("z.cruncha");
    let mut store = Store::create(&path, "user:test").await.unwrap();
    edits(&mut store, 2).await;
    drop(store);
    let good = std::fs::read(path.join("cruncha.json")).unwrap();
    std::fs::write(path.join("cruncha.json"), b"").unwrap();
    let e = Store::open(&path).await.err().expect("refused").to_string();
    assert!(e.contains("manifest cruncha.json is damaged") && e.contains("no copy"), "{e}");
    // The temp file a flushed write leaves behind, complete: named, so it can be put back.
    std::fs::write(path.join("cruncha.json.tmp"), &good).unwrap();
    let e = Store::open(&path).await.err().expect("refused").to_string();
    assert!(e.contains("cruncha.json.tmp holds a complete one"), "{e}");
    std::fs::rename(path.join("cruncha.json.tmp"), path.join("cruncha.json")).unwrap();
    assert_eq!(Store::open(&path).await.unwrap().version(), 2);
}

/// An accept whose changes are empty (the proposal's edit equals the current cell).
#[tokio::test]
async fn accept_with_no_changes_records_a_real_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::create(dir.path().join("a.cruncha"), "user:test").await.unwrap();
    edits(&mut store, 2).await;
    let p = store.propose(vec![ProposedChange::Delete { id: "NOPE".into(), base_rev: 0 }], "m", "ai:agent").await.unwrap();
    let v = store.accept(&p.id, &[], "user:test", "accept").await.unwrap();
    let p = store.proposal(&p.id).await.unwrap();
    assert_eq!((v, p.status, p.accepted_version), (2, ProposalStatus::Accepted, Some(2)), "the current version is recorded");
}

/// STORE-1: a proposal may list only assets that are stored, as a commit may.
#[tokio::test]
async fn a_proposal_listing_a_missing_asset_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::create(dir.path().join("m.cruncha"), "user:test").await.unwrap();
    let h = cruncha_store::asset_hash(b"never stored");
    let cell = ProposedCell { id: "N".into(), kind: CellKind::Prose, source: "{}".into(), attrs: serde_json::json!({}), assets: vec![h] };
    let e = store.propose(vec![ProposedChange::Insert { after: None, cell }], "m", "ai:agent").await;
    assert!(matches!(e, Err(cruncha_store::Error::MissingAsset { .. })), "{e:?}");
    assert!(store.proposals().await.unwrap().is_empty());
}

/// STORE-1: once the proposal is decided (rejected), its image is no longer kept.
#[tokio::test]
async fn a_rejected_proposals_image_goes_with_the_next_prune() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("j.cruncha");
    let mut store = Store::create(&path, "user:test").await.unwrap();
    edits(&mut store, 3).await;
    let h = store.put_asset(&image("rejected")).await.unwrap();
    let cell = ProposedCell { id: "N".into(), kind: CellKind::Prose, source: "{}".into(), attrs: serde_json::json!({}), assets: vec![h.clone()] };
    let p = store.propose(vec![ProposedChange::Insert { after: None, cell }], "m", "ai:agent").await.unwrap();
    store.decide(&p.id, ProposalStatus::Rejected, "user:test", "no").await.unwrap();
    // In a later session (where it isn't "stored since the last commit"), nothing lists it.
    drop(store);
    let mut store = Store::open(&path).await.unwrap();
    edits(&mut store, 15).await;
    let r = store.prune(&tight(), "system").await.unwrap().expect("pruned");
    assert_eq!(r.assets_deleted, 1);
    assert!(store.read_asset(&h).await.is_err());
}

/// STORE-6: opening an older container (format 6, before assets) and closing it without a
/// write leaves it at its format, readable by the Cruncha that wrote it; the first write
/// upgrades it.
#[tokio::test]
async fn opening_an_older_container_leaves_its_format() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("six.cruncha");
    let mut store = Store::create(&path, "user:test").await.unwrap();
    edits(&mut store, 3).await;
    drop(store);
    let mf = path.join("cruncha.json");
    let mut m: serde_json::Value = serde_json::from_slice(&std::fs::read(&mf).unwrap()).unwrap();
    m["format_version"] = serde_json::json!(6);
    std::fs::write(&mf, serde_json::to_vec_pretty(&m).unwrap()).unwrap();
    let before = std::fs::read(&mf).unwrap();
    let log = |p: &std::path::Path| std::fs::read_dir(p.join("doc/_delta_log")).unwrap().count();
    let entries = log(&path);

    let store = Store::open(&path).await.unwrap();
    assert_eq!(store.older_format(), Some(6));
    assert_eq!(store.cells().await.unwrap().len(), 1);
    store.history().await.unwrap();
    drop(store);
    assert_eq!(std::fs::read(&mf).unwrap(), before, "opening rewrote the manifest");
    assert_eq!(log(&path), entries, "opening wrote to doc/");

    let mut store = Store::open(&path).await.unwrap();
    edits(&mut store, 1).await;
    assert_eq!(store.older_format(), None);
    assert_eq!(store.manifest().format_version, cruncha_store::FORMAT_VERSION);
}

/// STORE-8: a commit whose squash fails still returns its version (it was written); the
/// squash is tried again on the next commit, and the failure is reported.
#[tokio::test]
async fn a_failed_squash_does_not_fail_its_commit() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::create(dir.path().join("s.cruncha"), "user:test").await.unwrap();
    store.set_squash_interval(3);
    edits(&mut store, 2).await;
    assert_eq!(store.version(), 2);
    store.fail_next_squash();
    let v = store.commit(&[Change::Upsert(text("F", "a1", "third"))], "user:test", "third").await.expect("the commit stands");
    assert_eq!((v, store.version()), (3, 3), "the commit's version, and no squash after it");
    let why = store.take_maintenance_error().expect("the failure is reported");
    assert!(why.contains("version 3"), "{why}");
    assert!(store.take_maintenance_error().is_none());
    // The next commit squashes: its own version, then the squash.
    let v = store.commit(&[Change::Upsert(text("F", "a1", "fourth"))], "user:test", "fourth").await.unwrap();
    assert_eq!((v, store.version()), (4, 5));
    assert_eq!(store.cells_at(3).await.unwrap().iter().find(|c| c.id == "F").unwrap().source, "third");
}

/// STORE-9: the clock is set back just before a squash, so the squash and its removes are
/// stamped earlier than every kept commit. A prune must still keep the files the versions
/// between the cutoff and that squash read.
#[tokio::test]
async fn a_clock_set_back_at_a_squash_loses_no_kept_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.cruncha");
    let mut store = Store::create(&path, "user:test").await.unwrap();
    store.set_squash_interval(1000); // squashes only where asked
    for i in 0..30 {
        store.commit(&[Change::Upsert(text(&format!("C{}", i % 4), &format!("a{}", i % 4), &format!("v{i}")))], "user:test", "edit").await.unwrap();
    }
    store.compact("user:test").await.unwrap(); // version 31: a squash removing every earlier file
    let squash = store.version();
    let want: Vec<Vec<String>> = {
        let mut w = Vec::new();
        for v in 0..=squash {
            w.push(store.cells_at(v).await.unwrap().into_iter().map(|c| c.source).collect());
        }
        w
    };
    drop(store);
    // The squash's checkpoint reads the same as its JSON; remove it so the log is what's read.
    for e in std::fs::read_dir(path.join("doc/_delta_log")).unwrap() {
        let p = e.unwrap().path();
        let n = p.file_name().unwrap().to_string_lossy().into_owned();
        if n.contains("checkpoint") {
            std::fs::remove_file(p).unwrap();
        }
    }
    // Set the clock back an hour at the squash: its commit and removes predate every edit.
    let log = path.join(format!("doc/_delta_log/{squash:020}.json"));
    let lines = std::fs::read_to_string(&log).unwrap();
    let mut out = Vec::new();
    for line in lines.lines() {
        let mut a: serde_json::Value = serde_json::from_str(line).unwrap();
        if let Some(ci) = a.get_mut("commitInfo") {
            let t = ci["timestamp"].as_i64().unwrap();
            ci["timestamp"] = serde_json::json!(t - 3_600_000);
        }
        if let Some(rm) = a.get_mut("remove") {
            let t = rm["deletionTimestamp"].as_i64().unwrap();
            rm["deletionTimestamp"] = serde_json::json!(t - 3_600_001);
        }
        out.push(serde_json::to_string(&a).unwrap());
    }
    std::fs::write(&log, out.join("\n") + "\n").unwrap();

    let mut store = Store::open(&path).await.unwrap();
    store.commit(&[Change::Upsert(text("C0", "a0", "after"))], "user:test", "edit").await.unwrap();
    let r = store.prune(&tight(), "system").await.unwrap().expect("pruned");
    assert!(r.pruned_before < squash, "the cutoff ({}) is before the squash ({squash})", r.pruned_before);
    for v in r.pruned_before..=squash {
        let got: Vec<String> = store.cells_at(v).await.unwrap_or_else(|e| panic!("v{v}: {e}")).into_iter().map(|c| c.source).collect();
        assert_eq!(got, want[v as usize], "version {v}");
    }
}
