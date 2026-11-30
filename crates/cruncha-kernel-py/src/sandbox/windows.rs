// SPDX-License-Identifier: GPL-3.0-or-later
//! The worker's sandbox on Windows (ADR-0030 §3): an AppContainer with no capabilities inside
//! a Job Object.
//!
//! - **AppContainer** `io.github.acmeanvil.cruncha.worker`: no network (no `internetClient`
//!   or loopback), and no files except those readable by every app package (system
//!   libraries, fonts) and those [`prepare`] grants to its SID: the readable trees
//!   (environment, base interpreter, worker package: read and execute) and the scratch
//!   directory (full access). Grants are inheritable and set once per tree.
//! - **Job Object**: an active-process limit (one, or two when the interpreter is a venv's
//!   redirector, which starts the real interpreter as its child), so the worker can't start
//!   programs; kill-on-close, so the worker dies with the launcher; no clipboard, desktop or
//!   other processes' window handles; no error dialogs.
//!
//! [`launch`] is the launcher's `main`: it runs `<python> <args…>` that way with its own
//! stdin, stdout and stderr (and nothing else) inherited, waits, and exits with its code.
//! Killing the launcher closes the job, which kills the worker.
//!
//! A Rust cell's build (ADR-0037) runs the same way in its own AppContainer,
//! [`BUILD_CONTAINER`], with the grants [`prepare_build`] gives from a [`super::Rules`] and
//! [`launch_build`] as the launcher's `main` (at most [`BUILD_PROCESSES`] processes).

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, HANDLE, HANDLE_FLAG_INHERIT, HLOCAL, INVALID_HANDLE_VALUE, LocalFree,
    SetHandleInformation,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSidToSidW, EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, NO_MULTIPLE_TRUSTEE,
    SE_FILE_OBJECT, SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_WELL_KNOWN_GROUP,
    TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, EqualSid, FreeSid, GetAce,
    InitializeSecurityDescriptor, NO_INHERITANCE, PSECURITY_DESCRIPTOR, PSID, SECURITY_CAPABILITIES, SECURITY_DESCRIPTOR,
    SUB_CONTAINERS_AND_OBJECTS_INHERIT, SetFileSecurityW, SetSecurityDescriptorDacl,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ALL_ACCESS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_TRAVERSE,
    SYNCHRONIZE,
};
/// `SECURITY_DESCRIPTOR_REVISION` (in `Win32_System_SystemServices`, not otherwise needed).
const SECURITY_DESCRIPTOR_REVISION: u32 = 1;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_JOB_MEMORY,
    JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_UILIMIT_DESKTOP,
    JOB_OBJECT_UILIMIT_DISPLAYSETTINGS, JOB_OBJECT_UILIMIT_EXITWINDOWS, JOB_OBJECT_UILIMIT_GLOBALATOMS,
    JOB_OBJECT_UILIMIT_HANDLES, JOB_OBJECT_UILIMIT_READCLIPBOARD, JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS,
    JOB_OBJECT_UILIMIT_WRITECLIPBOARD, JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT,
    GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION,
    ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject,
};

use super::{Sandbox, push_arg, venv_home};

/// The AppContainer's name (its profile lives in `%LOCALAPPDATA%\Packages\<name>`).
pub const CONTAINER: &str = "io.github.acmeanvil.cruncha.worker";

/// `HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS)`.
const ALREADY_EXISTS: i32 = 0x8007_00B7_u32 as i32;

/// `HRESULT_FROM_WIN32(ERROR_KEY_DELETED)`: a profile being created at the same moment.
const KEY_DELETED: i32 = 0x8007_03FA_u32 as i32;

/// `E_UNEXPECTED`: what creating a profile also answers while another process creates it.
const UNEXPECTED: i32 = 0x8000_FFFF_u32 as i32;

/// ALL APPLICATION PACKAGES: what every AppContainer may read (system files, Program Files).
const ALL_APP_PACKAGES: &str = "S-1-15-2-1";

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

fn last_error(what: &str) -> String {
    // SAFETY: reads this thread's last error code.
    format!("{what} failed (error {})", unsafe { GetLastError() })
}

/// A SID freed on drop (`FreeSid` for AppContainer SIDs, `LocalFree` for converted ones).
struct Sid {
    ptr: PSID,
    local: bool,
}

impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: the pointer came from the matching allocator and is freed once.
        unsafe {
            if self.local {
                LocalFree(self.ptr as HLOCAL);
            } else {
                FreeSid(self.ptr);
            }
        }
    }
}

