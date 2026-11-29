// SPDX-License-Identifier: GPL-3.0-or-later
// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Windows (ADR-0030): the Python worker's launcher, which runs it in its AppContainer.
    #[cfg(windows)]
    if std::env::args_os().nth(1).is_some_and(|a| a == "--py-sandbox") {
        std::process::exit(cruncha_kernel_py::sandbox::windows::launch(std::env::args_os().skip(2).collect()));
    }
    // Windows (ADR-0037): a Rust cell's compiler, run in the build's AppContainer.
    #[cfg(windows)]
    if std::env::args_os().nth(1).is_some_and(|a| a == "--build-sandbox") {
        std::process::exit(cruncha_kernel_py::sandbox::windows::launch_build(std::env::args_os().skip(2).collect()));
    }
    // The built-in agent (ADR-0009): the agent panel starts this program as an ACP agent.
    let mut args = std::env::args().skip(1);
    let first = args.next();
    // The stdio bridge to Cruncha's MCP server, for agents without HTTP MCP.
    if first.as_deref() == Some("--mcp-stdio") {
        let url = args.next().unwrap_or_default();
        if let Err(e) = cruncha_agent::bridge::run(&url) {
            eprintln!("cruncha: MCP bridge: {e}");
            std::process::exit(1);
        }
        return;
    }
    if first.as_deref() == Some("--acp-agent") {
        if let Err(e) = cruncha_agent::run(args.collect()) {
            eprintln!("cruncha-agent: {e}");
            std::process::exit(1);
        }
        return;
    }
    cruncha_app_lib::run()
}
