// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from looking_glass (crates/looking-glass/src/terminal_apps.rs and main.rs), Copyright (c)
// 2026 acmeanvil, MIT License; see app/src-tauri/LICENSE-LOOKING-GLASS.

//! `PATH` for an app opened from Finder (or a desktop launcher): it gets only the system
//! minimum, so agents installed with Homebrew, npm or cargo (`npx`, `claude`, …) and Python's
//! `uv` wouldn't be found. When the inherited `PATH` looks like that, take the login shell's.
//!
//! The shell gets [`TIMEOUT`]; one that takes longer is killed, and the app keeps the bare
//! `PATH`. What happened is returned as an [`Adopted`], which `run` writes to the debug log
//! once it is open (this runs before it), so a fallback is never silent.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long the login shell has to print its `PATH`. A login shell sources the user's whole
/// profile (version managers, `brew shellenv`, prompt frameworks); a few seconds is common on
/// a busy machine, and the first start after boot is the slowest. The app waits for this only
/// when it was opened with a bare `PATH` (from Finder or a launcher).
pub const TIMEOUT: Duration = Duration::from_secs(10);

/// Whether `PATH` looks like a launcher's bare one (none of the usual tool directories).
fn looks_bare(path: Option<&str>, home: &Path) -> bool {
    let Some(p) = path else { return true };
    let wanted: Vec<PathBuf> = if cfg!(target_os = "macos") {
        vec!["/usr/local/bin".into(), "/opt/homebrew/bin".into()]
    } else {
        vec![home.join(".local/bin"), home.join(".cargo/bin")]
    };
    !std::env::split_paths(p).any(|d| wanted.contains(&d))
}

/// The shell in the account record (`$SHELL` can be stale): Directory Services on macOS, the
/// passwd database elsewhere.
fn account_shell() -> Option<PathBuf> {
    let user = std::env::var("USER").ok()?;
    let out = if cfg!(target_os = "macos") {
        Command::new("dscl").args([".", "-read", &format!("/Users/{user}"), "UserShell"]).output().ok()?
    } else {
        Command::new("getent").args(["passwd", &user]).output().ok()?
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let shell = if cfg!(target_os = "macos") {
        text.split_whitespace().nth(1)?.to_owned()
    } else {
        text.trim().rsplit(':').next().filter(|s| !s.is_empty())?.to_owned()
    };
    Some(PathBuf::from(shell))
}

fn login_shell() -> PathBuf {
    account_shell()
        .filter(|p| p.exists())
        .or_else(|| std::env::var_os("SHELL").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(if cfg!(target_os = "macos") { "/bin/zsh" } else { "/bin/bash" }))
}

/// How a shell prints its `PATH` with `:` separators.
fn print_path_script(shell: &Path) -> &'static str {
    match shell.file_name().and_then(|n| n.to_str()).unwrap_or_default() {
        "nu" => "$env.PATH | str join (char esep)",
        "fish" => "string join : $PATH",
        _ => "printf %s \"$PATH\"",
    }
}

/// The `PATH` a shell printed: its last non-empty line (a profile may print a greeting first),
/// if it names at least one absolute directory.
fn parse_path(stdout: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stdout);
    let line = text.lines().rev().map(str::trim).find(|l| !l.is_empty())?;
    line.split(':').any(|d| d.starts_with('/')).then(|| line.to_owned())
}

/// `PATH` as `shell` sets it up as a login shell, or why not. A shell still running after
/// `timeout` is killed and reaped, never left behind.
fn path_from(shell: &Path, timeout: Duration) -> Result<String, String> {
    let mut child = Command::new(shell)
        .args(["-l", "-c", print_path_script(shell)])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{} didn't start: {e}", shell.display()))?;
    // Read on a thread, so a full pipe can't stall the wait below.
    let mut stdout = child.stdout.take().expect("piped");
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut buf);
        buf
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                // The shell's own children may still hold the pipe: the reader isn't waited for.
                drop(reader);
                return Err(format!("{} didn't print its PATH within {} s and was stopped", shell.display(), timeout.as_secs_f64()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("waiting for {}: {e}", shell.display())),
        }
    };
    let out = reader.join().unwrap_or_default();
    if !status.success() {
        return Err(format!("{} exited with {status}", shell.display()));
    }
    parse_path(&out).ok_or_else(|| format!("{} printed no PATH", shell.display()))
}

/// What [`adopt_login_path`] did, for the debug log.
#[derive(Debug, Clone, PartialEq)]
pub enum Adopted {
    /// The inherited `PATH` was kept (it wasn't bare, or this is Windows).
    Kept,
    /// The login shell's `PATH` was taken.
    Taken { shell: PathBuf, ms: u128 },
    /// The `PATH` was bare and the login shell gave none: tools installed outside the system
    /// folders (agents, `uv`) may not be found.
    Failed(String),
}

