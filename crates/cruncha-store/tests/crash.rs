// SPDX-License-Identifier: GPL-3.0-or-later
//! Crash safety: a writer process is SIGKILLed at arbitrary points (mid-commit, mid-blob write,
//! mid-checkpoint);
//! the container must reopen, keep a complete history, and never expose a partial commit.
//! The same holds while history is being pruned (ADR-0011), and while cells are deleted and
//! restored, proposals made and accepted (ADR-0016) and results stored and cleared (ADR-0018)
//! (ADR-0032 STORE-4).
//!
//! The kill delays come from a seeded generator; the seed is printed, and
//! `CRUNCHA_CRASH_SEED=<n>` runs the same delays again.

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use cruncha_store::{
    Cell, CellKind, Change, ProposalStatus, ProposedCell, ProposedChange, Retention, RunRecord, RunStatus, Store,
};

const DIR_VAR: &str = "CRUNCHA_CRASH_DIR";
const SEED_VAR: &str = "CRUNCHA_CRASH_SEED";

fn tight_policy() -> Retention {
    Retention {
        saves: Some(12),
        floor: 10,
        ..Retention::keep_everything()
    }
}

/// A small linear congruential generator: the kill delays, reproducible from the seed.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

fn seed() -> u64 {
    let s = std::env::var(SEED_VAR).ok().and_then(|s| s.parse().ok()).unwrap_or_else(|| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64
    });
    eprintln!("kill delays from seed {s} (run again with {SEED_VAR}={s})");
    s
}

/// Eight delays spread over `0..span_ms`, at least `min_ms` each, in increasing order so each
/// run reaches further than the last.
fn delays(rng: &mut Rng, min_ms: u64, span_ms: u64) -> Vec<u64> {
    let mut d: Vec<u64> = (0..8).map(|i| min_ms + i * span_ms / 8 + rng.below(span_ms / 8)).collect();
    d.sort();
    d
}

/// An image of 16 KiB, its bytes determined by `n`.
fn image(n: u64) -> Vec<u8> {
    let mut image = format!("image {n} ").into_bytes();
    image.resize(16 * 1024, (n % 251) as u8);
    image
}

/// `a = n` and `b = n`; `b` also uses an image of its own (ADR-0031), stored before the
/// commit, so kills land around asset writes and asset cleanup too.
async fn pair(store: &Store, n: u64) -> [Change; 2] {
    let mut a = Cell::new(CellKind::Calc, "a0", format!("a = {n}"));
    a.id = "PAIR_A".into();
    // `b` is large enough to be stored out of line (ADR-0013), so kills also land around blob
    // writes and blob cleanup.
    let pad = "lorem ipsum dolor ".repeat(80);
    let mut b = Cell::new(CellKind::Prose, "a1", format!("b = {n} {pad}"));
    b.id = "PAIR_B".into();
    b.assets = vec![store.put_asset(&image(n)).await.unwrap()];
    [Change::Upsert(a), Change::Upsert(b)]
}

/// The proposed third cell, `e = n`, with an image (kept by the open proposal through prunes).
fn extra(n: u64, asset: &str) -> Cell {
    let mut e = Cell::new(CellKind::Prose, "a2", format!("e = {n}"));
    e.id = "EXTRA".into();
    e.assets = vec![asset.to_owned()];
    e
}

/// A stored run whose output is large enough for `blobs/`.
fn run(n: u64) -> RunRecord {
    let image: String = (0..20_000).map(|i| (b'A' + ((i as u64 + n) % 26) as u8) as char).collect();
    RunRecord {
        cell_id: "PAIR_A".into(),
        input_hash: format!("h{n}"),
        base_hash: Some(format!("b{n}")),
        status: RunStatus::Done,
        values: serde_json::json!([{ "name": "x", "summary": n.to_string() }]),
        outputs: serde_json::json!([{ "kind": "image", "mime": "image/png", "data": image }]),
        stdout: String::new(),
        stderr: String::new(),
        error: None,
        duration_ms: 1,
        env: "env-test".into(),
        computed_at_us: n as i64,
        computed_by: "user:child@host".into(),
        doc_version: n,
    }
}

/// The child: commits `a = n`, `b = n` pairs forever. Run only by `survives_sigkill_mid_commit`.
#[test]
#[ignore = "helper process for survives_sigkill_mid_commit"]
fn crash_child() {
    let Ok(dir) = std::env::var(DIR_VAR) else {
        return;
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut store = Store::open(&dir).await.expect("child opens store");
        loop {
            let n = store.version() + 1;
            store.commit(&pair(&store, n).await, "user:child", "pair").await.unwrap();
        }
    });
}

