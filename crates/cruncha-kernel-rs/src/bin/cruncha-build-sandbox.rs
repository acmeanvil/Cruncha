// SPDX-License-Identifier: GPL-3.0-or-later
//! `cruncha-build-sandbox <program> <args…>`: run a Rust cell's compiler in the build's Windows
//! sandbox (ADR-0037; `cruncha_kernel_py::sandbox::windows::launch_build`). The app does the
//! same as `cruncha-app --build-sandbox`; this binary is what the crate's tests use.

fn main() {
    #[cfg(windows)]
    std::process::exit(cruncha_kernel_py::sandbox::windows::launch_build(std::env::args_os().skip(1).collect()));
    #[cfg(not(windows))]
    {
        eprintln!("cruncha-build-sandbox: Windows only (macOS uses sandbox-exec)");
        std::process::exit(2);
    }
}
