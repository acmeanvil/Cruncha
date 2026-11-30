// SPDX-License-Identifier: GPL-3.0-or-later
//! The single-writer lock (`.lock`) is released when its `Store` is dropped, even while a
//! copy of its file descriptor lives on in a child process that hasn't started its program
//! yet (ADR-0032 package 11: a document closed and opened again at once was refused as "open
//! for writing by another process").
//!
//! A `flock` belongs to the open file, not to one descriptor: a child forked by another thread
//! (any `Command` that can't use `posix_spawn`, a library that forks) has a copy of every
//! descriptor until it starts its program, and a copy keeps the lock after the `Store` closes
//! its own. Unlocking before closing releases it whatever copies exist.

#![cfg(unix)]

use std::os::unix::process::CommandExt as _;
use std::time::Duration;

use cruncha_store::Store;

#[tokio::test]
async fn a_dropped_store_releases_its_lock_while_a_forked_child_holds_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("l.cruncha");
    let store = Store::create(&path, "user:test").await.unwrap();
    // A child forked now holds a copy of the store's descriptors for a second and a half
    // before it starts `true` (which closes them: they are close-on-exec). `status` waits for
    // the child, so it runs on a thread of its own.
    let child = std::thread::spawn(|| {
        let mut cmd = std::process::Command::new("true");
        // SAFETY: the closure only sleeps (nanosleep is async-signal-safe) and allocates nothing.
        unsafe {
            cmd.pre_exec(|| {
                std::thread::sleep(Duration::from_millis(1500));
                Ok(())
            });
        }
        cmd.status().unwrap()
    });
    tokio::time::sleep(Duration::from_millis(300)).await; // the fork has happened
    drop(store);
    let reopened = Store::open(&path).await;
    assert!(child.join().unwrap().success());
    reopened.expect("the closed document opens again at once");
}
