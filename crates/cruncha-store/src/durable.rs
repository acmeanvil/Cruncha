// SPDX-License-Identifier: GPL-3.0-or-later
//! Writes that survive a power cut, not only a killed process (ADR-0032 STORE-3).
//!
//! "Write a temp file, then rename it" is atomic for a process that dies, but without a flush
//! the rename can reach the disk before the data: after a power cut the name exists and the
//! file is empty. So the temp file is flushed before the rename, and the directory after it,
//! so the new name is on disk too.
//!
//! Two strengths of flush:
//!
//! - [`flush`], for the writes of every commit (data files, log entries, blobs, assets): on
//!   macOS a barrier (`F_BARRIERFSYNC`): everything written before it reaches the disk before
//!   anything written after it. A power cut may then lose the last commits, but never leaves
//!   a name whose data is missing. A full flush there (`F_FULLFSYNC`) cost about 65 ms per
//!   commit (`store_bench`, 200 commits on 200 cells: p50 22 → 89 ms), the slowdown ADR-0021
//!   removed. Elsewhere it is `fsync` (`FlushFileBuffers` on Windows), a real flush.
//! - [`File::sync_all`] (`F_FULLFSYNC` on macOS) for the manifest, written rarely: a prune's
//!   point of no return is on the disk before the prune deletes anything.
//!
//! A file written by someone else (delta-rs's data files and log entries) is flushed through
//! [`flush_path`], which opens it for writing: Windows' `FlushFileBuffers` refuses a read-only
//! handle ("Access is denied"). A failed flush is an error on every platform, never ignored.
//!
//! Directories: on macOS and Linux [`sync_dir`] flushes the directory itself, so a new or
//! renamed name is on disk. On Windows it does nothing, deliberately: a directory can't be
//! opened as a file without backup semantics, and NTFS has no directory flush. NTFS's own
//! guarantee stands instead: it journals metadata, so after a power cut a rename is either
//! complete or not done, never a name over missing data, as long as the file's data was
//! flushed before the rename, which [`write_atomic`] and `LogIndexStore` do. A journalled
//! rename doesn't promise that the last renames reached the disk: a power cut may lose the
//! newest commits, as the barrier may on macOS.

use std::fs::File;
use std::io::{self, Write as _};
use std::path::Path;

/// The file operations [`write_atomic`] needs, so a test can see their order.
pub(crate) trait Fs {
    /// Create `path` with `bytes` and flush it.
    fn write_synced(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()>;
    /// Flush directory `dir`'s entries (the names in it).
    fn sync_dir(&mut self, dir: &Path) -> io::Result<()>;
}

/// The real file system; `full`: flush with [`File::sync_all`], not [`flush`].
pub(crate) struct Disk {
    pub full: bool,
}

impl Fs for Disk {
    fn write_synced(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut f = File::create(path)?;
        f.write_all(bytes)?;
        if self.full { f.sync_all() } else { flush(&f) }
    }

    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    fn sync_dir(&mut self, dir: &Path) -> io::Result<()> {
        if cfg!(windows) {
            return Ok(());
        }
        let d = File::open(dir)?;
        if self.full { d.sync_all() } else { flush(&d) }
    }
}

/// Flush `f` for ordering (see the module comment): a barrier on macOS, `fsync` elsewhere. A
/// file system without barriers (some external or network volumes) gets a full flush.
pub(crate) fn flush(f: &File) -> io::Result<()> {
    #[cfg(target_vendor = "apple")]
    {
        use std::os::fd::AsRawFd as _;
        // SAFETY: F_BARRIERFSYNC takes no argument; the descriptor is owned by `f`, open for
        // the whole call.
        if unsafe { libc::fcntl(f.as_raw_fd(), libc::F_BARRIERFSYNC) } != -1 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if !matches!(e.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL)) {
            return Err(e);
        }
    }
    f.sync_all()
}

/// [`flush`] the file at `path`, which this process may not have written: it is opened for
/// writing, since Windows flushes only a handle that may write (nothing is written).
pub(crate) fn flush_path(path: &Path) -> io::Result<()> {
    flush(&std::fs::OpenOptions::new().write(true).open(path)?)
}

/// Flush a directory's entries (the names in it), as [`flush`] does a file. A documented
/// no-op on Windows (module comment: NTFS journals renames and has no directory flush).
pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    if cfg!(windows) {
        return Ok(());
    }
    flush(&File::open(dir)?)
}

