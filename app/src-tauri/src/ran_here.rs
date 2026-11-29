// SPDX-License-Identifier: GPL-3.0-or-later
//! Which stored code-cell results this installation computed (ADR-0032, AGENT-3).
//!
//! A stored result (ADR-0018) is data that travels with the document, and anyone who has the
//! document can write rows into its `results/` table, naming any computer they like in
//! `computed_by`. So "run on this computer" can't rest on that name: this installation keeps
//! a digest of every run it stored (document id, cell, input hash and the row's contents) in
//! `results-here.txt` beside `preferences.json`, never in a document, and a stored result is
//! labelled "not run on this computer" unless its digest is here.
//!
//! The file is append-only, one digest per line; when it passes twice [`MAX_ENTRIES`] it is
//! rewritten with the newest. A result whose digest has gone is labelled as not run here,
//! which is the safe side.

use std::collections::{HashSet, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use cruncha_store::{MAX_TEXT_BYTES, RunRecord};
use sha2::{Digest, Sha256};

/// Digests kept (the newest).
pub const MAX_ENTRIES: usize = 100_000;

/// The digests of runs this installation stored.
#[derive(Debug, Default)]
pub struct RanHere {
    file: Option<PathBuf>,
    order: VecDeque<String>,
    set: HashSet<String>,
}

pub type Shared = Arc<Mutex<RanHere>>;

/// What a stored run says, as hex (128 bits of SHA-256): everything shown or passed on from
/// it, with the document it belongs to. Texts the store cuts (over [`MAX_TEXT_BYTES`]) count
/// by their being long, so a cut text still matches.
pub fn digest(doc_id: &str, r: &RunRecord) -> String {
    fn field(h: &mut Sha256, s: &str) {
        h.update((s.len() as u64).to_le_bytes());
        h.update(s.as_bytes());
    }
    let text = |s: &str| if s.len() > MAX_TEXT_BYTES { "\u{0}long" } else { s }.to_owned();
    let mut h = Sha256::new();
    for s in [
        "cruncha-ran-here/1".to_owned(),
        doc_id.to_owned(),
        r.cell_id.clone(),
        r.input_hash.clone(),
        r.base_hash.clone().unwrap_or_default(),
        r.status.as_str().to_owned(),
        crate::engine::canonical_json(&r.values),
        crate::engine::canonical_json(&r.outputs),
        text(&r.stdout),
        text(&r.stderr),
        r.error.as_deref().map_or_else(|| "\u{0}none".to_owned(), text),
        r.duration_ms.to_string(),
        r.env.clone(),
        r.computed_at_us.to_string(),
        r.computed_by.clone(),
        r.doc_version.to_string(),
    ] {
        field(&mut h, &s);
    }
    h.finalize()[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// The list for the preferences in `dir`: `results-here.txt` there. Without one (a session
/// whose preferences are in memory, as in tests) this process is the installation: its
/// sessions share one list in memory.
pub fn for_prefs(dir: Option<&std::path::Path>) -> Shared {
    static IN_MEMORY: std::sync::OnceLock<Shared> = std::sync::OnceLock::new();
    match dir {
        Some(d) => Arc::new(Mutex::new(RanHere::load(Some(d.join("results-here.txt"))))),
        None => IN_MEMORY.get_or_init(Default::default).clone(),
    }
}

impl RanHere {
    /// The digests in `file` (none: in memory only, as in tests).
    pub fn load(file: Option<PathBuf>) -> RanHere {
        let mut r = RanHere { file, ..Default::default() };
        if let Some(text) = r.file.as_deref().and_then(|p| std::fs::read_to_string(p).ok()) {
            for line in text.lines().map(str::trim).filter(|l| l.len() == 32) {
                r.remember(line.to_owned());
            }
        }
        r
    }

    fn remember(&mut self, d: String) -> bool {
        if !self.set.insert(d.clone()) {
            return false;
        }
        self.order.push_back(d);
        if self.order.len() > MAX_ENTRIES
            && let Some(old) = self.order.pop_front()
        {
            self.set.remove(&old);
        }
        true
    }

    /// Did this installation store `r` (of document `doc_id`)?
    pub fn contains(&self, doc_id: &str, r: &RunRecord) -> bool {
        self.set.contains(&digest(doc_id, r))
    }

    /// Remember the [`digest`]s of runs this installation just stored. A failure to save is
    /// logged: the runs then show as not run here after a restart, which is the safe side.
    pub fn add(&mut self, digests: impl IntoIterator<Item = String>) {
        let new: Vec<String> = digests.into_iter().filter(|d| self.remember(d.clone())).collect();
        if new.is_empty() {
            return;
        }
        if let Some(file) = &self.file
            && let Err(e) = self.save(file, &new)
        {
            crate::applog::warn("python", format!("the list of results run here wasn't saved: {e}"));
        }
    }

    fn save(&self, file: &std::path::Path, new: &[String]) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let lines = std::fs::metadata(file).map_or(0, |m| m.len() as usize / 33);
        if lines + new.len() > 2 * MAX_ENTRIES {
            let tmp = file.with_extension("txt.tmp");
            let mut text = String::with_capacity(self.order.len() * 33);
            for d in &self.order {
                text.push_str(d);
                text.push('\n');
            }
            std::fs::write(&tmp, text)?;
            return std::fs::rename(&tmp, file);
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(file)?;
        let mut text = String::with_capacity(new.len() * 33);
        for d in new {
            text.push_str(d);
            text.push('\n');
        }
        f.write_all(text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cruncha_store::RunStatus;

    fn run(values: serde_json::Value) -> RunRecord {
        RunRecord {
            cell_id: "PY".into(),
            input_hash: "k".into(),
            base_hash: Some("b".into()),
            status: RunStatus::Done,
            values,
            outputs: serde_json::json!([]),
            stdout: "x".repeat(MAX_TEXT_BYTES + 1),
            stderr: String::new(),
            error: None,
            duration_ms: 1,
            env: "env-1".into(),
            computed_at_us: 5,
            computed_by: "user:me@here".into(),
            doc_version: 2,
        }
    }

    #[test]
    fn a_changed_row_or_another_document_is_not_run_here() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("results-here.txt");
        let mut here = RanHere::load(Some(file.clone()));
        let mine = run(serde_json::json!([{"name": "M", "plain": {"v": 126.75}}]));
        here.add([digest("D", &mine)]);
        let here = RanHere::load(Some(file));
        assert!(here.contains("D", &mine), "kept across restarts");
        assert!(!here.contains("OTHER", &mine), "the same row in another document");
        let forged = run(serde_json::json!([{"name": "M", "plain": {"v": 12.75}}]));
        assert!(!here.contains("D", &forged), "a value changed in the row");
        let mut cut = mine.clone();
        cut.stdout = format!("{}\n… (cut)", "x".repeat(MAX_TEXT_BYTES - 1));
        assert!(here.contains("D", &cut), "a text the store cut still matches");
    }

    #[test]
    fn only_the_newest_are_kept() {
        let mut here = RanHere::default();
        let mut first = run(serde_json::json!([]));
        first.computed_at_us = -1;
        here.add([digest("D", &first)]);
        for i in 0..MAX_ENTRIES as i64 {
            let mut r = run(serde_json::json!([]));
            r.computed_at_us = i;
            here.remember(digest("D", &r));
        }
        assert_eq!(here.set.len(), MAX_ENTRIES);
        assert!(!here.contains("D", &first));
    }
}
