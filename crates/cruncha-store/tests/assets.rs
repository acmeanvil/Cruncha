// SPDX-License-Identifier: GPL-3.0-or-later
//! Binary assets (ADR-0031): an image is stored once however often its cell is edited,
//! versioned, snapshotted or copied; a row may list only stored assets; and only pruning
//! deletes assets, never one an available version, a pin or an uncommitted import needs.

use std::path::{Path, PathBuf};

use cruncha_store::{Cell, CellKind, Change, Error, Retention, Store, asset_hash};

fn asset_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root.join("assets")) else {
        return out;
    };
    for sub in rd.flatten() {
        out.extend(std::fs::read_dir(sub.path()).unwrap().flatten().map(|f| f.path()));
    }
    out.sort();
    out
}

/// Stand-in image bytes (the store doesn't decode them).
fn image(tag: &str, kib: usize) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
    b.extend(tag.as_bytes());
    b.resize(kib * 1024, tag.len() as u8);
    b
}

/// An image block as the editor would write it; the store only reads `assets`.
fn image_cell(id: &str, key: &str, asset: &str, caption: &str) -> Cell {
    let src = format!(r#"{{"type":"image","attrs":{{"asset":"{asset}","caption":"{caption}"}}}}"#);
    let mut c = Cell::new(CellKind::Prose, key, src);
    c.id = id.into();
    c.assets = vec![asset.to_owned()];
    c
}

async fn put(store: &mut Store, cells: &[&Cell]) -> u64 {
    let changes: Vec<Change> = cells.iter().map(|c| Change::Upsert((*c).clone())).collect();
    store.commit(&changes, "user:test", "edit").await.unwrap()
}

#[tokio::test]
async fn an_image_is_stored_once_across_edits_versions_copies_and_restores() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.cruncha");
    let mut store = Store::create(&path, "user:test").await.unwrap();
    store.set_squash_interval(7);
    let bytes = image("stress", 300);
    let h = store.put_asset(&bytes).await.unwrap();
    assert_eq!(h, asset_hash(&bytes));
    let v1 = put(&mut store, &[&image_cell("I", "a0", &h, "draft")]).await;

    // A hundred caption and crop edits, a copy of the cell, a snapshot and a restore.
    for i in 0..100 {
        put(&mut store, &[&image_cell("I", "a0", &h, &format!("edit {i}"))]).await;
    }
    put(&mut store, &[&image_cell("J", "a1", &h, "copy")]).await;
    store.tag("Rev A", "", "user:test").await.unwrap();
    assert_eq!(store.put_asset(&bytes).await.unwrap(), h, "imported again");
    store.restore(v1, "user:test").await.unwrap();

    assert_eq!(asset_files(&path).len(), 1, "one file for every use");
    assert_eq!(store.assets_size_bytes().unwrap(), bytes.len() as u64, "stored as is");
    assert!(store.history_size_bytes().unwrap() >= bytes.len() as u64);
    assert_eq!(store.read_asset(&h).await.unwrap(), bytes);
    for v in [v1, store.version()] {
        assert_eq!(store.cells_at(v).await.unwrap()[0].assets, std::slice::from_ref(&h));
    }
    let file = store.asset_path(&h).await.unwrap().unwrap();
    assert_eq!(std::fs::read(file).unwrap(), bytes);
    drop(store);
    let store = Store::open(&path).await.unwrap();
    assert_eq!(store.cells_at_ref("Rev A").await.unwrap()[1].assets, [h]);
}

#[tokio::test]
async fn a_row_can_list_only_stored_assets() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::create(dir.path().join("t.cruncha"), "user:test").await.unwrap();
    let missing = asset_hash(b"never stored");
    let err = store
        .commit(&[Change::Upsert(image_cell("I", "a0", &missing, ""))], "user:test", "edit")
        .await
        .unwrap_err();
    assert!(matches!(err, Error::MissingAsset { ref asset, .. } if *asset == missing), "{err}");
    let mut bad = image_cell("I", "a0", &missing, "");
    bad.assets = vec!["../../etc/passwd".into()];
    assert!(store.commit(&[Change::Upsert(bad)], "user:test", "edit").await.is_err());
    assert_eq!(store.version(), 0, "nothing committed");
}

#[tokio::test]
async fn new_asset_bytes_are_counted_once_by_the_commit_that_first_lists_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::create(dir.path().join("t.cruncha"), "user:test").await.unwrap();
    let a = store.put_asset(&image("a", 40)).await.unwrap();
    let b = store.put_asset(&image("b", 20)).await.unwrap();
    // Two cells listing `a` and one listing `b`: 60 KiB, once.
    let v1 = put(
        &mut store,
        &[&image_cell("A", "a0", &a, ""), &image_cell("A2", "a1", &a, ""), &image_cell("B", "a2", &b, "")],
    )
    .await;
    let v2 = put(&mut store, &[&image_cell("C", "a3", &a, "again")]).await;
    // The commit's `cruncha.blobBytes`, which the size limit reads (ADR-0011).
    let bytes = |v: u64| {
        let log = std::fs::read_to_string(store.root().join(format!("doc/_delta_log/{v:020}.json"))).unwrap();
        log.lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .find_map(|j| j["commitInfo"]["cruncha.blobBytes"].as_u64())
            .unwrap_or(0)
    };
    assert_eq!(bytes(v1), 60 * 1024);
    assert_eq!(bytes(v2), 0, "already counted");
}

#[tokio::test]
async fn prune_deletes_only_assets_nothing_available_needs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.cruncha");
    let mut store = Store::create(&path, "user:test").await.unwrap();
    store.set_squash_interval(5);

    // `issued` is in a snapshot; `draft-i` replace each other; `kept` stays in the document.
    let issued = store.put_asset(&image("issued", 8)).await.unwrap();
    let kept = store.put_asset(&image("kept", 8)).await.unwrap();
    put(&mut store, &[&image_cell("T", "a0", &issued, ""), &image_cell("K", "a1", &kept, "")]).await;
    store.tag("Rev A", "", "user:test").await.unwrap();
    let mut drafts = Vec::new();
    for i in 0..30 {
        let h = store.put_asset(&image(&format!("draft-{i}"), 8)).await.unwrap();
        put(&mut store, &[&image_cell("T", "a0", &h, "")]).await;
        drafts.push(h);
    }
    // Imported but not committed yet: the editor still holds it.
    let pending = store.put_asset(&image("pending", 8)).await.unwrap();
    assert_eq!(asset_files(&path).len(), 33);

    let policy = Retention { saves: Some(10), floor: 10, ..Retention::keep_everything() };
    let r = store.prune(&policy, "system").await.unwrap().unwrap();
    assert!(r.assets_deleted > 0, "{r:?}");
    assert_eq!(asset_files(&path).len(), 33 - r.assets_deleted);

    // What every available version, the pin, the document and the pending import need is there.
    for v in store.earliest_version()..=store.version() {
        for c in store.cells_at(v).await.unwrap() {
            for a in &c.assets {
                store.read_asset(a).await.unwrap();
            }
        }
    }
    for h in [&issued, &kept, &pending, drafts.last().unwrap()] {
        store.read_asset(h).await.unwrap();
    }
    assert!(store.read_asset(&drafts[0]).await.is_err(), "only the pruned versions used it");
    assert_eq!(store.cells_at_ref("Rev A").await.unwrap()[0].assets, [issued]);

    // The pending import commits afterwards.
    put(&mut store, &[&image_cell("P", "a2", &pending, "")]).await;
}