/// The worker's AppContainer SID, creating its profile the first time.
fn container_sid() -> Result<Sid, String> {
    container_sid_of(CONTAINER, "Cruncha Python worker")
}

/// An AppContainer's SID by name, creating its profile (no capabilities) the first time.
fn container_sid_of(container: &str, display: &str) -> Result<Sid, String> {
    let name = wide(OsStr::new(container));
    let display = wide(OsStr::new(display));
    let mut sid: PSID = null_mut();
    // Creating the profile writes the user's registry; two at once (parallel builds, a build
    // beside the worker) can fail with ERROR_KEY_DELETED (0x800703fa) while the other
    // finishes. One at a time in this process, and a few tries for other processes.
    static CREATING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = CREATING.lock().unwrap_or_else(|e| e.into_inner());
    let mut hr = 0;
    for attempt in 0..6u64 {
        sid = null_mut();
        // SAFETY: valid NUL-terminated strings; no capabilities; the SID is returned in `sid`.
        hr = unsafe { CreateAppContainerProfile(name.as_ptr(), display.as_ptr(), display.as_ptr(), null(), 0, &mut sid) };
        if hr == ALREADY_EXISTS {
            // SAFETY: as above.
            hr = unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid) };
        }
        if hr != KEY_DELETED && hr != UNEXPECTED {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50 * (attempt + 1)));
    }
    if hr < 0 || sid.is_null() {
        return Err(format!("couldn't create the AppContainer {container} (HRESULT {hr:#010x})"));
    }
    Ok(Sid { ptr: sid, local: false })
}

fn well_known(s: &str) -> Result<Sid, String> {
    let w = wide(OsStr::new(s));
    let mut sid: PSID = null_mut();
    // SAFETY: a valid SID string; the result is LocalAlloc'd.
    if unsafe { ConvertStringSidToSidW(w.as_ptr(), &mut sid) } == 0 {
        return Err(last_error("ConvertStringSidToSidW"));
    }
    Ok(Sid { ptr: sid, local: true })
}

/// Whether `dacl` already gives one of `sids` `mask` (`inherited`: by an entry everything
/// below inherits too).
///
/// # Safety
/// `dacl` is null or a valid ACL.
unsafe fn allows(dacl: *const ACL, sids: &[&Sid], mask: u32, inherited: bool) -> bool {
    if dacl.is_null() {
        return true; // no DACL: everyone has access
    }
    // SAFETY: `dacl` is valid; `GetAce` returns pointers into it; an ACCESS_ALLOWED ACE's SID
    // starts at `SidStart`.
    unsafe {
        for i in 0..u32::from((*dacl).AceCount) {
            let mut ace: *mut core::ffi::c_void = null_mut();
            if GetAce(dacl, i, &mut ace) == 0 {
                continue;
            }
            let header = &*(ace as *const ACE_HEADER);
            if header.AceType != 0 || (inherited && u32::from(header.AceFlags) & 3 != 3) {
                continue; // not ACCESS_ALLOWED, or not inherited by files and folders
            }
            let allowed = &*(ace as *const ACCESS_ALLOWED_ACE);
            let sid = &allowed.SidStart as *const u32 as PSID;
            if allowed.Mask & mask == mask && sids.iter().any(|s| EqualSid(sid, s.ptr) != 0) {
                return true;
            }
        }
    }
    false
}

/// Give `sid` `mask` on `path` and everything below it, unless `path` already allows it to
/// one of `already`. Setting the DACL propagates the inheritable entry to existing children.
fn grant(path: &Path, sid: &Sid, already: &[&Sid], mask: u32) -> Result<(), String> {
    let w = wide(path.as_os_str());
    let mut dacl: *mut ACL = null_mut();
    let mut sd: PSECURITY_DESCRIPTOR = null_mut();
    let why = |what: &str, e: u32| format!("{what} on {}: error {e}", path.display());
    // SAFETY: `w` is NUL-terminated; outputs are valid pointers; `sd` is freed below and
    // `dacl` points into it.
    unsafe {
        let e = GetNamedSecurityInfoW(
            w.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut dacl,
            null_mut(),
            &mut sd,
        );
        if e != 0 {
            return Err(why("reading permissions", e));
        }
        if allows(dacl, already, mask, true) {
            LocalFree(sd as HLOCAL);
            return Ok(());
        }
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: mask,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
            Trustee: TRUSTEE_W {
                pMultipleTrustee: null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
                ptstrName: sid.ptr as *mut u16,
            },
        };
        let mut new: *mut ACL = null_mut();
        let e = SetEntriesInAclW(1, &entry, dacl, &mut new);
        LocalFree(sd as HLOCAL);
        if e != 0 {
            return Err(why("building permissions", e));
        }
        let e = SetNamedSecurityInfoW(w.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), new, null());
        LocalFree(new as HLOCAL);
        if e != 0 {
            return Err(why("granting the worker access", e));
        }
    }
    Ok(())
}