impl Adopted {
    /// Write it to the debug log, a failure as a warning.
    pub fn log(&self) {
        match self {
            Adopted::Kept => {}
            Adopted::Taken { shell, ms } => crate::applog::info("app", format!("PATH taken from the login shell {} ({ms} ms)", shell.display())),
            Adopted::Failed(why) => crate::applog::warn(
                "app",
                format!("the app was opened with the system's bare PATH and the login shell's couldn't be read ({why}); agents and tools installed outside the system folders may not be found"),
            ),
        }
    }
}

/// Call first thing in `main`, before any thread reads the environment; log the result once
/// the debug log is open.
pub fn adopt_login_path() -> Adopted {
    if cfg!(windows) {
        return Adopted::Kept; // GUI apps get the user's full PATH there
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    if !looks_bare(std::env::var("PATH").ok().as_deref(), &home) {
        return Adopted::Kept;
    }
    let shell = login_shell();
    let start = Instant::now();
    match path_from(&shell, TIMEOUT) {
        Ok(path) => {
            // Safe: called before anything else runs or reads the environment.
            unsafe { std::env::set_var("PATH", path) };
            Adopted::Taken { shell, ms: start.elapsed().as_millis() }
        }
        Err(why) => {
            eprintln!("cruncha: {why}; keeping the bare PATH");
            Adopted::Failed(why)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)] // Windows never adopts a login PATH (`:`-separated paths here)
    fn a_launchers_path_is_bare_a_shells_is_not() {
        let home = Path::new("/Users/x");
        assert!(looks_bare(Some("/usr/bin:/bin:/usr/sbin:/sbin"), home));
        assert!(looks_bare(None, home));
        let full = if cfg!(target_os = "macos") { "/usr/local/bin:/usr/bin" } else { "/Users/x/.cargo/bin:/usr/bin" };
        assert!(!looks_bare(Some(full), home));
        assert_eq!(print_path_script(Path::new("/Users/x/.cargo/bin/nu")), "$env.PATH | str join (char esep)");
    }

    #[test]
    fn what_a_shell_prints_is_read_as_a_path() {
        assert_eq!(parse_path(b"/opt/homebrew/bin:/usr/bin\n").as_deref(), Some("/opt/homebrew/bin:/usr/bin"));
        // A greeting from the profile first: the PATH is the last line.
        assert_eq!(parse_path(b"Welcome!\n\n/usr/local/bin:/bin\n\n").as_deref(), Some("/usr/local/bin:/bin"));
        assert_eq!(parse_path(b""), None);
        assert_eq!(parse_path(b"command not found\n"), None);
    }

    /// A stub "login shell": a script that ignores its arguments and runs `body`.
    #[cfg(unix)]
    fn stub(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    /// The shell's output, its failures and the timeout, with stub shells: nothing here depends
    /// on the developer's own shell or on how busy the machine is (the hanging stub sleeps far
    /// longer than its timeout; the others get a minute).
    #[test]
    #[cfg(unix)]
    fn a_login_shell_gives_its_path_or_a_reason() {
        let d = tempfile::tempdir().unwrap();
        let minute = Duration::from_secs(60);
        let ok = stub(d.path(), "sh-ok", "echo 'Last login: today'\nprintf %s /stub/bin:/usr/bin");
        assert_eq!(path_from(&ok, minute).as_deref(), Ok("/stub/bin:/usr/bin"));
        let fails = stub(d.path(), "sh-fails", "printf %s /usr/bin\nexit 3");
        assert!(path_from(&fails, minute).unwrap_err().contains("exited"));
        let empty = stub(d.path(), "sh-empty", "true");
        assert!(path_from(&empty, minute).unwrap_err().contains("printed no PATH"));
        assert!(path_from(&d.path().join("missing"), minute).unwrap_err().contains("didn't start"));
        // A shell that hangs is stopped at the timeout, not waited for.
        let slow = stub(d.path(), "sh-slow", "exec sleep 600");
        let t = Instant::now();
        let e = path_from(&slow, Duration::from_millis(300)).unwrap_err();
        assert!(e.contains("within") && e.contains("stopped"), "{e}");
        assert!(t.elapsed() < minute, "{:?}", t.elapsed());
    }

    /// The real login shell, as a smoke test that a slow machine can't fail: what comes back,
    /// when it comes back in time, is a PATH.
    #[test]
    #[cfg(unix)]
    fn the_real_login_shell_gives_a_path_or_a_reason() {
        match path_from(&login_shell(), TIMEOUT) {
            Ok(p) => assert!(p.contains('/'), "{p}"),
            Err(e) => eprintln!("the login shell gave no PATH here: {e}"),
        }
    }
}