/// Write `bytes` to `dest` through `tmp` (in the same directory): flushed ([`flush`]),
/// renamed, and the directory flushed.
pub(crate) fn write_atomic(tmp: &Path, dest: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic_with(&mut Disk { full: false }, tmp, dest, bytes)
}

/// [`write_atomic`] with full flushes ([`File::sync_all`]): for the manifest.
pub(crate) fn write_atomic_full(tmp: &Path, dest: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic_with(&mut Disk { full: true }, tmp, dest, bytes)
}

pub(crate) fn write_atomic_with(fs: &mut impl Fs, tmp: &Path, dest: &Path, bytes: &[u8]) -> io::Result<()> {
    fs.write_synced(tmp, bytes)?;
    fs.rename(tmp, dest)?;
    fs.sync_dir(dest.parent().unwrap_or(Path::new(".")))
}

/// [`write_atomic`] off the async runtime.
pub(crate) async fn write_atomic_async(tmp: std::path::PathBuf, dest: std::path::PathBuf, bytes: Vec<u8>) -> io::Result<()> {
    tokio::task::spawn_blocking(move || write_atomic(&tmp, &dest, &bytes))
        .await
        .map_err(io::Error::other)?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records each operation, and fails the one named `fail`.
    #[derive(Default)]
    struct Recorder {
        ops: Vec<String>,
        fail: Option<&'static str>,
    }

    impl Recorder {
        fn op(&mut self, name: &'static str, what: &Path) -> io::Result<()> {
            self.ops.push(format!("{name} {}", what.file_name().unwrap().to_string_lossy()));
            if self.fail == Some(name) { Err(io::Error::other(name)) } else { Ok(()) }
        }
    }

    impl Fs for Recorder {
        fn write_synced(&mut self, path: &Path, _: &[u8]) -> io::Result<()> {
            self.op("write+sync", path)
        }
        fn rename(&mut self, _: &Path, to: &Path) -> io::Result<()> {
            self.op("rename", to)
        }
        fn sync_dir(&mut self, dir: &Path) -> io::Result<()> {
            self.op("sync-dir", dir)
        }
    }

    #[test]
    fn the_data_is_flushed_before_the_rename_and_the_directory_after() {
        let mut fs = Recorder::default();
        write_atomic_with(&mut fs, Path::new("/c/doc.cruncha/cruncha.json.tmp"), Path::new("/c/doc.cruncha/cruncha.json"), b"{}").unwrap();
        assert_eq!(fs.ops, ["write+sync cruncha.json.tmp", "rename cruncha.json", "sync-dir doc.cruncha"]);
    }

    #[test]
    fn a_failed_flush_stops_before_the_rename() {
        let mut fs = Recorder { fail: Some("write+sync"), ..Default::default() };
        assert!(write_atomic_with(&mut fs, Path::new("/c/x.tmp"), Path::new("/c/x"), b"{}").is_err());
        assert_eq!(fs.ops, ["write+sync x.tmp"], "the old file stays as it was");
    }

    #[test]
    fn writes_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        for (full, name) in [(false, "m.json"), (true, "f.json")] {
            let dest = dir.path().join(name);
            let tmp = dir.path().join(format!("{name}.tmp"));
            let w = if full { write_atomic_full(&tmp, &dest, b"{\"a\":1}") } else { write_atomic(&tmp, &dest, b"{\"a\":1}") };
            w.unwrap();
            assert_eq!(std::fs::read(&dest).unwrap(), b"{\"a\":1}");
            assert!(!tmp.exists());
        }
    }

    /// A file this process didn't write (as delta-rs's are to the store) is flushed by path,
    /// on every platform: Windows refuses to flush a read-only handle. Its bytes are left as
    /// they were, and a missing file is an error, not a silent success.
    #[test]
    fn a_file_written_by_someone_else_is_flushed() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("00000000000000000001.json");
        std::fs::write(&p, b"{\"commitInfo\":{}}\n").unwrap();
        flush_path(&p).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"{\"commitInfo\":{}}\n");
        assert!(flush_path(&dir.path().join("gone.json")).is_err());
    }

    /// The directory flush works (macOS, Linux) or is the documented no-op (Windows); a
    /// missing directory is an error where there is a flush to fail.
    #[test]
    fn a_directory_is_flushed() {
        let dir = tempfile::tempdir().unwrap();
        sync_dir(dir.path()).unwrap();
        Disk { full: true }.sync_dir(dir.path()).unwrap();
        if !cfg!(windows) {
            assert!(sync_dir(&dir.path().join("gone")).is_err());
        }
    }
}