/// What looking a path up needs of each directory above it: listing it (Windows' long-name
/// lookup, `GetLongPathNameW`, reads each component from its parent's listing; LLVM's tools,
/// rust-lld among them, do that to their own path at start and fail with "permission denied"
/// without it), its attributes, and passing through.
const LOOKUP: u32 = FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | FILE_TRAVERSE | SYNCHRONIZE;

/// Give `sid` [`LOOKUP`] on the directory `path` itself (inherited by nothing), unless it or
/// one of `already` has it. Written with `SetFileSecurityW`, which, unlike
/// `SetNamedSecurityInfoW`, doesn't walk the tree below re-applying inheritance: these are the
/// user's profile folders.
fn grant_lookup(path: &Path, sid: &Sid, already: &[&Sid]) -> Result<(), String> {
    let w = wide(path.as_os_str());
    let mut dacl: *mut ACL = null_mut();
    let mut sd: PSECURITY_DESCRIPTOR = null_mut();
    let why = |what: &str, e: u32| format!("{what} on {}: error {e}", path.display());
    // SAFETY: as in `grant`; the new descriptor lives on the stack for the call.
    unsafe {
        let e = GetNamedSecurityInfoW(
            w.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut dacl,
            null_mut(),
            &mut sd,
        );
        if e != 0 {
            return Err(why("reading permissions", e));
        }
        if allows(dacl, already, LOOKUP, false) {
            LocalFree(sd as HLOCAL);
            return Ok(());
        }
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: LOOKUP,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: NO_INHERITANCE,
            Trustee: TRUSTEE_W {
                pMultipleTrustee: null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
                ptstrName: sid.ptr as *mut u16,
            },
        };
        let mut new: *mut ACL = null_mut();
        let e = SetEntriesInAclW(1, &entry, dacl, &mut new);
        LocalFree(sd as HLOCAL);
        if e != 0 {
            return Err(why("building permissions", e));
        }
        let mut desc: SECURITY_DESCRIPTOR = std::mem::zeroed();
        let pdesc = &mut desc as *mut SECURITY_DESCRIPTOR as PSECURITY_DESCRIPTOR;
        let ok = InitializeSecurityDescriptor(pdesc, SECURITY_DESCRIPTOR_REVISION) != 0
            && SetSecurityDescriptorDacl(pdesc, 1, new, 0) != 0
            && SetFileSecurityW(w.as_ptr(), DACL_SECURITY_INFORMATION, pdesc) != 0;
        let e = GetLastError();
        LocalFree(new as HLOCAL);
        if !ok {
            return Err(why("letting the build look its folders up", e));
        }
    }
    Ok(())
}

/// Before a sandboxed start: create the scratch directory and grant the worker's
/// AppContainer the readable trees (plus a venv's base interpreter) and the scratch
/// directory. The first grant on a large environment takes a few seconds; later ones only
/// read the top directory's permissions.
pub fn prepare(sandbox: &Sandbox, python: &Path) -> Result<(), String> {
    std::fs::create_dir_all(&sandbox.scratch).map_err(|e| format!("{}: {e}", sandbox.scratch.display()))?;
    let sid = container_sid()?;
    let everyone_app = well_known(ALL_APP_PACKAGES)?;
    let mut read: Vec<PathBuf> = sandbox.read.clone();
    read.extend(venv_home(python));
    for p in &read {
        if p.exists() {
            grant(p, &sid, &[&sid, &everyone_app], FILE_GENERIC_READ | FILE_GENERIC_EXECUTE)?;
        }
    }
    grant(&sandbox.scratch, &sid, &[&sid], FILE_ALL_ACCESS)
}

