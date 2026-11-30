// SPDX-License-Identifier: GPL-3.0-or-later
//! The worker's sandbox (ADR-0005): on macOS, the worker runs under `sandbox-exec` with a
//! deny-by-default profile. It may read its Python environment, the worker package and the
//! system's libraries and fonts, and write only its own scratch directory. It has no network,
//! can't start other programs, and can't read the user's files (documents included: values
//! reach a cell through the protocol, never by path).
//!
//! `sandbox-exec` is deprecated by Apple but is what the OS itself, Bazel and others still use
//! for this.
//!
//! On Windows (ADR-0030) the same rules come from an AppContainer with no capabilities (no
//! network; files only where its SID is granted) inside a Job Object (no other processes; the
//! worker dies with the launcher). A [`Launcher`] (the app's own executable with
//! `--py-sandbox`, or `cruncha-sandbox` in tests) starts the worker there, much as
//! `sandbox-exec` does; [`windows::prepare`] grants the readable trees and the scratch
//! directory first. On Windows a sandbox without a launcher is an error, never a fallback.
//!
//! On Linux (ADR-0040) the same rules come from Landlock (files) and a seccomp filter (no
//! network, no new processes, nothing done to other processes), applied in the child between
//! `fork` and `exec` with everything prepared before the fork ([`linux`]). A kernel without
//! them is an error that says what is missing ([`available`]), never an unconfined worker; so
//! is any other system without a sandbox. Besides the sandbox, the worker gets only the
//! environment it needs, a scratch folder of its own, and the limits the kernel enforces from
//! outside it ([`crate::limits`]).
//!
//! [`Rules`] are the same confinement for other tools: a Rust cell's compiler (ADR-0037), on
//! macOS by an SBPL profile, on Windows by its own AppContainer and Job Object, on Linux by
//! Landlock and seccomp.

#[cfg(windows)]
pub mod windows;
#[cfg(target_os = "linux")]
pub mod linux;

use std::path::{Path, PathBuf};
use tokio::process::Command;

/// What a sandboxed worker may touch.
#[derive(Debug, Clone, PartialEq)]
pub struct Sandbox {
    /// Readable trees: the Python environments (interpreter and packages) and the worker
    /// package.
    pub read: Vec<PathBuf>,
    /// The only writable directory (matplotlib's cache, temp files). Created on start.
    pub scratch: PathBuf,
    /// Windows: what starts the worker in its AppContainer. Unused elsewhere.
    pub launcher: Option<Launcher>,
}

/// A program that runs `<program> <args…> <python> <python's args…>` in the Windows sandbox.
#[derive(Debug, Clone, PartialEq)]
pub struct Launcher {
    pub program: PathBuf,
    pub args: Vec<String>,
}

/// The Windows launcher's first argument: `--memory=<bytes>`, the most the worker's job may
/// commit (ADR-0032 SBX-6).
pub const MEMORY_ARG: &str = "--memory=";

/// The sandbox program, if this system has one.
pub fn program() -> Option<&'static Path> {
    let p = Path::new("/usr/bin/sandbox-exec");
    (cfg!(target_os = "macos") && p.exists()).then_some(p)
}

