// SPDX-License-Identifier: GPL-3.0-or-later
//! Binary assets: images and their like (ADR-0031, container format 7; the `assets/` of
//! ADR-0003 and design 02 §5.2).
//!
//! An asset is stored once, as the bytes it arrived with (PNG, JPEG and WebP are already
//! compressed, so there's no zstd), at `assets/ab/cdef…`, named by the SHA-256 of those bytes.
//! The same image imported twice, used by two cells or by a hundred versions is one file.
//!
//! Like blobs, assets are immutable and written (temp file, then rename) *before* the commit
//! whose rows reference them. Rows list their assets in the `assets` column, which the backend
//! fills; nothing here parses cell content (the reason ADR-0013 §9 kept assets apart). Only
//! [`crate::Store::prune`] deletes assets, and only those no data file left in `doc/` or
//! `pins/` lists.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

/// The hex SHA-256 of `bytes`: its asset's name.
pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A well-formed asset name: 64 lowercase hex characters.
pub fn valid_hash(h: &str) -> bool {
    h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Where asset `h` of the container at `root` lives (whether or not it's stored); `None` for a
/// malformed name. Assets are immutable, so a reader may open the file without the `Store`.
pub fn file_in(root: &Path, h: &str) -> Option<PathBuf> {
    valid_hash(h).then(|| root.join("assets").join(&h[..2]).join(&h[2..]))
}

/// The container's `assets/` directory.
pub(crate) struct Assets {
    root: PathBuf,
}

impl Assets {
    pub fn new(container_root: &Path) -> Self {
        Assets { root: container_root.to_path_buf() }
    }

    /// Where asset `h` lives (whether or not it exists). `None` for a malformed name, so a
    /// reference can never point outside `assets/`.
    pub fn path(&self, h: &str) -> Option<PathBuf> {
        file_in(&self.root, h)
    }

    pub async fn exists(&self, h: &str) -> Result<bool> {
        match self.path(h) {
            Some(p) => Ok(tokio::fs::try_exists(p).await?),
            None => Ok(false),
        }
    }

    /// Store `bytes` (if they aren't already) and return their hash and the bytes newly written.
    pub async fn put(&self, bytes: &[u8]) -> Result<(String, u64)> {
        let h = hash(bytes);
        let path = self.path(&h).expect("a hash is a valid name");
        // A file of the wrong length (left empty by a power cut before writes were flushed)
        // is written again; one of the right length was renamed into place after its flush.
        match tokio::fs::metadata(&path).await {
            Ok(m) if m.len() == bytes.len() as u64 => return Ok((h, 0)),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        let parent = path.parent().expect("asset path has a parent");
        tokio::fs::create_dir_all(parent).await?;
        let tmp = parent.join(format!(".{}.{}.tmp", &h[2..], ulid::Ulid::generate()));
        crate::durable::write_atomic_async(tmp, path, bytes.to_vec()).await?;
        Ok((h, bytes.len() as u64))
    }

    /// The bytes of asset `h`, checked against its name. A missing or damaged asset is
    /// [`Error::Corrupt`].
    pub async fn get(&self, h: &str) -> Result<Vec<u8>> {
        let path = self
            .path(h)
            .ok_or_else(|| Error::Corrupt(format!("bad asset reference `{h}`")))?;
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|e| Error::Corrupt(format!("asset {h}: {e}")))?;
        if hash(&bytes) != h {
            return Err(Error::Corrupt(format!("asset {h} does not match its hash")));
        }
        Ok(bytes)
    }

    /// Delete every asset not in `keep`, and leftover temp files. Returns the number of assets
    /// and bytes deleted.
    pub async fn retain(&self, keep: &HashSet<String>) -> Result<(usize, u64)> {
        let (mut files, mut bytes) = (0, 0);
        let Ok(mut fanout) = tokio::fs::read_dir(self.root.join("assets")).await else {
            return Ok((0, 0));
        };
        while let Some(sub) = fanout.next_entry().await? {
            let prefix = sub.file_name().to_string_lossy().into_owned();
            if !sub.file_type().await?.is_dir() || prefix.len() != 2 {
                continue;
            }
            let mut entries = tokio::fs::read_dir(sub.path()).await?;
            while let Some(e) = entries.next_entry().await? {
                let h = format!("{prefix}{}", e.file_name().to_string_lossy());
                if keep.contains(&h) {
                    continue;
                }
                bytes += e.metadata().await?.len();
                tokio::fs::remove_file(e.path()).await?;
                files += 1;
            }
        }
        Ok((files, bytes))
    }

    /// Bytes of assets on disk.
    pub fn size_bytes(&self) -> Result<u64> {
        crate::blobs::dir_size(&self.root.join("assets"))
    }

    /// Bytes on disk of asset `h` (0 if it's missing).
    pub fn size_of(&self, h: &str) -> u64 {
        self.path(h).and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stored_once_checked_and_retained() {
        let dir = tempfile::tempdir().unwrap();
        let assets = Assets::new(dir.path());
        let png = b"\x89PNG\r\n\x1a\n not really a png".to_vec();
        let (h, n) = assets.put(&png).await.unwrap();
        assert_eq!(h, hash(&png));
        assert_eq!(n, png.len() as u64, "stored as is");
        assert_eq!(assets.put(&png).await.unwrap().1, 0, "stored once");
        assert_eq!(assets.get(&h).await.unwrap(), png);

        let (other, _) = assets.put(b"other").await.unwrap();
        assert_eq!(assets.retain(&HashSet::from([h.clone()])).await.unwrap().0, 1);
        assert!(assets.get(&other).await.is_err());
        assert!(assets.exists(&h).await.unwrap());

        std::fs::write(assets.path(&h).unwrap(), b"tampered").unwrap();
        assert!(matches!(assets.get(&h).await, Err(Error::Corrupt(_))));
        assert!(assets.path("../../etc/passwd").is_none());
        assert!(assets.get(&"A".repeat(64)).await.is_err(), "uppercase isn't a name");
    }
}
