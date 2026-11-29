// SPDX-License-Identifier: GPL-3.0-or-later
//! Set up Cruncha's Rust toolchain for cells (rustup-init, checksum-checked; 1.99.1 with
//! `wasm32-wasip2`; the prelude built) under `<base>`, as the app's "Set up Rust" does.
//!
//!     cargo run -p cruncha-kernel-rs --example setup_rust -- [<base>]
//!
//! Without `<base>`, the app's own place (`Toolchain::default_base()`). CI uses it for the
//! kernel's tests (`CRUNCHA_TEST_RUST_BASE=<base>`).

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let base = std::env::args_os().nth(1).map(std::path::PathBuf::from).or_else(cruncha_kernel_rs::Toolchain::default_base).expect("a base folder");
    match cruncha_kernel_rs::env::setup(&base, |step| println!("{step:?}")).await {
        Ok(tc) => println!("ready: {}", tc.rustup_home.display()),
        Err(e) => {
            eprintln!("setup failed: {e}");
            std::process::exit(1);
        }
    }
}