/// The launcher's `main`: `args` are the interpreter and its arguments. Returns the worker's
/// exit code, or 125 when the sandbox couldn't be set up (the reason goes to stderr).
pub fn launch(args: Vec<OsString>) -> i32 {
    match run(&args) {
        Ok(code) => code as i32,
        Err(e) => {
            eprintln!("cruncha: the Python worker's sandbox: {e}");
            125
        }
    }
}

/// The launcher's arguments: an optional `--memory=<bytes>` (the job's memory limit, ADR-0032
/// SBX-6), then the interpreter and its arguments.
pub fn split_memory(args: &[OsString]) -> Result<(Option<u64>, &[OsString]), String> {
    match args.first().and_then(|a| a.to_str()).and_then(|a| a.strip_prefix(super::MEMORY_ARG)) {
        Some(n) => Ok((Some(n.parse().map_err(|_| format!("not a memory limit: {n}"))?), &args[1..])),
        None => Ok((None, args)),
    }
}

fn run(args: &[OsString]) -> Result<u32, String> {
    let (memory, args) = split_memory(args)?;
    let python = PathBuf::from(args.first().ok_or("no interpreter given")?);
    // [`prepare`] made the profile in the process that started this launcher. Creating it
    // here too let launchers started together race in the registry: one failed with
    // E_UNEXPECTED, another started its program before the profile's folder was there.
    let sid = derived_sid(CONTAINER)?;
    // A venv's python.exe is a redirector with the real interpreter as its one child.
    let processes = if venv_home(&python).is_some() { 2 } else { 1 };
    run_in(&sid, processes, memory, args, None)
}

/// The build sandbox's AppContainer (ADR-0037): a Rust cell's compiler, apart from the worker's
/// container so neither gains the other's grants.
pub const BUILD_CONTAINER: &str = "io.github.acmeanvil.cruncha.build";

/// The most processes a cell's build has at once: rustc, the component linker and lld, with room.
pub const BUILD_PROCESSES: u32 = 8;

fn build_sid() -> Result<Sid, String> {
    container_sid_of(BUILD_CONTAINER, "Cruncha Rust cell build")
}

/// The build container's SID without touching its profile: the launcher's, after
/// [`prepare_build`] made sure the profile exists (so parallel builds don't all write the
/// registry).
fn derived_build_sid() -> Result<Sid, String> {
    derived_sid(BUILD_CONTAINER)
}

/// An AppContainer's SID from its name alone, without creating or touching its profile.
fn derived_sid(container: &str) -> Result<Sid, String> {
    let name = wide(OsStr::new(container));
    let mut sid: PSID = null_mut();
    // SAFETY: a valid NUL-terminated name; the SID is returned in `sid`.
    let hr = unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid) };
    if hr < 0 || sid.is_null() {
        return Err(format!("no AppContainer {container} (HRESULT {hr:#010x})"));
    }
    Ok(Sid { ptr: sid, local: false })
}

/// Before a confined build: grant the build's AppContainer read and execute on the readable
/// and runnable trees (inheritable, once per tree) and full access to the writable ones (each
/// created first). Grants on directories deleted after the build go with them.
pub fn prepare_build(rules: &super::Rules) -> Result<(), String> {
    let sid = build_sid()?;
    let everyone_app = well_known(ALL_APP_PACKAGES)?;
    for p in rules.read.iter().chain(&rules.exec) {
        if !p.exists() {
            return Err(format!("{} doesn't exist", p.display()));
        }
        grant(p, &sid, &[&sid, &everyone_app], FILE_GENERIC_READ | FILE_GENERIC_EXECUTE)?;
    }
    for p in &rules.write {
        std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
        grant(p, &sid, &[&sid], FILE_ALL_ACCESS)?;
    }
    // Every directory above the trees, so their paths can be looked up (names only: nothing
    // in them is readable).
    let mut seen: Vec<PathBuf> = Vec::new();
    for p in rules.read.iter().chain(&rules.exec).chain(&rules.write) {
        for a in p.ancestors().skip(1) {
            if a.as_os_str().is_empty() || seen.iter().any(|s| s == a) {
                continue;
            }
            seen.push(a.to_path_buf());
            grant_lookup(a, &sid, &[&sid, &everyone_app])?;
        }
    }
    Ok(())
}

