// SPDX-License-Identifier: GPL-3.0-or-later
//! Where images came from (ADR-0031 §8): the full path each stored image was imported from,
//! so "Reload from file" can re-import it after another FEA run. Kept on this computer only
//! (`image-sources.json` beside `preferences.json`), never in a document: a path shows the
//! user's folders to anyone the document is sent to.
//!
//! Keyed by the stored image's SHA-256, so a copy of the block, in this document or another,
//! reloads from the same file.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Entries kept; the oldest go first.
const MAX_ENTRIES: usize = 20_000;

/// The file an image was imported from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub path: String,
    /// SHA-256 of the file's bytes when it was imported (an unchanged file reloads as a no-op).
    pub file_hash: String,
    /// It was reduced on import: a reload reduces it again (and keeps a kept original).
    pub reduced: bool,
    /// When (ms since the epoch), to drop the oldest.
    pub at_ms: i64,
}

/// The map, saved after every change (atomically; a failure is logged, not fatal).
#[derive(Debug, Default)]
pub struct Sources {
    file: Option<PathBuf>,
    map: HashMap<String, Source>,
}

pub type Shared = Arc<Mutex<Sources>>;

/// Now, in ms since the epoch.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// SHA-256 of a file's bytes, as hex.
pub fn file_hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

impl Sources {
    /// The map in `file` (none: in memory only, as in tests).
    pub fn load(file: Option<PathBuf>) -> Sources {
        let map = file
            .as_deref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Sources { file, map }
    }

    pub fn get(&self, asset: &str) -> Option<&Source> {
        self.map.get(asset)
    }

    /// Remember that `asset` came from `source`.
    pub fn set(&mut self, asset: &str, source: Source) {
        if self.map.get(asset) == Some(&source) {
            return;
        }
        self.map.insert(asset.to_owned(), source);
        if self.map.len() > MAX_ENTRIES {
            let mut by_age: Vec<(i64, String)> = self.map.iter().map(|(k, s)| (s.at_ms, k.clone())).collect();
            by_age.sort();
            for (_, k) in by_age.into_iter().take(self.map.len() - MAX_ENTRIES) {
                self.map.remove(&k);
            }
        }
        if let Some(file) = &self.file
            && let Err(e) = save(file, &self.map)
        {
            crate::applog::warn("image", format!("image sources not saved: {e}"));
        }
    }
}

fn save(file: &Path, map: &HashMap<String, Source>) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(map)?)?;
    std::fs::rename(&tmp, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_persist_and_keep_the_newest() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("image-sources.json");
        let mut s = Sources::load(Some(file.clone()));
        let src = |at_ms| Source { path: "/x/plot.png".into(), file_hash: file_hash(b"x"), reduced: false, at_ms };
        s.set("a", src(1));
        assert_eq!(Sources::load(Some(file.clone())).get("a"), Some(&src(1)));
        for i in 0..MAX_ENTRIES as i64 {
            s.map.insert(format!("k{i}"), src(i + 2));
        }
        s.set("b", src(i64::MAX));
        assert_eq!(s.map.len(), MAX_ENTRIES);
        assert!(s.get("a").is_none(), "the oldest went first");
        assert!(s.get("b").is_some());
    }
}
