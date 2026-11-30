// SPDX-License-Identifier: GPL-3.0-or-later

//! The connection file for agents outside Cruncha (ADR-0009). While "Allow agents on this
//! computer" is on, the app writes the MCP server's URL and token to
//! `<app data>/agents/server.json`, readable only by this user (0600), so a client on this
//! computer (looking_glass, a script) can connect without copy and paste. Turning sharing off,
//! or quitting, removes it. After a crash a stale file can remain: its server is gone, so a
//! client that can't connect (or gets 401) should ignore it; `pid` helps it tell.
//!
//! looking_glass reads this file (format 1, transport "http"; it uses `name`, `url` and
//! `headers`). Changing the path, the app identifier or `FORMAT` breaks it: bump `FORMAT`
//! and change looking_glass in step.
//!
//! ```json
//! { "format": 1, "name": "cruncha", "transport": "http", "url": "http://127.0.0.1:PORT/mcp",
//!   "token": "…", "headers": { "Authorization": "Bearer …" }, "pid": 1234, "startedAt": "…" }
//! ```

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub format: u32,
    pub name: String,
    pub transport: String,
    pub url: String,
    pub token: String,
    pub headers: std::collections::BTreeMap<String, String>,
    pub pid: u32,
    pub started_at: String,
}

impl Connection {
    pub fn new(url: &str, token: &str, started_at: String) -> Self {
        Connection {
            format: FORMAT,
            name: "cruncha".into(),
            transport: "http".into(),
            url: url.into(),
            token: token.into(),
            headers: [("Authorization".to_string(), format!("Bearer {token}"))].into(),
            pid: std::process::id(),
            started_at,
        }
    }
}

/// `<app data>/agents/server.json`
pub fn path(app_data: &Path) -> PathBuf {
    app_data.join("agents").join("server.json")
}

/// Write the file atomically (a 0600 temporary file renamed over it).
pub fn write(file: &Path, c: &Connection) -> std::io::Result<()> {
    let dir = file.parent().ok_or_else(|| std::io::Error::other("no parent directory"))?;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".server.{}.json", std::process::id()));
    // A file of that name left over (an earlier process with this pid, or another program)
    // would keep its own mode through a truncate (ADR-0032 AGENT-10): the token goes only
    // into a file this call creates.
    match std::fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let written = (|| {
        let mut f = opts.open(&tmp)?;
        // The mode given at creation is narrowed by the umask only; set it outright.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        // Windows (ADR-0030 item 6, ADR-0032 PLAT-4): owner-only before the token is written.
        #[cfg(windows)]
        owner_only(&tmp)?;
        f.write_all(serde_json::to_string_pretty(c).map_err(std::io::Error::other)?.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, file)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// Give `path` a protected DACL that allows only its owner (and SYSTEM): the Windows form of
/// 0600. `%APPDATA%` is per-user already; this doesn't rely on that. A rename keeps it.
///
/// Not built or run on this machine (macOS); written against windows-sys 0.61's signatures.
#[cfg(windows)]
fn owner_only(path: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{HLOCAL, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    };
    // Protected (nothing inherited): full access for the owner (OW) and SYSTEM (SY) only.
    let sddl: Vec<u16> = "D:P(A;;FA;;;OW)(A;;FA;;;SY)\0".encode_utf16().collect();
    let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut sd: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: NUL-terminated strings; `sd` is LocalAlloc'd by the call and freed below; `dacl`
    // points into it and isn't used after.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, null_mut()) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let (mut present, mut defaulted) = (0, 0);
        let mut dacl: *mut ACL = null_mut();
        let result = if GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted) == 0 || present == 0 {
            Err(std::io::Error::other("owner-only permissions: no DACL in the descriptor"))
        } else {
            match SetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                dacl,
                null(),
            ) {
                0 => Ok(()),
                e => Err(std::io::Error::from_raw_os_error(e as i32)),
            }
        };
        LocalFree(sd as HLOCAL);
        result
    }
}

/// Remove the file if it is still this server's (another Cruncha may have replaced it).
pub fn remove(file: &Path, token: &str) {
    let ours = std::fs::read_to_string(file)
        .ok()
        .and_then(|s| serde_json::from_str::<Connection>(&s).ok())
        .is_some_and(|c| c.token == token);
    if ours {
        let _ = std::fs::remove_file(file);
    }
}

/// Remove a file a crashed Cruncha left behind: its process is gone (or isn't this one and
/// no longer runs). Returns whether it removed one.
pub fn clean_stale(file: &Path) -> bool {
    let Some(c) = std::fs::read_to_string(file).ok().and_then(|s| serde_json::from_str::<Connection>(&s).ok()) else {
        return false;
    };
    if c.pid == std::process::id() || alive(c.pid) {
        return false;
    }
    std::fs::remove_file(file).is_ok()
}

/// Whether a process with this id runs (signal 0 checks without sending one).
#[cfg(unix)]
fn alive(pid: u32) -> bool {
    std::process::Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Whether a process with this id runs (it opens, and hasn't exited).
#[cfg(windows)]
fn alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: the handle is checked and closed; a stale pid fails to open.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code) != 0;
        CloseHandle(h);
        ok && code == STILL_ACTIVE as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_private_and_removed_only_by_its_server() {
        let dir = tempfile::tempdir().unwrap();
        let file = path(dir.path());
        let c = Connection::new("http://127.0.0.1:4242/mcp", "secret", "2026-11-22T00:00:00Z".into());
        write(&file, &c).unwrap();
        let back: Connection = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(back, c);
        assert_eq!(back.headers["Authorization"], "Bearer secret");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // Another server's token leaves it; this one's removes it.
        remove(&file, "other");
        assert!(file.exists());
        remove(&file, "secret");
        assert!(!file.exists());
        // No temporary files left behind.
        assert_eq!(std::fs::read_dir(file.parent().unwrap()).unwrap().count(), 0);
    }

    /// ADR-0032 AGENT-10: a leftover temporary file with a wider mode doesn't carry the token.
    #[cfg(unix)]
    #[test]
    fn a_leftover_temporary_file_keeps_no_mode_of_its_own() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = path(dir.path());
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let tmp = file.parent().unwrap().join(format!(".server.{}.json", std::process::id()));
        std::fs::write(&tmp, "old").unwrap();
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).unwrap();
        // Another program's hard link to it would see the token if the file were reused.
        let watcher = dir.path().join("watcher");
        std::fs::hard_link(&tmp, &watcher).unwrap();
        write(&file, &Connection::new("http://127.0.0.1:4242/mcp", "secret", "2026-11-29T00:00:00Z".into())).unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_to_string(&watcher).unwrap(), "old", "the token went into the old file");
    }

    #[test]
    fn a_crashed_servers_file_is_cleaned_and_a_live_one_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = path(dir.path());
        let mut c = Connection::new("http://127.0.0.1:4242/mcp", "secret", "2026-11-26T00:00:00Z".into());
        write(&file, &c).unwrap();
        assert!(!clean_stale(&file), "this process's own file stays");
        // Another live process.
        let mut other = if cfg!(windows) {
            std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn()
        } else {
            std::process::Command::new("sleep").arg("30").spawn()
        }
        .unwrap();
        c.pid = other.id();
        write(&file, &c).unwrap();
        let kept = !clean_stale(&file) && file.exists();
        let _ = other.kill();
        let _ = other.wait();
        assert!(kept, "a live process's file stays");
        c.pid = 999_999; // no such process
        write(&file, &c).unwrap();
        assert!(clean_stale(&file) && !file.exists());
    }
}