/// The pruning child, forever: edits; proposes the third cell (with an image) and accepts it,
/// then deletes it; restores an earlier version; stores results and clears or trims them;
/// tags every so often; and prunes or archives (ADR-0023).
#[test]
#[ignore = "helper process for survives_sigkill_mid_prune"]
fn prune_child() {
    let Ok(dir) = std::env::var(DIR_VAR) else {
        return;
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut store = Store::open(&dir).await.expect("child opens store");
        store.set_squash_interval(5);
        let mut round = 0u64;
        loop {
            round += 1;
            // A proposal made before the edits, accepted after them as one commit of all three.
            let proposal = if round % 2 == 1 {
                let asset = store.put_asset(&image(1_000_000 + round)).await.unwrap();
                let cell = ProposedCell {
                    id: "EXTRA".into(),
                    kind: CellKind::Prose,
                    source: "e = ?".into(),
                    attrs: serde_json::json!({}),
                    assets: vec![asset.clone()],
                };
                let p = store.propose(vec![ProposedChange::Insert { after: None, cell }], "add e", "ai:child").await.unwrap();
                Some((p.id, asset))
            } else {
                None
            };
            for _ in 0..3 {
                let n = store.version() + 1;
                store.commit(&pair(&store, n).await, "user:child", "pair").await.unwrap();
            }
            let n = store.version() + 1;
            let mut changes = pair(&store, n).await.to_vec();
            match &proposal {
                Some((id, asset)) => {
                    changes.push(Change::Upsert(extra(n, asset)));
                    store.accept(id, &changes, "user:child", "accept e").await.unwrap();
                }
                None => {
                    // Delete the third cell, if it's there.
                    if store.cells().await.unwrap().iter().any(|c| c.id == "EXTRA") {
                        changes.push(Change::Delete("EXTRA".into()));
                    }
                    store.commit(&changes, "user:child", "pair, no e").await.unwrap();
                }
            }
            // Results: one stored run per round; every third round they're trimmed, every
            // fifth cleared.
            store.put_results(vec![run(store.version())], "user:child").await.unwrap();
            if round.is_multiple_of(5) {
                store.clear_results("user:child").await.unwrap();
            } else if round.is_multiple_of(3) {
                let keep = store.version().saturating_sub(10);
                store.retain_results(|e| e.doc_version >= keep, "user:child").await.unwrap();
            }
            // Restore a recent version now and then (a new version with its content).
            if round.is_multiple_of(4) {
                let to = store.version().saturating_sub(3).max(store.earliest_version()).max(1);
                store.restore(to, "user:child").await.unwrap();
            }
            let v = store.version();
            if round.is_multiple_of(2) {
                store.tag(&format!("t{v}"), "", "user:child").await.unwrap();
            }
            // Every other round, archive up to the second-newest snapshot instead.
            let refs = store.refs().await.unwrap();
            let archive_to = (round % 4 == 2 && refs.len() >= 2).then(|| refs[refs.len() - 2].doc_version);
            match archive_to {
                Some(c) if c > store.earliest_version() => {
                    store.archive_before(c, "user:child").await.unwrap();
                }
                _ => {
                    store.prune(&tight_policy(), "system").await.unwrap();
                }
            }
        }
    });
}

/// Every asset `cells` list is stored and intact.
async fn readable_assets(store: &Store, cells: &[Cell], at: &str) {
    for a in cells.iter().flat_map(|c| &c.assets) {
        store.read_asset(a).await.unwrap_or_else(|e| panic!("{at}: asset {a}: {e}"));
    }
}

/// The cells of a version: the pair, from one commit (both with the same number), and the
/// third cell or not.
fn whole(cells: &[Cell], at: &str) {
    let ids: HashSet<&str> = cells.iter().map(|c| c.id.as_str()).collect();
    assert!(ids.contains("PAIR_A") && ids.contains("PAIR_B"), "{at}: {ids:?}");
    assert!(ids.iter().all(|i| ["PAIR_A", "PAIR_B", "EXTRA"].contains(i)), "{at}: {ids:?}");
    // The third cell keeps its own number: commits of the pair alone leave it as it was.
    let nums: HashSet<&str> = cells
        .iter()
        .filter(|c| c.id != "EXTRA")
        .map(|c| {
            let rest = c.source.split(" = ").nth(1).unwrap();
            rest.split_whitespace().next().unwrap()
        })
        .collect();
    assert_eq!(nums.len(), 1, "torn commit visible at {at}: {cells:?}");
}

