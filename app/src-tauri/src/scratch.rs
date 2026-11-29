// SPDX-License-Identifier: GPL-3.0-or-later
//! The Python worker's scratch folders (ADR-0032 PLAT-5, SBX-5): one per open document, made
//! fresh, removed when the document closes, and swept at start-up when the process that made
//! one has gone.
//!
//! A folder `cruncha-worker-<pid>-<n>` in the system's temporary folder is held by a lock on
//! the file beside it (`….lock`, outside the folder, where the sandboxed worker can't touch
//! it). While its document is open the lock is held; a lock that can be taken means the
//! process that held it has ended (however it ended), so the sweep removes that folder. Before
//! this, every run of the app (and of its tests) left `cruncha-worker-<pid>` behind, and a
//! process that got a recycled pid started with an earlier session's files.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const PREFIX: &str = "cruncha-worker-";

/// One document's scratch folder. The folder itself is made by the worker's start (the
/// sandbox needs it to exist); dropping this removes it.
#[derive(Debug)]
pub struct Scratch {
    dir: PathBuf,
    lock_path: PathBuf,
    lock: Option<File>,
}

impl Scratch {
    /// A new, unused folder name under `root`, with its lock held.
    pub fn new(root: &Path) -> Scratch {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("{PREFIX}{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst));
        let dir = root.join(&name);
        let lock_path = root.join(format!("{name}.lock"));
        // Whatever an earlier process with this pid left there is not ours.
        remove(&dir);
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .and_then(|f| f.try_lock().map(|()| f).map_err(std::io::Error::other));
        let lock = match lock {
            Ok(f) => Some(f),
            Err(e) => {
                // The folder still works; only the sweep after a crash can't tell it's ours.
                crate::applog::warn("python", format!("scratch folder {name}: couldn't hold its lock: {e}"));
                None
            }
        };
        Scratch { dir, lock_path, lock }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        remove(&self.dir);
        // Unlocked (closed) first: Windows doesn't remove an open file.
        if let Some(held) = self.lock.take() {
            drop(held);
            let _ = std::fs::remove_file(&self.lock_path);
        }
    }
}

fn remove(dir: &Path) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => crate::applog::warn("python", format!("couldn't remove the scratch folder {}: {e}", dir.display())),
    }
}

/// Is the lock at `path` free (its holder has ended)? A missing lock file counts as free.
fn lock_is_free(path: &Path) -> bool {
    match File::open(path) {
        Ok(f) => f.try_lock_shared().is_ok(),
        Err(_) => true,
    }
}

/// Is process `pid` running? Only for folders from before the locks (`cruncha-worker-<pid>`).
#[cfg(unix)]
fn running(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else { return false };
    // SAFETY: signal 0 only checks that the process exists and may be signalled.
    let r = unsafe { libc::kill(pid, 0) };
    r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(not(unix))]
fn running(_pid: u32) -> bool {
    true // never shipped on Windows without the locks: left alone
}

/// Remove the scratch folders under `root` whose process has ended. Returns how many went.
pub fn sweep(root: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(root) else { return 0 };
    let mut removed = 0;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix(PREFIX) else { continue };
        let path = e.path();
        if let Some(stem) = rest.strip_suffix(".lock") {
            // A lock left without its folder.
            if !root.join(format!("{PREFIX}{stem}")).exists() && lock_is_free(&path) {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        }
        if !path.is_dir() {
            continue;
        }
        let dead = match rest.split_once('-') {
            // `<pid>-<n>`: held by its lock.
            Some(_) => lock_is_free(&root.join(format!("{name}.lock"))),
            // `<pid>`: from before the locks.
            None => rest.parse::<u32>().is_ok_and(|pid| pid != std::process::id() && !running(pid)),
        };
        if dead {
            remove(&path);
            let _ = std::fs::remove_file(root.join(format!("{name}.lock")));
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_documents_folder_is_its_own_and_goes_when_it_is_dropped() {
        let root = tempfile::tempdir().unwrap();
        let a = Scratch::new(root.path());
        let b = Scratch::new(root.path());
        assert_ne!(a.dir(), b.dir(), "two documents share a folder");
        std::fs::create_dir_all(a.dir().join("matplotlib")).unwrap(); // what the worker's start does
        std::fs::write(a.dir().join("left.txt"), "x").unwrap();
        drop(a);
        let names: Vec<String> = std::fs::read_dir(root.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names.len(), 1, "only b's lock should be left: {names:?}");
        assert!(names[0].ends_with(".lock"));
        drop(b);
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[test]
    fn the_sweep_removes_folders_whose_process_ended_and_keeps_live_ones() {
        let root = tempfile::tempdir().unwrap();
        let live = Scratch::new(root.path());
        std::fs::create_dir_all(live.dir()).unwrap();
        // A crashed session: its folder and an unheld lock.
        let dead = root.path().join("cruncha-worker-999999-3");
        std::fs::create_dir_all(dead.join("matplotlib")).unwrap();
        std::fs::write(root.path().join("cruncha-worker-999999-3.lock"), "").unwrap();
        // One whose lock file is missing, and a lock left alone.
        std::fs::create_dir_all(root.path().join("cruncha-worker-999999-4")).unwrap();
        std::fs::write(root.path().join("cruncha-worker-999999-9.lock"), "").unwrap();
        // Something else in the temporary folder.
        std::fs::create_dir_all(root.path().join("someone-elses")).unwrap();
        assert_eq!(sweep(root.path()), 2);
        assert!(live.dir().is_dir(), "a live document's folder was removed");
        assert!(!dead.exists());
        assert!(!root.path().join("cruncha-worker-999999-4").exists());
        assert!(!root.path().join("cruncha-worker-999999-9.lock").exists());
        assert!(root.path().join("someone-elses").exists());
    }

    #[cfg(unix)]
    #[test]
    fn folders_from_before_the_locks_go_only_when_their_process_has_ended() {
        let root = tempfile::tempdir().unwrap();
        let mine = root.path().join(format!("cruncha-worker-{}", std::process::id()));
        std::fs::create_dir_all(&mine).unwrap();
        // pid 1 (launchd, init) is always running.
        let init = root.path().join("cruncha-worker-1");
        std::fs::create_dir_all(&init).unwrap();
        // A pid far above any this system hands out.
        let gone = root.path().join("cruncha-worker-2147483000");
        std::fs::create_dir_all(&gone).unwrap();
        assert_eq!(sweep(root.path()), 1);
        assert!(mine.exists() && init.exists());
        assert!(!gone.exists());
    }
}
