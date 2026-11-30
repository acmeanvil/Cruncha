// SPDX-License-Identifier: GPL-3.0-or-later
//! Stop reaches a Rust cell whatever it is doing (ADR-0038): a tight loop, a host call (a
//! sleep, the one blocking call an empty WASI context leaves) and a growing allocation each
//! end within a bound after the epoch is advanced, as the app's ■ Stop does. Needs Cruncha's
//! Rust toolchain; without it the test says so and passes.

mod support;

use std::time::{Duration, Instant};

use cruncha_kernel_rs::cells::Request;
use serde_json::json;

/// The cell with input `mode`: 0 returns at once (to build it untimed), 1 gets stuck.
fn request(source: &str, mode: f64) -> Request {
    let mut inputs = serde_json::Map::new();
    inputs.insert("mode".into(), json!({"type": "number", "value": {"type": "float", "value": mode}, "unit": null}));
    Request { cell: "R".into(), source: source.into(), defines: vec!["x".into()], inputs }
}

/// Aborts the test process if the test is still running after `limit`: a cell that was never
/// stopped would keep the binary alive for ever (the runtime waits for it at the end).
fn deadline(limit: Duration) -> std::sync::mpsc::Sender<()> {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(limit) {
            eprintln!("stop test still running after {limit:?}: a cell wasn't stopped; aborting");
            std::process::abort();
        }
    });
    tx
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_ends_a_loop_a_sleep_and_an_allocation() {
    let armed = deadline(Duration::from_secs(900));
    let Some(tc) = support::toolchain() else { return };
    let (_work, cells) = support::cells(&tc).await;
    let cells = std::sync::Arc::new(cells);
    let cases = [
        ("a tight loop", "let mut i: u64 = 0;\nwhile mode > 0.0 { i = std::hint::black_box(i.wrapping_add(1)); }\nlet x = i;"),
        ("a host call (sleep)", "if mode > 0.0 { std::thread::sleep(std::time::Duration::from_secs(20)); }\nlet x = 1.0;"),
        (
            "a growing allocation",
            "let mut v: Vec<Vec<u8>> = Vec::new();\nwhile mode > 0.0 && v.len() < 200 { v.push(vec![1u8; 1 << 22]); std::hint::black_box(&v); if v.len() == 199 { v.clear(); } }\nlet x = v.len();",
        ),
    ];
    for (what, source) in cases {
        let built = cells.run(&request(source, 0.0), None).await;
        assert!(built.ok, "{what}: {:?}", built.error);
        let (c, req) = (cells.clone(), request(source, 1.0));
        let run = tokio::spawn(async move { c.run(&req, None).await });
        tokio::time::sleep(Duration::from_millis(500)).await;
        let stopped_at = Instant::now();
        // What ■ Stop does to a Rust cell (`python.rs` `stop`).
        cells.stop();
        let out = tokio::time::timeout(Duration::from_secs(25), run).await;
        let took = stopped_at.elapsed();
        println!("{what}: {:?} after {:.2} s", out.as_ref().map(|r| r.as_ref().map(|o| (o.interrupted, o.error.clone()))), took.as_secs_f64());
        let out = out.unwrap_or_else(|_| panic!("{what}: still running long after Stop")).unwrap();
        assert!(!out.ok && out.interrupted, "{what}: it was stopped, not finished: {:?}", out.error);
        assert!(took < Duration::from_secs(2), "{what}: {took:?}");
    }

    // A sleep nobody stops still sleeps for as long as it asked (Stop's sleep is WASI's, made
    // stoppable).
    let t = Instant::now();
    let slept = cells.run(&request("if mode > 0.0 { std::thread::sleep(std::time::Duration::from_millis(300)); }\nlet x = 2.0;", 1.0), None).await;
    assert!(slept.ok, "{:?}", slept.error);
    let built_and_slept = t.elapsed();
    let t = Instant::now();
    let again = cells.run(&request("if mode > 0.0 { std::thread::sleep(std::time::Duration::from_millis(300)); }\nlet x = 2.0;", 1.0), None).await;
    assert!(again.ok && t.elapsed() >= Duration::from_millis(300), "{:?} {built_and_slept:?}", t.elapsed());

    // Stop while the cell is still being built: it doesn't start when the build ends (the
    // epoch Stop advanced came before the cell had a deadline).
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let source = format!("let n = {nonce}u128;\nlet mut i: u64 = 0;\nwhile mode > 0.0 {{ i = std::hint::black_box(i.wrapping_add(1)); }}\nlet x = n as f64;");
    let (c, req) = (cells.clone(), request(&source, 1.0));
    let run = tokio::spawn(async move { c.run(&req, None).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    cells.stop();
    let out = tokio::time::timeout(Duration::from_secs(120), run).await.expect("a cell stopped during its build ran on").unwrap();
    assert!(!out.ok && out.interrupted, "{:?}", out.error);
    let _ = armed.send(());
}
