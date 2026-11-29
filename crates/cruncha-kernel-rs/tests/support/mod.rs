// SPDX-License-Identifier: GPL-3.0-or-later
//! What the Rust-cell tests share: the toolchain (`CRUNCHA_TEST_RUST_BASE`, a folder holding
//! `rustup/` and `cargo/`, or Cruncha's own under the app's data) and, on Windows, the build
//! sandbox's launcher (this crate's `cruncha-build-sandbox`).

#![allow(dead_code)]

use cruncha_kernel_py::sandbox::Launcher;
use cruncha_kernel_rs::Toolchain;

/// The toolchain, or `None` (the test then says so and passes).
pub fn toolchain() -> Option<Toolchain> {
    let base = std::env::var_os("CRUNCHA_TEST_RUST_BASE").map(std::path::PathBuf::from).or_else(Toolchain::default_base)?;
    let tc = cruncha_kernel_rs::env::ready(&base);
    if tc.is_none() {
        eprintln!("no Rust toolchain for cells under {}; skipping", base.display());
    }
    tc
}

/// The launcher a Windows build needs; `None` elsewhere.
pub fn launcher() -> Option<Launcher> {
    if cfg!(windows) { Some(Launcher { program: env!("CARGO_BIN_EXE_cruncha-build-sandbox").into(), args: vec![] }) } else { None }
}