/// The build launcher's `main` (`cruncha-app --build-sandbox`, `cruncha-build-sandbox`): `args`
/// are the program and its arguments, run in the build's AppContainer and Job Object. Returns
/// the program's exit code, or 125 when the sandbox couldn't be set up (the reason on stderr).
pub fn launch_build(args: Vec<OsString>) -> i32 {
    let r = derived_build_sid().and_then(|sid| {
        if args.is_empty() {
            return Err("no program given".to_owned());
        }
        run_in(&sid, BUILD_PROCESSES, None, &args, Some(&build_environment(std::env::vars_os())))
    });
    match r {
        Ok(code) => code as i32,
        Err(e) => {
            eprintln!("cruncha: the build sandbox: {e}");
            125
        }
    }
}

/// The variables a cell's build gets (ADR-0037), and nothing else of the launcher's:
/// - the system's own location (`SystemRoot`, `windir`, `SystemDrive`), which Windows
///   libraries need;
/// - what the app set for the build: `PATH` (the system folder) and its temporary folder;
/// - the profile variables (`USERPROFILE`, `LOCALAPPDATA`, `APPDATA`): `CreateProcessW`
///   reads them from the new process's block to place an AppContainer's own folders
///   (`…\Packages\<container>\AC`), and fails with error 203 (`ERROR_ENVVAR_NOT_FOUND`)
///   without them. They name the user's profile folder, not anything in it.
pub const BUILD_ENVIRONMENT: &[&str] =
    &["SystemRoot", "windir", "SystemDrive", "PATH", "TEMP", "TMP", "TMPDIR", "USERPROFILE", "LOCALAPPDATA", "APPDATA"];

/// The build's variables out of `vars` (names compared as Windows does, ignoring case).
pub fn build_environment(vars: impl Iterator<Item = (OsString, OsString)>) -> Vec<(OsString, OsString)> {
    let mut out: Vec<(OsString, OsString)> = vars
        .filter(|(k, _)| BUILD_ENVIRONMENT.iter().any(|n| k.to_string_lossy().eq_ignore_ascii_case(n)))
        .collect();
    // CreateProcessW wants the block sorted by name, case-insensitively.
    out.sort_by_key(|(k, _)| k.to_string_lossy().to_uppercase());
    out
}

/// A Unicode environment block: `K=V\0` each, then one more NUL (an empty block is two NULs).
pub fn environment_block(vars: &[(OsString, OsString)]) -> Vec<u16> {
    let mut b = Vec::new();
    for (k, v) in vars {
        b.extend(k.encode_wide());
        b.push(b'=' as u16);
        b.extend(v.encode_wide());
        b.push(0);
    }
    if vars.is_empty() {
        b.push(0);
    }
    b.push(0);
    b
}