/// Whether this system can confine Python and Rust cells, and if not, why (for the page and the
/// log; starting a worker or a build gives the same error). Windows: the launcher is checked
/// when the worker starts.
pub fn available() -> Result<(), String> {
    if cfg!(windows) {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    return linux::support().map(|_| ());
    #[cfg(not(target_os = "linux"))]
    program().map(|_| ()).ok_or_else(|| {
        if cfg!(target_os = "macos") {
            "this Mac has no /usr/bin/sandbox-exec, so Python and Rust cells can't be sandboxed".to_owned()
        } else {
            "Cruncha has no sandbox for Python and Rust cells on this system".to_owned()
        }
    })
}

/// A path as the sandbox sees it: resolved (`/var` is `/private/var`), quoted for SBPL.
fn quoted(p: &Path) -> String {
    let real = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = real.display().to_string();
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The directories above `paths` (each as given and as resolved), but `/`: a path's metadata
/// can be read only along the way to what the sandbox may read (ADR-0032 SBX-7).
fn ancestors(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for p in paths.iter().flat_map(|p| [p.clone(), real(p)]) {
        for a in p.ancestors().skip(1) {
            if a != Path::new("/") && !a.as_os_str().is_empty() && !out.iter().any(|x| x == a) {
                out.push(a.to_path_buf());
            }
        }
    }
    out
}

impl Sandbox {
    /// The SBPL profile. File metadata (a file's size and dates) only of the
    /// trees it may read and the folders above them, never of the user's other files
    /// (SBX-7); whether a path exists still shows, as EPERM rather than ENOENT, which a profile
    /// can't hide. System information (`sysctl`) stays readable, the computer's name with it: `os.uname`
    /// needs it, and NumPy and `ctypes` call that when they are imported.
    pub fn profile(&self) -> String {
        let read: Vec<String> = self.read.iter().map(|p| format!("(subpath {})", quoted(p))).collect();
        let scratch = quoted(&self.scratch);
        let mut trees = self.read.clone();
        trees.push(self.scratch.clone());
        let literals = ancestors(&trees).iter().map(|p| format!("(literal {})", sbpl_string(p))).collect::<Vec<_>>().join(" ");
        format!(
            r#"(version 1)
(deny default)
(allow process-exec* (subpath {exec}))
(allow signal (target self))
(allow sysctl-read)
(allow file-read-metadata (literal "/") {literals}
  (literal "/private") (literal "/var") (literal "/tmp") (literal "/etc") (subpath "/dev"))
(allow file-read*
  (literal "/")
  {read}
  (subpath {scratch})
  (subpath "/System") (subpath "/usr/lib") (subpath "/usr/share") (subpath "/Library/Fonts")
  (subpath "/private/var/db/timezone") (literal "/private/etc/localtime")
  (literal "/dev/null") (literal "/dev/random") (literal "/dev/urandom"))
(allow file-write* (subpath {scratch}) (literal "/dev/null"))
(allow file-ioctl (literal "/dev/null"))
"#,
            exec = self.read.first().map(|p| quoted(p)).unwrap_or_else(|| "\"/nonexistent\"".into()),
            read = read.join(" "),
        )
    }
}

impl Sandbox {
    /// The command that starts `python` in this sandbox. A system without one is an error,
    /// never an unsandboxed start (ADR-0040). The kernel sets its environment (only what the
    /// worker needs) and the limits it enforces itself; `limits.memory` also goes to the Windows
    /// launcher, whose Job Object holds the job to it.
    pub(crate) fn command(&self, python: &Path, limits: &crate::limits::Limits) -> Result<Command, String> {
        let scratch = &self.scratch;
        if cfg!(windows) {
            let l = self
                .launcher
                .as_ref()
                .ok_or("the worker's sandbox has no launcher (ADR-0030)")?;
            std::fs::create_dir_all(scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
            let mut c = Command::new(&l.program);
            c.args(&l.args).arg(format!("{MEMORY_ARG}{}", limits.memory)).arg(python);
            return Ok(c);
        }
        available()?;
        std::fs::create_dir_all(scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
        #[cfg(target_os = "linux")]
        {
            let mut c = Command::new(python);
            linux::confine(&mut c, python, &linux::Policy::worker(&self.read, scratch, python))?;
            Ok(c)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let exec = program().ok_or("no sandbox-exec")?;
            let mut c = Command::new(exec);
            c.arg("-p").arg(self.profile()).arg(python);
            Ok(c)
        }
    }
}

/// What a confined tool may touch: a Rust cell's compiler (ADR-0037). Unlike the worker's
/// [`Sandbox`], it may have several writable directories and runs programs from its own trees.
/// Every program it starts is held to the same rules, with an empty environment except what
/// [`Rules::command`] is given.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rules {
    /// Trees it may read (and list).
    pub read: Vec<PathBuf>,
    /// Trees whose programs it may run; also readable.
    pub exec: Vec<PathBuf>,
    /// Directories it may write; also readable. Created before the start.
    pub write: Vec<PathBuf>,
}

/// `p` resolved as the sandbox sees it (`/var` is `/private/var`).
fn real(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn sbpl_string(p: &Path) -> String {
    format!("\"{}\"", p.display().to_string().replace('\\', "\\\\").replace('"', "\\\""))
}

impl Rules {
    /// The SBPL profile (macOS): deny by default; reads, writes and programs as listed; file
    /// metadata only of those trees and their ancestors (a path elsewhere shows no size or dates;
    /// whether it exists still shows, as EPERM rather than ENOENT); no network, no other processes' signals.
    pub fn profile(&self) -> String {
        // Both the paths as given and as resolved: looking up `/var/…` reads the `/var` link.
        let all: Vec<PathBuf> = self.read.iter().chain(&self.exec).chain(&self.write).flat_map(|p| [p.clone(), real(p)]).collect();
        let mut ancestors: Vec<PathBuf> = Vec::new();
        for p in &all {
            for a in p.ancestors().skip(1) {
                if a != Path::new("/") && !ancestors.iter().any(|x| x == a) {
                    ancestors.push(a.to_path_buf());
                }
            }
        }
        let subpaths = |ps: &[PathBuf]| ps.iter().map(|p| format!("(subpath {})", sbpl_string(&real(p)))).collect::<Vec<_>>().join(" ");
        let literals = ancestors.iter().map(|p| format!("(literal {})", sbpl_string(p))).collect::<Vec<_>>().join(" ");
        let exec = if self.exec.is_empty() { "(literal \"/nonexistent\")".to_owned() } else { subpaths(&self.exec) };
        let write = subpaths(&self.write);
        let read = subpaths(&[self.read.clone(), self.exec.clone(), self.write.clone()].concat());
        format!(
            r#"(version 1)
(deny default)
(allow process-exec* {exec})
(allow process-fork)
(allow signal (target self))
(allow sysctl-read)
(allow file-read-metadata (literal "/") {literals})
(allow file-read*
  (literal "/") {read}
  (subpath "/System") (subpath "/usr/lib") (subpath "/usr/share")
  (subpath "/private/var/db/timezone") (literal "/private/etc/localtime")
  (literal "/dev/null") (literal "/dev/random") (literal "/dev/urandom"))
(allow file-write* {write} (literal "/dev/null"))
(allow file-ioctl (literal "/dev/null"))
"#
        )
    }

    /// `program` confined to these rules, with an empty environment except `env` (on macOS
    /// also `PATH`; on Windows only `windows::BUILD_ENVIRONMENT`'s names: `SystemRoot`,
    /// `windir`, `SystemDrive`, `PATH` and the temporary folder). The writable directories are created first. `launcher` starts
    /// it on Windows (`cruncha-app --build-sandbox`, or a test's `cruncha-build-sandbox`); unused
    /// elsewhere. A sandbox that can't be set up is an error, never an unconfined start.
    pub fn command(&self, program: &Path, launcher: Option<&Launcher>, env: &[(&str, &std::ffi::OsStr)]) -> Result<Command, String> {
        for w in &self.write {
            std::fs::create_dir_all(w).map_err(|e| format!("{}: {e}", w.display()))?;
        }
        #[cfg(target_os = "macos")]
        {
            let _ = launcher;
            let exec = program_at("/usr/bin/sandbox-exec").ok_or("this Mac has no /usr/bin/sandbox-exec, so the build can't be sandboxed")?;
            let mut c = Command::new(exec);
            c.arg("-p").arg(self.profile()).arg(program);
            c.env_clear();
            c.env("PATH", "/usr/bin:/bin");
            for (k, v) in env {
                c.env(k, v);
            }
            Ok(c)
        }
        #[cfg(windows)]
        {
            let l = launcher.ok_or("the build sandbox has no launcher (ADR-0037)")?;
            windows::prepare_build(self)?;
            let mut c = Command::new(&l.program);
            c.args(&l.args).arg(program);
            // The launcher keeps this process's environment (it needs the profile variables to
            // start an AppContainer process) and gives the program only
            // `windows::BUILD_ENVIRONMENT`, with the values set here.
            if let Some(root) = std::env::var_os("SystemRoot") {
                c.env("PATH", Path::new(&root).join("System32"));
            }
            for (k, v) in env {
                c.env(k, v);
            }
            Ok(c)
        }
        #[cfg(target_os = "linux")]
        {
            // ADR-0040: Landlock for the trees above, seccomp for the network and other
            // processes, applied in the child; it may start the toolchain's own programs.
            let _ = launcher;
            let mut c = Command::new(program);
            let policy = linux::Policy { read: self.read.clone(), exec: self.exec.clone(), write: self.write.clone(), processes: true };
            linux::confine(&mut c, program, &policy)?;
            c.env_clear();
            c.env("PATH", "/usr/bin:/bin");
            for (k, v) in env {
                c.env(k, v);
            }
            Ok(c)
        }
        #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
        {
            let _ = (program, launcher, env);
            Err("there is no build sandbox on this platform (ADR-0037)".into())
        }
    }
}

#[cfg(target_os = "macos")]
fn program_at(p: &'static str) -> Option<&'static Path> {
    let p = Path::new(p);
    p.exists().then_some(p)
}

/// The base interpreter's directory when `python` is a virtual environment's (`home` in the
/// `pyvenv.cfg` beside its `bin` or `Scripts` directory). On Windows the venv's `python.exe`
/// is a redirector that starts that interpreter as a child process.
pub fn venv_home(python: &Path) -> Option<PathBuf> {
    let cfg = std::fs::read_to_string(python.parent()?.parent()?.join("pyvenv.cfg")).ok()?;
    cfg.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "home").then(|| PathBuf::from(v.trim()))
    })
}

/// Append one argument to a Windows command line, quoted the way the C runtime (and so
/// Python) parses it back: backslashes are literal except before a quote.
pub fn push_arg(line: &mut Vec<u16>, arg: &[u16]) {
    let (quote, backslash, space, tab) = (b'"' as u16, b'\\' as u16, b' ' as u16, b'\t' as u16);
    if !line.is_empty() {
        line.push(space);
    }
    if !arg.is_empty() && !arg.iter().any(|&c| c == space || c == tab || c == quote) {
        line.extend_from_slice(arg);
        return;
    }
    line.push(quote);
    let mut run = 0;
    for &c in arg {
        if c == backslash {
            run += 1;
        } else {
            if c == quote {
                line.extend(std::iter::repeat_n(backslash, run + 1));
            }
            run = 0;
        }
        line.push(c);
    }
    line.extend(std::iter::repeat_n(backslash, run));
    line.push(quote);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(args: &[&str]) -> String {
        let mut l = Vec::new();
        for a in args {
            push_arg(&mut l, &a.encode_utf16().collect::<Vec<_>>());
        }
        String::from_utf16(&l).unwrap()
    }

    #[test]
    fn windows_arguments_are_quoted_as_the_c_runtime_reads_them() {
        assert_eq!(line(&["C:\\py\\python.exe", "-I"]), "C:\\py\\python.exe -I");
        assert_eq!(line(&["", "a b", "tab\there"]), "\"\" \"a b\" \"tab\there\"");
        assert_eq!(line(&["say \"hi\""]), "\"say \\\"hi\\\"\"");
        // Trailing backslashes are doubled before the closing quote, not elsewhere.
        assert_eq!(line(&["C:\\My Dir\\"]), "\"C:\\My Dir\\\\\"");
        assert_eq!(line(&["a\\\\\"b c"]), "\"a\\\\\\\\\\\"b c\"");
    }

    #[test]
    fn rules_profile_lists_reads_writes_programs_and_only_ancestors_metadata() {
        let r = Rules { read: vec!["/opt/a/r".into()], exec: vec!["/opt/a/x".into()], write: vec!["/opt/b/w".into()] };
        let p = r.profile();
        assert!(p.contains("(deny default)"));
        assert!(p.contains("(allow process-exec* (subpath \"/opt/a/x\"))"), "{p}");
        assert!(p.contains("(allow file-write* (subpath \"/opt/b/w\")"), "{p}");
        assert!(p.contains("(subpath \"/opt/a/r\") (subpath \"/opt/a/x\") (subpath \"/opt/b/w\")"), "{p}");
        // Metadata: the ancestors as literals, never a blanket allow.
        assert!(p.contains("(allow file-read-metadata (literal \"/\") (literal \"/opt/a\") (literal \"/opt\") (literal \"/opt/b\"))"), "{p}");
        assert!(!p.contains("(allow file-read-metadata)"), "{p}");
        assert!(!p.contains("network"), "{p}");
    }

    /// A confined program reads only its trees, writes only its directories, and sees no
    /// environment but what it is given (ADR-0037, ADR-0040).
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[tokio::test]
    async fn a_confined_program_sees_only_its_trees_and_environment() {
        let d = tempfile::tempdir().unwrap();
        let (ok, secret, out) = (d.path().join("ok"), d.path().join("secret"), d.path().join("out"));
        std::fs::create_dir_all(&ok).unwrap();
        std::fs::create_dir_all(&secret).unwrap();
        std::fs::write(ok.join("f"), "allowed").unwrap();
        std::fs::write(secret.join("f"), "not allowed").unwrap();
        let rules = Rules { read: vec![ok.clone()], exec: vec!["/bin".into(), "/usr/bin".into()], write: vec![out.clone()] };
        let run = |program: &str, args: Vec<String>| {
            let mut c = rules.command(Path::new(program), None, &[("CRUNCHA_GIVEN", std::ffi::OsStr::new("yes"))]).unwrap();
            c.args(args);
            c
        };
        let o = run("/bin/cat", vec![ok.join("f").display().to_string()]).output().await.unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout), "allowed", "{o:?}");
        let o = run("/bin/cat", vec![secret.join("f").display().to_string()]).output().await.unwrap();
        assert!(!o.status.success() && o.stdout.is_empty(), "{o:?}");
        let o = run("/bin/ls", vec![d.path().display().to_string()]).output().await.unwrap();
        assert!(!o.status.success() && o.stdout.is_empty(), "the parent can't be listed: {o:?}");
        let o = run("/bin/sh", vec!["-c".into(), format!("echo hi > {}/x && echo hi > {}/y", out.display(), ok.display())]).output().await.unwrap();
        assert!(out.join("x").is_file() && !ok.join("y").exists(), "{o:?}");
        // SAFETY: the test sets a variable of its own before starting the child.
        unsafe { std::env::set_var("CRUNCHA_SECRET_FOR_TEST", "sk-not-a-key") };
        let o = run("/usr/bin/env", vec![]).output().await.unwrap();
        let env = String::from_utf8_lossy(&o.stdout);
        assert!(env.contains("CRUNCHA_GIVEN=yes") && !env.contains("sk-not-a-key") && !env.contains("HOME="), "{env}");
        let o = run("/usr/bin/curl", vec!["-sS".into(), "--max-time".into(), "5".into(), "http://1.1.1.1/".into()]).output().await.unwrap();
        assert!(!o.status.success(), "no network: {o:?}");
    }

    /// A confined program may start programs from its trees (a build's rustc starts the
    /// linker), and nothing else (ADR-0037, ADR-0040).
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[tokio::test]
    async fn a_confined_program_starts_programs_from_its_trees_only() {
        let d = tempfile::tempdir().unwrap();
        let (tools, other) = (d.path().join("tools"), d.path().join("other"));
        for dir in [&tools, &other] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("say"), "#!/bin/sh\necho \"$@\"\n").unwrap();
            std::fs::set_permissions(dir.join("say"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        }
        let rules = Rules { read: vec![], exec: vec!["/bin".into(), "/usr/bin".into(), tools.clone()], write: vec![d.path().join("out")] };
        let script = format!("{}/say from-tools; {}/say from-other; echo done", tools.display(), other.display());
        let mut c = rules.command(Path::new("/bin/sh"), None, &[]).unwrap();
        let o = c.args(["-c", &script]).output().await.unwrap();
        let out = String::from_utf8_lossy(&o.stdout);
        println!("{out}{}", String::from_utf8_lossy(&o.stderr));
        assert!(out.contains("from-tools") && out.contains("done"), "{o:?}");
        assert!(!out.contains("from-other"), "{o:?}");
    }

    #[test]
    fn a_venvs_base_interpreter_is_found_from_pyvenv_cfg() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("Scripts")).unwrap();
        let py = d.path().join("Scripts").join("python.exe");
        assert_eq!(venv_home(&py), None);
        std::fs::write(d.path().join("pyvenv.cfg"), "home = C:\\uv\\cpython-3.13\nversion_info = 3.13.1\n").unwrap();
        assert_eq!(venv_home(&py), Some(PathBuf::from("C:\\uv\\cpython-3.13")));
    }
}