/// Reopen after a kill and check the container. `since`: the versions from it on are read
/// one by one (with the earliest and the middle one); 0 reads every available version.
async fn check(path: &Path, min_version: u64, since: u64) -> u64 {
    let store = Store::open(path)
        .await
        .expect("reopen after SIGKILL (lock must be released)");
    let v = store.version();
    let earliest = store.earliest_version();
    assert!(
        v >= min_version,
        "version went backwards: {v} < {min_version}"
    );
    assert_eq!(
        store.history().await.unwrap().len() as u64,
        v - earliest + 1,
        "history incomplete"
    );
    // Atomicity: each version shows the cells of one commit, whole.
    let mut versions: Vec<u64> = (since.max(earliest)..=v).collect();
    versions.extend([earliest, (earliest + v) / 2]);
    versions.sort();
    versions.dedup();
    for version in versions.into_iter().filter(|x| *x >= 1) {
        let cells = store.cells_at(version).await.unwrap_or_else(|e| panic!("v{version} [{earliest}, {v}]: {e}"));
        whole(&cells, &format!("v{version}"));
        readable_assets(&store, &cells, &format!("v{version}")).await;
    }
    // Named versions stay readable, pruned or not.
    for r in store.refs().await.unwrap() {
        let cells = store
            .cells_at_ref(&r.name)
            .await
            .unwrap_or_else(|e| panic!("ref {} (v{}): {e}", r.name, r.doc_version));
        whole(&cells, &format!("ref {}", r.name));
        readable_assets(&store, &cells, &r.name).await;
    }
    // The save log (ADR-0023) lists only removed versions, each edit with its pair.
    for save in store.archived(None).await.unwrap() {
        assert!(save.version < earliest, "logged v{} is still available (earliest {earliest})", save.version);
        if save.kind == "edit" || save.kind == "proposal" {
            assert!(
                ["PAIR_A", "PAIR_B"].iter().all(|id| save.cells.iter().any(|c| c == id)),
                "logged v{}: {:?}",
                save.version,
                save.cells
            );
        }
    }
    // Proposals: an accept interrupted between its commit and its decision is finished on
    // open, so an open proposal was never committed; its image is still stored.
    for p in store.proposals().await.unwrap() {
        match p.status {
            ProposalStatus::Open => {
                for a in p.changes.iter().flat_map(|c| c.assets()) {
                    store.read_asset(a).await.unwrap_or_else(|e| panic!("open proposal {}: asset {a}: {e}", p.id));
                }
            }
            ProposalStatus::Accepted => {
                let at = p.accepted_version.expect("an accepted proposal has its version");
                assert!(at <= v, "proposal {} accepted in v{at}, after the latest v{v}", p.id);
                if at >= earliest {
                    let cells = store.cells_at(at).await.unwrap();
                    assert!(cells.iter().any(|c| c.id == "EXTRA"), "v{at} accepted {} without its cell", p.id);
                }
            }
            _ => {}
        }
    }
    // Stored results: every one reads back with its blobs.
    let keys: HashSet<(String, String)> =
        store.result_entries().await.unwrap().into_iter().map(|e| (e.cell_id, e.input_hash)).collect();
    let got = store.results_for(&keys).await.unwrap_or_else(|e| panic!("stored results: {e}"));
    assert_eq!(got.len(), keys.len(), "a stored result doesn't read back");
    v
}

fn kill_after(exe: &Path, child: &str, path: &Path, delay_ms: u64) {
    let mut child = Command::new(exe)
        .args([child, "--exact", "--ignored", "--nocapture", "--test-threads=1"])
        .env(DIR_VAR, path)
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(delay_ms));
    child.kill().unwrap(); // SIGKILL on Unix
    child.wait().unwrap();
}

#[tokio::test]
async fn survives_sigkill_mid_commit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("crash.cruncha");
    {
        let mut store = Store::create(&path, "user:test").await.unwrap();
        store.commit(&pair(&store, 1).await, "user:test", "init").await.unwrap();
    }
    let exe = std::env::current_exe().unwrap();
    let mut rng = Rng(seed());
    let mut version = 1;
    let mut kills = 0;
    // Varied delays so kills land in different phases (the append, the log write, the squash, a checkpoint).
    let d = delays(&mut rng, 150, 6000);
    for &delay_ms in &d {
        kill_after(&exe, "crash_child", &path, delay_ms);
        kills += 1;
        // No deletions in this child: the versions checked before stay as they were.
        version = check(&path, version, version.saturating_sub(1)).await;
    }
    assert!(
        version > 20,
        "child made too little progress ({version}) for the test to mean much"
    );
    eprintln!("survived {kills} SIGKILLs at {d:?} ms; final version {version}");
}

#[tokio::test]
async fn survives_sigkill_mid_prune() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("prune.cruncha");
    {
        let mut store = Store::create(&path, "user:test").await.unwrap();
        store.commit(&pair(&store, 1).await, "user:test", "init").await.unwrap();
    }
    let exe = std::env::current_exe().unwrap();
    let mut rng = Rng(seed());
    let mut version = 1;
    let d = delays(&mut rng, 600, 7000);
    for &delay_ms in &d {
        kill_after(&exe, "prune_child", &path, delay_ms);
        version = check(&path, version, 0).await;
    }
    // A prune interrupted after its point of no return is finished by the next call.
    let mut store = Store::open(&path).await.unwrap();
    store.prune(&tight_policy(), "system").await.unwrap();
    drop(store);
    check(&path, version, 0).await;
    let store = Store::open(&path).await.unwrap();
    assert!(
        store.earliest_version() > 0,
        "the child never pruned (version {version}); the test means little"
    );
    let accepted = store.proposals().await.unwrap().iter().filter(|p| p.status == ProposalStatus::Accepted).count();
    eprintln!(
        "survived 8 SIGKILLs at {d:?} ms while pruning; final version {}, earliest {}, {accepted} proposal(s) accepted",
        store.version(),
        store.earliest_version()
    );
}
