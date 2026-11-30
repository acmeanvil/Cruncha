// SPDX-License-Identifier: GPL-3.0-or-later
//! The code this computer has approved to run, by document (ADR-0038, ADR-0032 SBX-1).
//!
//! Trusting a document (`Prefs.trusted`) used to mean "a document with this id may run its
//! code". The id is inside the folder, so every copy carries it: a document that came back
//! changed ran its new code at open. Now trust is bound to the code it was given for. For
//! each trusted document this installation keeps the [`code_hash`] of every code cell's
//! source it approved (trusting the document, pressing Run, creating it here), in
//! `trusted-code.json` beside `preferences.json`, never in a document. At open, a cell runs on
//! its own only when its source's hash is in the document's set; any other cell (new or
//! changed since this computer last ran the document) waits for Run, and the page lists it.
//!
//! A document trusted before this list existed has no entry: none of its code is approved
//! until the user confirms it once (the safe side; an old entry never means "any content").
//! Each document keeps its newest [`MAX_PER_DOC`] hashes; a source whose hash has gone asks
//! again, which is also the safe side.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use cruncha_store::CellKind;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Hashes kept per document (the newest).
pub const MAX_PER_DOC: usize = 1000;

/// What a code cell's approval is for: SHA-256 (hex) over a tag, the cell's kind and its
/// source, length-prefixed. Not its id or its place: the same code is the same code.
pub fn code_hash(kind: CellKind, source: &str) -> String {
    let mut h = Sha256::new();
    for s in ["cruncha-trusted-code/1", kind.as_str(), source] {
        h.update((s.len() as u64).to_le_bytes());
        h.update(s.as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    version: u32,
    /// Document id → approved code hashes, oldest first.
    documents: BTreeMap<String, Vec<String>>,
}

/// The approved code of every trusted document.
#[derive(Debug, Default)]
pub struct TrustedCode {
    file: Option<PathBuf>,
    documents: BTreeMap<String, Vec<String>>,
}

impl TrustedCode {
    /// The list in `file` (none: in memory only, as in tests). An unreadable file is logged
    /// and treated as empty: documents then ask again, never the reverse.
    pub fn load(file: Option<PathBuf>) -> TrustedCode {
        let documents = match file.as_deref().map(std::fs::read) {
            Some(Ok(bytes)) => match serde_json::from_slice::<File>(&bytes) {
                Ok(f) => f.documents,
                Err(e) => {
                    crate::applog::warn("python", format!("the list of approved code couldn't be read ({e}); documents will ask again"));
                    BTreeMap::new()
                }
            },
            _ => BTreeMap::new(),
        };
        TrustedCode { file, documents }
    }

    /// The approved code hashes of document `doc`.
    pub fn of(&self, doc: &str) -> HashSet<String> {
        self.documents.get(doc).map(|v| v.iter().cloned().collect()).unwrap_or_default()
    }

    /// Approve `hashes` for document `doc` (and save). A failure to save is logged: the code
    /// then asks again after a restart, which is the safe side.
    pub fn add(&mut self, doc: &str, hashes: impl IntoIterator<Item = String>) {
        let list = self.documents.entry(doc.to_owned()).or_default();
        let before = list.clone();
        for h in hashes {
            // Most recently approved last, so the oldest go first when the list is full.
            list.retain(|x| *x != h);
            list.push(h);
        }
        if list.len() > MAX_PER_DOC {
            let cut = list.len() - MAX_PER_DOC;
            list.drain(..cut);
        }
        if *list != before {
            self.save();
        }
    }

    /// Forget everything approved for `doc` (Settings → Trusted documents → Forget).
    pub fn forget(&mut self, doc: &str) {
        if self.documents.remove(doc).is_some() {
            self.save();
        }
    }

    fn save(&self) {
        let Some(path) = &self.file else { return };
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let f = File { version: 1, documents: self.documents.clone() };
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec(&f).map_err(std::io::Error::other)?)?;
            std::fs::rename(&tmp, path)
        };
        if let Err(e) = write() {
            crate::applog::warn("python", format!("the list of approved code wasn't saved: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hash_is_of_the_kind_and_source_only() {
        let a = code_hash(CellKind::Python, "x = 1");
        assert_eq!(a.len(), 64);
        assert_eq!(a, code_hash(CellKind::Python, "x = 1"));
        assert_ne!(a, code_hash(CellKind::Python, "x = 1 "));
        assert_ne!(a, code_hash(CellKind::Rust, "x = 1"));
    }

    #[test]
    fn approvals_are_kept_beside_the_preferences_and_capped() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("trusted-code.json");
        let mut t = TrustedCode::load(Some(file.clone()));
        t.add("DOC", ["a".to_owned(), "b".to_owned()]);
        let t2 = TrustedCode::load(Some(file.clone()));
        assert_eq!(t2.of("DOC"), HashSet::from(["a".to_owned(), "b".to_owned()]));
        assert!(t2.of("OTHER").is_empty());
        let mut t = t2;
        t.add("DOC", (0..MAX_PER_DOC).map(|i| i.to_string()));
        let kept = TrustedCode::load(Some(file.clone())).of("DOC");
        assert_eq!(kept.len(), MAX_PER_DOC);
        assert!(!kept.contains("a") && kept.contains("0"), "the oldest went first");
        t.forget("DOC");
        assert!(TrustedCode::load(Some(file.clone())).of("DOC").is_empty());
        // A broken file: nothing approved (asks again), never everything.
        std::fs::write(&file, "{not json").unwrap();
        assert!(TrustedCode::load(Some(file)).of("DOC").is_empty());
    }
}
