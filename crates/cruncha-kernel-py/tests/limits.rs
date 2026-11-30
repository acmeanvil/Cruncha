// SPDX-License-Identifier: GPL-3.0-or-later
//! The worker's limits are enforced from outside it (ADR-0032 SBX-6, pattern 5): a cell that
//! allocates without bound, prints without bound, writes a huge file, fills its scratch
//! folder, leaves work running or starts a program ends with a message saying which limit,
//! and the next run works. The limits are lowered here so the tests are quick.

mod support;

use cruncha_kernel_py::limits::Limits;
use cruncha_kernel_py::{Error, Kernel, Status};
use std::time::{Duration, Instant};
use support::{kernel, limits, probe, req};

/// After a limit stopped it, a worker starts again and runs.
async fn next_run_works(dir: &std::path::Path, l: Limits) {
    let mut k = kernel(dir, l).await.expect("a new worker starts");
    let (status, v) = probe(&mut k, "r = 6 * 7").await;
    assert_eq!((status, v.as_str()), (Status::Done, "42"));
}

/// The cell's message, from the run's error or the kernel's.
fn message(out: &Result<cruncha_kernel_py::RunResult, Error>) -> String {
    match out {
        Ok(r) => r.error.as_ref().map(|e| format!("{}: {}", e.kind, e.message)).unwrap_or_default(),
        Err(e) => e.to_string(),
    }
}

#[tokio::test]
async fn a_cell_that_allocates_without_bound_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let l = Limits { memory: 400 << 20, ..limits() };
    let Some(mut k) = kernel(&dir.path().join("w"), l.clone()).await else { return };
    let t = Instant::now();
    // Touched memory (not lazily zeroed pages), 8 MB at a time.
    let out = tokio::time::timeout(Duration::from_secs(120), k.run(&req("x = []\nwhile True:\n    x.append(b'\\x01' * (8 << 20))"), None)).await.expect("the limit ends it");
    let m = message(&out);
    println!("after {:?}: {m}", t.elapsed());
    // Unix: the app's watchdog stops the worker. Windows: the Job Object refuses the
    // allocation (a MemoryError in the cell) or the watchdog stops it, whichever is first.
    assert!(m.contains("400 MB") && m.contains("memory"), "{m}");
    match &out {
        Err(Error::Limit(_)) => {}
        Ok(r) if cfg!(windows) => assert_eq!(r.status, Status::Error),
        other => panic!("{other:?}"),
    }
    drop(k);
    next_run_works(&dir.path().join("w"), l).await;
}

#[tokio::test]
async fn printing_without_bound_is_cut_or_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let l = Limits { memory: 400 << 20, ..limits() };
    let Some(mut k) = kernel(&dir.path().join("w"), l.clone()).await else { return };
    // With the worker's own cap lifted, a cell's prints grow the worker until its memory limit.
    let src = "import cruncha_worker.main as m\nm.MAX_CAPTURE = 1 << 62\nwhile True:\n    print('x' * 1_000_000)";
    let out = tokio::time::timeout(Duration::from_secs(120), k.run(&req(src), None)).await.expect("the limit ends it");
    let m = message(&out);
    assert!(m.contains("memory"), "{m}");
    drop(k);
    next_run_works(&dir.path().join("w"), l).await;
}

#[tokio::test]
async fn a_huge_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    // Windows has no per-file limit: there the scratch quota stops it.
    let l = Limits { file_size: 10 << 20, scratch: 30 << 20, ..limits() };
    let Some(mut k) = kernel(&dir.path().join("w"), l.clone()).await else { return };
    let src = "import time\nwith open('huge.bin', 'wb') as f:\n    for i in range(400):\n        f.write(b'\\x00' * (1 << 20))\n        f.flush()\n        time.sleep(0.01)\nr = 'wrote'";
    let out = tokio::time::timeout(Duration::from_secs(120), k.run(&req(src), None)).await.expect("the limit ends it");
    let m = message(&out);
    println!("{m}");
    if cfg!(unix) {
        let r = out.as_ref().expect("the cell fails, the worker stays");
        assert_eq!(r.status, Status::Error);
        assert!(m.contains("File too large") && m.contains("may be at most 10 MB"), "{m}");
        // The worker is still usable.
        assert_eq!(probe(&mut k, "r = 1").await.0, Status::Done);
    } else {
        assert!(matches!(out, Err(Error::Limit(_))) && m.contains("30 MB"), "{m}");
    }
    drop(k);
    next_run_works(&dir.path().join("w"), l).await;
}

#[tokio::test]
async fn filling_the_scratch_folder_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let l = Limits { scratch: 30 << 20, ..limits() };
    let Some(mut k) = kernel(&dir.path().join("w"), l.clone()).await else { return };
    // Many files, each under the file limit.
    let src = "import time\nfor i in range(400):\n    with open(f'part-{i}.bin', 'wb') as f:\n        f.write(b'\\x00' * (1 << 20))\n    time.sleep(0.01)\nr = 'wrote'";
    let out = tokio::time::timeout(Duration::from_secs(120), k.run(&req(src), None)).await.expect("the limit ends it");
    let m = message(&out);
    assert!(matches!(out, Err(Error::Limit(_))) && m.contains("30 MB") && m.contains("disk"), "{m}");
    drop(k);
    next_run_works(&dir.path().join("w"), l).await;
}

#[tokio::test]
async fn work_left_running_after_a_cell_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let l = Limits { idle_cpu: 0.5, idle_window: Duration::from_millis(1500), ..limits() };
    let Some(mut k) = kernel(&dir.path().join("w"), l.clone()).await else { return };
    // An ordinary cell, then idle: nothing happens.
    assert_eq!(probe(&mut k, "import numpy as np\nr = float(np.ones(1000).sum())").await.0, Status::Done);
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(k.is_alive() && k.limit_hit().is_none(), "{:?}", k.limit_hit());
    // A cell that leaves a thread spinning.
    let (status, _) = probe(&mut k, "import threading\ndef spin():\n    while True:\n        pass\nthreading.Thread(target=spin, daemon=True).start()\nr = 'left running'").await;
    assert_eq!(status, Status::Done);
    let t = Instant::now();
    while k.is_alive() && t.elapsed() < Duration::from_secs(60) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let why = k.limit_hit().unwrap_or_default();
    assert!(!k.is_alive() && why.contains("kept working"), "{why}");
    // The next request says so.
    let out = k.run(&req("r = 1"), None).await;
    assert!(matches!(&out, Err(Error::Limit(m)) if m.contains("kept working")) || matches!(&out, Err(Error::Died(_))), "{out:?}");
    drop(k);
    next_run_works(&dir.path().join("w"), l).await;
}

#[tokio::test]
async fn starting_a_program_is_refused_with_a_message() {
    let dir = tempfile::tempdir().unwrap();
    let Some(mut k): Option<Kernel> = kernel(&dir.path().join("w"), limits()).await else { return };
    for src in [
        "import subprocess, sys\nr = subprocess.run([sys.executable, '-c', 'print(1)'], capture_output=True).stdout.decode()",
        "import os\nr = os.system('echo hi')",
        "import multiprocessing\np = multiprocessing.Process(target=print)\np.start()\nr = 'started'",
    ] {
        let (status, m) = probe(&mut k, src).await;
        assert_eq!(status, Status::Error, "{src}: {m}");
        assert!(m.contains("can't start other programs"), "{src}: {m}");
    }
    assert_eq!(probe(&mut k, "r = 1").await.0, Status::Done, "the worker stays usable");
}