/// Run `args` (program first) in the AppContainer `sid`, inside a Job Object of at most
/// `processes` active processes, with this process's standard handles; wait for its exit code.
/// `memory`: the most the job may commit, in bytes (an allocation past it fails in the
/// program). `env`: the child's whole environment, or `None` for this process's own.
fn run_in(sid: &Sid, processes: u32, memory: Option<u64>, args: &[OsString], env: Option<&[(OsString, OsString)]>) -> Result<u32, String> {
    let block = env.map(environment_block);
    let program = PathBuf::from(args.first().ok_or("no program given")?);
    let mut line = Vec::new();
    for a in args {
        push_arg(&mut line, &a.encode_wide().collect::<Vec<_>>());
    }
    line.push(0);
    let program = wide(program.as_os_str());

    // SAFETY: every pointer passed below is valid for the call; handles are closed and the
    // attribute list deleted before returning (the job's handle closes when this process
    // exits, which kills whatever is left in it).
    unsafe {
        let job = CreateJobObjectW(null(), null());
        if job.is_null() {
            return Err(last_error("CreateJobObjectW"));
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        limits.BasicLimitInformation.ActiveProcessLimit = processes;
        if let Some(m) = memory {
            limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
            limits.JobMemoryLimit = m as usize;
        }
        if SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &limits as *const _ as *const core::ffi::c_void,
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) == 0
        {
            return Err(last_error("limiting the sandbox's job"));
        }
        let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
            UIRestrictionsClass: JOB_OBJECT_UILIMIT_HANDLES
                | JOB_OBJECT_UILIMIT_READCLIPBOARD
                | JOB_OBJECT_UILIMIT_WRITECLIPBOARD
                | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
                | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
                | JOB_OBJECT_UILIMIT_GLOBALATOMS
                | JOB_OBJECT_UILIMIT_DESKTOP
                | JOB_OBJECT_UILIMIT_EXITWINDOWS,
        };
        if SetInformationJobObject(
            job,
            JobObjectBasicUIRestrictions,
            &ui as *const _ as *const core::ffi::c_void,
            size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
        ) == 0
        {
            return Err(last_error("restricting the sandbox's job"));
        }

        // The worker inherits this process's standard handles and nothing else.
        let std = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|n| GetStdHandle(n));
        let mut inherit: Vec<HANDLE> = Vec::new();
        for &h in &std {
            if !h.is_null() && h != INVALID_HANDLE_VALUE && !inherit.contains(&h) {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
                inherit.push(h);
            }
        }

        let mut size = 0usize;
        InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut size);
        let mut buf = vec![0usize; size.div_ceil(size_of::<usize>())];
        let list = buf.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
        if InitializeProcThreadAttributeList(list, 2, 0, &mut size) == 0 {
            return Err(last_error("InitializeProcThreadAttributeList"));
        }
        let caps = SECURITY_CAPABILITIES {
            AppContainerSid: sid.ptr,
            Capabilities: null_mut(),
            CapabilityCount: 0,
            Reserved: 0,
        };
        let mut ok = UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
            &caps as *const _ as *const core::ffi::c_void,
            size_of::<SECURITY_CAPABILITIES>(),
            null_mut(),
            null(),
        ) != 0;
        if ok && !inherit.is_empty() {
            ok = UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                inherit.as_ptr() as *const core::ffi::c_void,
                inherit.len() * size_of::<HANDLE>(),
                null_mut(),
                null(),
            ) != 0;
        }
        if !ok {
            let e = last_error("UpdateProcThreadAttribute");
            DeleteProcThreadAttributeList(list);
            return Err(e);
        }

        let mut si: STARTUPINFOEXW = std::mem::zeroed();
        si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        si.StartupInfo.hStdInput = std[0];
        si.StartupInfo.hStdOutput = std[1];
        si.StartupInfo.hStdError = std[2];
        si.lpAttributeList = list;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let created = CreateProcessW(
            program.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            i32::from(!inherit.is_empty()),
            EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
            block.as_ref().map_or(null(), |b| b.as_ptr() as *const core::ffi::c_void),
            null(),
            &si.StartupInfo,
            &mut pi,
        ) != 0;
        let e = last_error("starting the sandboxed program");
        DeleteProcThreadAttributeList(list);
        if !created {
            return Err(e);
        }
        // In the job before its first instruction runs.
        if AssignProcessToJobObject(job, pi.hProcess) == 0 {
            let e = last_error("putting the sandboxed program in its job");
            TerminateProcess(pi.hProcess, 1);
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            return Err(e);
        }
        ResumeThread(pi.hThread);
        CloseHandle(pi.hThread);
        WaitForSingleObject(pi.hProcess, INFINITE);
        let mut code = 1u32;
        GetExitCodeProcess(pi.hProcess, &mut code);
        CloseHandle(pi.hProcess);
        Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launcher_reads_its_memory_limit_first() {
        let args: Vec<OsString> = ["--memory=1048576", "C:\\py\\python.exe", "-I"].map(OsString::from).to_vec();
        let (m, rest) = split_memory(&args).unwrap();
        assert_eq!((m, rest.len()), (Some(1 << 20), 2));
        let plain: Vec<OsString> = ["C:\\py\\python.exe"].map(OsString::from).to_vec();
        assert_eq!(split_memory(&plain).unwrap(), (None, &plain[..]));
        assert!(split_memory(&["--memory=lots".into()]).is_err());
    }

    #[test]
    fn a_build_gets_only_its_variables_in_a_valid_block() {
        let vars = [
            ("Path", "C:\\Windows\\System32"),
            ("ANTHROPIC_API_KEY", "sk-x"),
            ("SystemRoot", "C:\\Windows"),
            ("HOMEPATH", "\\Users\\me"),
            ("TEMP", "C:\\t"),
        ]
        .map(|(k, v)| (OsString::from(k), OsString::from(v)));
        let env = build_environment(vars.into_iter());
        let names: Vec<String> = env.iter().map(|(k, _)| k.to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["Path", "SystemRoot", "TEMP"]);
        let block = environment_block(&env);
        assert_eq!(String::from_utf16(&block).unwrap(), "Path=C:\\Windows\\System32\0SystemRoot=C:\\Windows\0TEMP=C:\\t\0\0");
        assert_eq!(environment_block(&[]), [0, 0], "an empty block is two NULs");
    }
}
