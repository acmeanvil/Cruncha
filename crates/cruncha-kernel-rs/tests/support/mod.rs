// SPDX-License-Identifier: GPL-3.0-or-later
//! What the Rust-cell tests share: the toolchain (`CRUNCHA_TEST_RUST_BASE`, a folder holding
//! `rustup/` and `cargo/`, or Cruncha's own under the app's data), on Windows the build
//! sandbox's launcher (this crate's `cruncha-build-sandbox`), and one prelude build for every
//! test (under the temp folder, never the app's data) while each test gets a fresh cell cache,
//! so a failed run can't leave a state the next one starts from.

#![allow(dead_code)]

use std::path::PathBuf;

use cruncha_kernel_py::sandbox::Launcher;
use cruncha_kernel_rs::Toolchain;
use cruncha_kernel_rs::cells::Cells;

/// The toolchain, or `None` (the test then says so and passes).
pub fn toolchain() -> Option<Toolchain> {
    let Some(base) = std::env::var_os("CRUNCHA_TEST_RUST_BASE").map(PathBuf::from).or_else(Toolchain::default_base) else {
        cruncha_kernel_py::env::test_skip("no Rust toolchain for cells");
        return None;
    };
    let tc = cruncha_kernel_rs::env::ready(&base);
    if tc.is_none() {
        cruncha_kernel_py::env::test_skip(&format!("no Rust toolchain for cells under {}", base.display()));
    }
    tc
}

/// The launcher a Windows build needs; `None` elsewhere.
pub fn launcher() -> Option<Launcher> {
    if cfg!(windows) { Some(Launcher { program: env!("CARGO_BIN_EXE_cruncha-build-sandbox").into(), args: vec![] }) } else { None }
}

/// Where every test's prelude is built (shared: only stage 1 writes it).
pub fn prelude_root() -> PathBuf {
    std::env::temp_dir().join("cruncha-rust-test-prelude")
}

/// A runner with a fresh cell cache (the returned folder) and the shared prelude, already
/// built, so no test's timing includes the prelude's build.
pub async fn cells(tc: &Toolchain) -> (tempfile::TempDir, Cells) {
    let work = tempfile::tempdir().unwrap();
    let cells = fresh(tc, work.path());
    cells.prelude().await.expect("the Rust prelude builds");
    (work, cells)
}

/// Another runner (a new session) over the cell cache at `work`.
pub fn fresh(tc: &Toolchain, work: &std::path::Path) -> Cells {
    Cells::new(tc.clone(), work.to_path_buf()).unwrap().with_launcher(launcher()).with_prelude_root(prelude_root())
}
