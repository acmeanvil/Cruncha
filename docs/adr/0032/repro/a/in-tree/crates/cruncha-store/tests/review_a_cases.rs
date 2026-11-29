// Reviewer A probe (ADR-0032): single cases against the store invariants. Each test asserts
// the promise; a failing test is a finding.
use cruncha_store::{Cell, CellKind, Change, ProposedCell, ProposedChange, Retention, Store};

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
    let p = store.propose(vec![ProposedChange::Insert { after: None, cell: ProposedCell { id: "NEW".into(), kind: CellKind::Prose, source: cell.source.clone(), attrs: serde_json::json!({}) } }], "add the figure", "ai:agent").await.unwrap();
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
    std::fs::write(path.join("cruncha.json"), b"").unwrap();
    let e = Store::open(&path).await.err().expect("refused");
    eprintln!("empty manifest: {e}");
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
    eprintln!("accept with no changes: version {v}, status {:?}, accepted_version {:?}", p.status, p.accepted_version);
}
