// Reviewer A probe (ADR-0032): a model-based check of the store invariants.
// Every available version, every snapshot and every asset/blob must read back exactly as
// committed, after any mix of commits, deletes, restores, tags, prunes, archives and reopens.
use std::collections::BTreeMap;
use cruncha_store::{Cell, CellKind, Change, Retention, Store};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); self.0 >> 33 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n }
}

type Doc = BTreeMap<String, (String, String, Vec<String>)>; // id -> (order, source, assets)

fn view(cells: &[Cell]) -> Doc {
    cells.iter().map(|c| (c.id.clone(), (c.order_key.clone(), c.source.clone(), c.assets.clone()))).collect()
}

async fn verify(store: &Store, model: &BTreeMap<u64, Doc>, tags: &BTreeMap<String, u64>, what: &str) {
    let (e, v) = (store.earliest_version(), store.version());
    let h = store.history().await.unwrap_or_else(|x| panic!("{what}: history: {x}"));
    assert_eq!(h.len() as u64, v - e + 1, "{what}: history has a gap");
    for ver in e..=v {
        let cells = store.cells_at(ver).await.unwrap_or_else(|x| panic!("{what}: cells_at({ver}) [earliest {e}, latest {v}]: {x}"));
        let want = model.range(..=ver).next_back().map(|(_, d)| d.clone()).unwrap_or_default();
        assert_eq!(view(&cells), want, "{what}: version {ver} differs from what was committed");
        for a in cells.iter().flat_map(|c| &c.assets) {
            store.read_asset(a).await.unwrap_or_else(|x| panic!("{what}: v{ver} asset {a}: {x}"));
        }
    }
    if e > 0 { assert!(store.cells_at(e - 1).await.is_err(), "{what}: pruned version readable"); }
    for (name, ver) in tags {
        let cells = store.cells_at_ref(name).await.unwrap_or_else(|x| panic!("{what}: ref {name} (v{ver}): {x}"));
        let want = model.range(..=*ver).next_back().map(|(_, d)| d.clone()).unwrap_or_default();
        assert_eq!(view(&cells), want, "{what}: snapshot {name} (v{ver}) differs");
        for a in cells.iter().flat_map(|c| &c.assets) {
            store.read_asset(a).await.unwrap_or_else(|x| panic!("{what}: ref {name} asset {a}: {x}"));
        }
    }
}

async fn run(seed: u64, steps: usize) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.cruncha");
    let mut store = Store::create(&path, "user:test").await.unwrap();
    store.set_squash_interval(5);
    let mut rng = Rng(seed);
    let mut model: BTreeMap<u64, Doc> = BTreeMap::new();
    let mut cur: Doc = Doc::new();
    let mut tags: BTreeMap<String, u64> = BTreeMap::new();
    let mut n = 0u64;
    for step in 0..steps {
        let what = format!("seed {seed} step {step}");
        match rng.below(100) {
            0..=59 => {
                // a commit: 1-3 upserts and maybe a delete
                let mut changes = Vec::new();
                let mut next = cur.clone();
                for _ in 0..=rng.below(3) {
                    n += 1;
                    let id = format!("C{}", rng.below(8));
                    if changes.iter().any(|c: &Change| c.id() == id) { continue; }
                    let big = rng.below(3) == 0;
                    let src = if big { format!("x = {n} {}", "lorem ipsum ".repeat(120)) } else { format!("x = {n}") };
                    let mut c = Cell::new(CellKind::Prose, format!("a{}", rng.below(50)), src);
                    c.id = id.clone();
                    if rng.below(2) == 0 {
                        let mut img = format!("img {} ", rng.below(12)).into_bytes();
                        img.resize(2048, 7);
                        c.assets = vec![store.put_asset(&img).await.unwrap()];
                    }
                    next.insert(id, (c.order_key.clone(), c.source.clone(), c.assets.clone()));
                    changes.push(Change::Upsert(c));
                }
                if rng.below(4) == 0 {
                    let id = format!("C{}", rng.below(8));
                    if !changes.iter().any(|c| c.id() == id) { next.remove(&id); changes.push(Change::Delete(id)); }
                }
                let v = store.commit(&changes, "user:test", "edit").await.unwrap();
                cur = next; model.insert(v, cur.clone());
            }
            60..=67 => {
                let name = format!("T{step}");
                store.tag(&name, "", "user:test").await.unwrap();
                tags.insert(name, store.version());
            }
            68..=74 => {
                let (e, v) = (store.earliest_version(), store.version());
                let to = e + rng.below(v - e + 1);
                let want = model.range(..=to).next_back().map(|(_, d)| d.clone()).unwrap_or_default();
                let nv = store.restore(to, "user:test").await.unwrap();
                cur = want; model.insert(nv, cur.clone());
            }
            75..=78 => {
                if let Some((name, ver)) = tags.iter().nth(rng.below(tags.len().max(1) as u64) as usize).map(|(a, b)| (a.clone(), *b)) {
                    let want = model.range(..=ver).next_back().map(|(_, d)| d.clone()).unwrap_or_default();
                    let nv = store.restore_ref(&name, "user:test").await.unwrap();
                    cur = want; model.insert(nv, cur.clone());
                }
            }
            79..=88 => {
                let policy = Retention { saves: Some(10 + rng.below(15)), floor: 10, ..Retention::keep_everything() };
                store.prune(&policy, "system").await.unwrap_or_else(|x| panic!("{what}: prune: {x}"));
                verify(&store, &model, &tags, &format!("{what} after prune")).await;
            }
            89..=93 => {
                let e = store.earliest_version();
                let newest = tags.values().max().copied();
                let cands: Vec<u64> = tags.values().copied().filter(|v| *v > e).collect();
                if let Some(c) = cands.get(rng.below(cands.len().max(1) as u64) as usize) {
                    let _ = newest;
                    store.archive_before(*c, "user:test").await.unwrap_or_else(|x| panic!("{what}: archive_before({c}): {x}"));
                    verify(&store, &model, &tags, &format!("{what} after archive")).await;
                }
            }
            94..=96 => { store.compact("user:test").await.unwrap(); }
            _ => {
                drop(store);
                store = Store::open(&path).await.unwrap_or_else(|x| panic!("{what}: reopen: {x}"));
                store.set_squash_interval(5);
            }
        }
        assert_eq!(view(&store.cells().await.unwrap()), cur, "{what}: current document differs");
    }
    verify(&store, &model, &tags, &format!("seed {seed} end")).await;
    drop(store);
    let store = Store::open(&path).await.unwrap();
    verify(&store, &model, &tags, &format!("seed {seed} reopened")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn model_seed_1() { run(1, 250).await }
#[tokio::test(flavor = "multi_thread")]
async fn model_seed_2() { run(2, 250).await }
#[tokio::test(flavor = "multi_thread")]
async fn model_seed_3() { run(3, 250).await }
#[tokio::test(flavor = "multi_thread")]
async fn model_seed_4() { run(4, 250).await }
