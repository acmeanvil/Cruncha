// SPDX-License-Identifier: GPL-3.0-or-later
//! The Linux sandbox (ADR-0040): Landlock for files, a seccomp-bpf filter for the network, new
//! processes, other processes and the kernel's riskier calls, and `no_new_privs`. Everything
//! that allocates or can fail with a useful message (the support check, the ruleset and its
//! rules, the BPF program) is done in the app before the fork; the child, between `fork` and
//! `exec`, only makes async-signal-safe system calls ([`confine`]).
//!
//! Written against `libc` (no new dependency): three Landlock system calls and their structures,
//! and a filter of a few dozen BPF instructions.

use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tokio::process::Command;

// Landlock (include/uapi/linux/landlock.h).
const CREATE_RULESET_VERSION: u32 = 1 << 0;
const RULE_PATH_BENEATH: libc::c_int = 1;
const EXECUTE: u64 = 1 << 0;
const WRITE_FILE: u64 = 1 << 1;
const READ_FILE: u64 = 1 << 2;
const READ_DIR: u64 = 1 << 3;
const REMOVE_DIR: u64 = 1 << 4;
const REMOVE_FILE: u64 = 1 << 5;
const MAKE_CHAR: u64 = 1 << 6;
const MAKE_DIR: u64 = 1 << 7;
const MAKE_REG: u64 = 1 << 8;
const MAKE_SOCK: u64 = 1 << 9;
const MAKE_FIFO: u64 = 1 << 10;
const MAKE_BLOCK: u64 = 1 << 11;
const MAKE_SYM: u64 = 1 << 12;
const REFER: u64 = 1 << 13; // ABI 2
const TRUNCATE: u64 = 1 << 14; // ABI 3
const IOCTL_DEV: u64 = 1 << 15; // ABI 5
const NET_BIND_TCP: u64 = 1 << 0; // ABI 4
const NET_CONNECT_TCP: u64 = 1 << 1;
const SCOPE_ABSTRACT_UNIX_SOCKET: u64 = 1 << 0; // ABI 6
const SCOPE_SIGNAL: u64 = 1 << 1;
/// The rights a rule on a file (not a directory) may carry.
const FILE_RIGHTS: u64 = EXECUTE | WRITE_FILE | READ_FILE | TRUNCATE | IOCTL_DEV;
const READ: u64 = READ_FILE | READ_DIR;
const WRITE: u64 = WRITE_FILE | REMOVE_DIR | REMOVE_FILE | MAKE_DIR | MAKE_REG | MAKE_SYM | MAKE_FIFO | MAKE_SOCK | REFER | TRUNCATE;

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
    handled_access_net: u64,
    scoped: u64,
}

#[repr(C, packed)]
struct PathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

/// What this kernel supports: the Landlock ABI. Checked once; the error says what is missing
/// and how to turn it on. Nothing in the app's own process is changed by the check.
pub fn support() -> Result<u32, String> {
    static SUPPORT: OnceLock<Result<u32, String>> = OnceLock::new();
    SUPPORT.get_or_init(check).clone()
}

fn check() -> Result<u32, String> {
    const WHY: &str = "Python and Rust cells run only in a sandbox, and Linux's (Landlock and seccomp, ADR-0040) isn't available here";
    if !cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        return Err(format!("{WHY}: Cruncha's filter is written for x86_64 and aarch64 only"));
    }
    // SAFETY: the version query takes no attribute and changes nothing.
    let abi = unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, std::ptr::null::<RulesetAttr>(), 0usize, CREATE_RULESET_VERSION) };
    if abi < 1 {
        let e = std::io::Error::last_os_error();
        return Err(match e.raw_os_error() {
            Some(libc::EOPNOTSUPP) => format!(
                "{WHY}: Landlock is built into this kernel but not turned on. Add `landlock` to the kernel's `lsm=` boot parameter, keeping the modules listed in /sys/kernel/security/lsm \
                 (for example `lsm=landlock,lockdown,yama,integrity,apparmor`), and restart"
            ),
            Some(libc::ENOSYS) => format!(
                "{WHY}: this kernel has no Landlock. It needs Linux 5.13 or later built with CONFIG_SECURITY_LANDLOCK (a container's seccomp profile can also hide it)"
            ),
            _ => format!("{WHY}: Landlock: {e}"),
        });
    }
    let errno_action: u32 = libc::SECCOMP_RET_ERRNO;
    // SAFETY: asks whether an action is available; changes nothing.
    let r = unsafe { libc::syscall(libc::SYS_seccomp, libc::SECCOMP_GET_ACTION_AVAIL, 0, &errno_action as *const u32) };
    if r != 0 {
        return Err(format!(
            "{WHY}: this kernel has no seccomp filters (CONFIG_SECCOMP_FILTER): {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(abi as u32)
}

/// What a confined program may touch.
#[derive(Debug, Default, Clone)]
pub struct Policy {
    /// Trees (or files) it may read.
    pub read: Vec<PathBuf>,
    /// Trees it may read and whose programs it may run.
    pub exec: Vec<PathBuf>,
    /// Directories it may read and write (never run from).
    pub write: Vec<PathBuf>,
    /// Whether it may start processes (a build's rustc does; the worker doesn't).
    pub processes: bool,
}

/// System files every confined program reads: libraries, the loader's cache, CPU and memory
/// facts, the random devices.
const SYSTEM: [&str; 13] = [
    "/usr/lib", "/usr/lib64", "/lib", "/lib64", "/etc/ld.so.cache", "/etc/localtime", "/proc/cpuinfo", "/proc/meminfo", "/proc/stat",
    "/sys/devices/system/cpu", "/dev/zero", "/dev/random", "/dev/urandom",
];

impl Policy {
    /// The worker's (ADR-0005): its environment and interpreter readable and runnable, the
    /// worker package readable, fonts, time zones and locales (`/usr/share`), the scratch folder
    /// writable, no processes.
    pub fn worker(read: &[PathBuf], scratch: &Path, python: &Path) -> Policy {
        let mut exec = vec![read.first().cloned().unwrap_or_else(|| python.to_path_buf())];
        // The interpreter's installation, when the environment links to one elsewhere (a venv).
        if let Some(root) = std::fs::canonicalize(python).ok().and_then(|p| p.parent()?.parent().map(Path::to_path_buf)) {
            exec.push(root);
        }
        let mut r: Vec<PathBuf> = read.iter().skip(1).cloned().collect();
        r.push("/usr/share".into());
        Policy { read: r, exec, write: vec![scratch.to_path_buf()], processes: false }
    }
}

/// Opens `p` for a Landlock rule; `None` when it doesn't exist (a system path this distribution
/// lacks). Returns the descriptor and whether it is a directory.
fn open_path(p: &Path) -> Result<Option<(OwnedFd, bool)>, String> {
    let c = CString::new(p.as_os_str().as_bytes()).map_err(|_| format!("{}: a NUL in the path", p.display()))?;
    // SAFETY: a NUL-terminated path; the descriptor is owned below.
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
    if fd < 0 {
        let e = std::io::Error::last_os_error();
        return match e.raw_os_error() {
            Some(libc::ENOENT | libc::ENOTDIR) => Ok(None),
            _ => Err(format!("{}: {e}", p.display())),
        };
    }
    // SAFETY: just opened, not owned elsewhere.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: fstat on our descriptor into a zeroed struct.
    if unsafe { libc::fstat(fd.as_raw_fd(), &mut st) } != 0 {
        return Err(format!("{}: {}", p.display(), std::io::Error::last_os_error()));
    }
    Ok(Some((fd, st.st_mode & libc::S_IFMT == libc::S_IFDIR)))
}

/// The ELF interpreter (`PT_INTERP`, the dynamic loader) `program` names. The kernel opens it
/// for execution when it starts the program, so Landlock checks `EXECUTE` on it too.
pub fn elf_interpreter(program: &Path) -> Option<PathBuf> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(program).ok()?;
    let mut h = [0u8; 64];
    f.read_exact(&mut h).ok()?;
    // ELF, 64-bit, little-endian.
    if &h[..4] != b"\x7fELF" || h[4] != 2 || h[5] != 1 {
        return None;
    }
    let u16_at = |b: &[u8], o: usize| u16::from_le_bytes([b[o], b[o + 1]]) as u64;
    let u64_at = |b: &[u8], o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    let (phoff, phentsize, phnum) = (u64_at(&h, 0x20), u16_at(&h, 0x36), u16_at(&h, 0x38));
    if phentsize < 56 || phnum > 256 {
        return None;
    }
    let mut ph = vec![0u8; (phentsize * phnum) as usize];
    f.seek(SeekFrom::Start(phoff)).ok()?;
    f.read_exact(&mut ph).ok()?;
    for i in 0..phnum as usize {
        let e = &ph[i * phentsize as usize..];
        if u32::from_le_bytes(e[..4].try_into().unwrap()) == 3 {
            let (off, size) = (u64_at(e, 8), u64_at(e, 32));
            if size == 0 || size > 4096 {
                return None;
            }
            let mut s = vec![0u8; size as usize];
            f.seek(SeekFrom::Start(off)).ok()?;
            f.read_exact(&mut s).ok()?;
            let s = s.split(|&b| b == 0).next()?;
            return Some(PathBuf::from(std::ffi::OsStr::from_bytes(s)));
        }
    }
    None
}

/// The rights this ABI handles: rules may only carry these.
fn handled_fs(abi: u32) -> u64 {
    let mut fs = EXECUTE | WRITE_FILE | READ_FILE | READ_DIR | REMOVE_DIR | REMOVE_FILE | MAKE_CHAR | MAKE_DIR | MAKE_REG | MAKE_SOCK | MAKE_FIFO | MAKE_BLOCK | MAKE_SYM;
    if abi >= 2 {
        fs |= REFER;
    }
    if abi >= 3 {
        fs |= TRUNCATE;
    }
    if abi >= 5 {
        fs |= IOCTL_DEV;
    }
    fs
}

/// The Landlock ruleset for `policy` and `program`, made in this process (its descriptor is
/// inherited by the child, which only restricts itself with it).
fn ruleset(abi: u32, policy: &Policy, program: &Path) -> Result<OwnedFd, String> {
    let fs = handled_fs(abi);
    let attr = RulesetAttr {
        handled_access_fs: fs,
        handled_access_net: if abi >= 4 { NET_BIND_TCP | NET_CONNECT_TCP } else { 0 },
        scoped: if abi >= 6 { SCOPE_ABSTRACT_UNIX_SOCKET | SCOPE_SIGNAL } else { 0 },
    };
    let size = match abi {
        1..=3 => 8,
        4 | 5 => 16,
        _ => std::mem::size_of::<RulesetAttr>(),
    };
    // SAFETY: a valid attribute of the size the ABI knows.
    let fd = unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, &attr as *const RulesetAttr, size, 0u32) };
    if fd < 0 {
        return Err(format!("couldn't make the sandbox's Landlock ruleset: {}", std::io::Error::last_os_error()));
    }
    // SAFETY: a new descriptor of ours (close-on-exec, as Landlock makes it).
    let ruleset = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    let mut rules: Vec<(PathBuf, u64)> = Vec::new();
    rules.extend(SYSTEM.iter().map(|p| (PathBuf::from(p), READ)));
    rules.push(("/dev/null".into(), READ_FILE | WRITE_FILE | IOCTL_DEV));
    rules.extend(policy.read.iter().map(|p| (p.clone(), READ)));
    rules.extend(policy.exec.iter().map(|p| (p.clone(), READ | EXECUTE)));
    rules.extend(policy.write.iter().map(|p| (p.clone(), READ | WRITE)));
    // The program itself and its loader.
    let real = std::fs::canonicalize(program).unwrap_or_else(|_| program.to_path_buf());
    rules.push((real.clone(), READ_FILE | EXECUTE));
    if let Some(interp) = elf_interpreter(&real) {
        rules.push((interp, READ_FILE | EXECUTE));
    }
    for (path, access) in rules {
        let Some((fd, dir)) = open_path(&path)? else { continue };
        let allowed = access & fs & if dir { u64::MAX } else { FILE_RIGHTS };
        if allowed == 0 {
            continue;
        }
        let rule = PathBeneathAttr { allowed_access: allowed, parent_fd: fd.as_raw_fd() };
        // SAFETY: a valid rule on our ruleset.
        let r = unsafe { libc::syscall(libc::SYS_landlock_add_rule, ruleset.as_raw_fd(), RULE_PATH_BENEATH, &rule as *const PathBeneathAttr, 0u32) };
        if r != 0 {
            return Err(format!("couldn't add {} to the sandbox: {}", path.display(), std::io::Error::last_os_error()));
        }
    }
    Ok(ruleset)
}

// The seccomp filter.
const BPF_LD_W_ABS: u16 = 0x20;
const BPF_JEQ_K: u16 = 0x15;
#[cfg(target_arch = "x86_64")]
const BPF_JGE_K: u16 = 0x35;
const BPF_JSET_K: u16 = 0x45;
const BPF_RET_K: u16 = 0x06;
const RET_ALLOW: u32 = 0x7fff_0000;
const fn ret_errno(e: i32) -> u32 {
    libc::SECCOMP_RET_ERRNO | (e as u32 & 0xffff)
}
const NR: u32 = 0;
const ARCH: u32 = 4;
const fn arg_lo(i: u32) -> u32 {
    16 + 8 * i
}
#[cfg(target_arch = "x86_64")]
const AUDIT_ARCH: u32 = 0xc000_003e;
#[cfg(target_arch = "aarch64")]
const AUDIT_ARCH: u32 = 0xc000_00b7;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
const AUDIT_ARCH: u32 = 0;
const THREAD_FLAG: u32 = 0x0001_0000;
/// `CLONE_NEWNS | NEWCGROUP | NEWUTS | NEWIPC | NEWUSER | NEWPID | NEWNET` (`CLONE_NEWTIME`
/// shares its bit with `clone`'s exit signal and is only read by `clone3` and `unshare`).
const NAMESPACE_FLAGS: u32 = 0x0002_0000 | 0x0200_0000 | 0x0400_0000 | 0x0800_0000 | 0x1000_0000 | 0x2000_0000 | 0x4000_0000;
/// Placeholder for the process's own id, written in the child before the filter is installed.
const PID: u32 = 0xffff_fffe;

/// A filter under construction; `pid_slots` are the instructions whose constant is the pid.
#[derive(Default)]
pub(crate) struct Filter {
    pub(crate) code: Vec<libc::sock_filter>,
    pub(crate) pid_slots: Vec<usize>,
}

impl Filter {
    fn op(&mut self, code: u16, jt: u8, jf: u8, k: u32) {
        if k == PID {
            self.pid_slots.push(self.code.len());
        }
        self.code.push(libc::sock_filter { code, jt, jf, k });
    }
    fn load(&mut self, offset: u32) {
        self.op(BPF_LD_W_ABS, 0, 0, offset);
    }
    fn ret(&mut self, v: u32) {
        self.op(BPF_RET_K, 0, 0, v);
    }
    /// `nr` answers `ret`.
    fn deny(&mut self, nr: libc::c_long, ret: u32) {
        self.op(BPF_JEQ_K, 0, 1, nr as u32);
        self.ret(ret);
    }
    /// `nr` is allowed only when its argument `arg` is one of `ok` (else `EPERM`). The
    /// accumulator is the syscall number on entry and every path through the block returns.
    fn only(&mut self, nr: libc::c_long, arg: u32, ok: &[u32]) {
        let len = 1 + ok.len() as u8 + 2;
        self.op(BPF_JEQ_K, 0, len, nr as u32);
        self.load(arg_lo(arg));
        for (i, &v) in ok.iter().enumerate() {
            // To the ALLOW after the EPERM.
            self.op(BPF_JEQ_K, (ok.len() - i) as u8, 0, v);
        }
        self.ret(ret_errno(libc::EPERM));
        self.ret(RET_ALLOW);
    }
}

/// The filter (see ADR-0040 §1 for what each line is for).
pub(crate) fn filter(processes: bool) -> Filter {
    use libc::*;
    let mut f = Filter::default();
    let eperm = ret_errno(EPERM);
    f.load(ARCH);
    f.op(BPF_JEQ_K, 1, 0, AUDIT_ARCH);
    f.ret(eperm);
    f.load(NR);
    #[cfg(target_arch = "x86_64")]
    {
        // x32 system calls.
        f.op(BPF_JGE_K, 0, 1, 0x4000_0000);
        f.ret(eperm);
    }
    // The network, and io_uring, which can make sockets without `socket`.
    for nr in [SYS_socket, SYS_socketpair] {
        f.deny(nr, ret_errno(EACCES));
    }
    for nr in [SYS_io_uring_setup, SYS_io_uring_enter, SYS_io_uring_register, SYS_clone3] {
        f.deny(nr, ret_errno(ENOSYS));
    }
    // Other processes, namespaces, mounts and the kernel's riskier interfaces.
    #[cfg_attr(not(target_arch = "x86_64"), allow(unused_mut))]
    let mut refused = vec![
        SYS_ptrace, SYS_process_vm_readv, SYS_process_vm_writev, SYS_kexec_load, SYS_kexec_file_load, SYS_init_module, SYS_finit_module,
        SYS_delete_module, SYS_bpf, SYS_perf_event_open, SYS_userfaultfd, SYS_add_key, SYS_request_key, SYS_keyctl, SYS_unshare, SYS_setns,
        SYS_mount, SYS_umount2, SYS_pivot_root, SYS_chroot, SYS_open_by_handle_at, SYS_name_to_handle_at, SYS_acct, SYS_swapon, SYS_swapoff,
        SYS_reboot, SYS_syslog, SYS_quotactl, SYS_fanotify_init, SYS_pidfd_open, SYS_pidfd_getfd, SYS_pidfd_send_signal, SYS_tkill,
        SYS_process_madvise, SYS_kcmp, SYS_move_mount, SYS_open_tree, SYS_fsopen, SYS_fsconfig, SYS_fsmount, SYS_fspick, SYS_mount_setattr,
        SYS_truncate,
    ];
    #[cfg(target_arch = "x86_64")]
    refused.extend([SYS_iopl, SYS_ioperm, SYS_uselib]);
    if !processes {
        #[cfg(target_arch = "x86_64")]
        refused.extend([SYS_fork, SYS_vfork]);
    }
    for nr in refused {
        f.deny(nr, eperm);
    }
    // No new namespaces through `clone` either (`unshare` and `setns` are refused above, and
    // `clone3` isn't there): a build may start processes, but not in a user namespace, where
    // it would hold capabilities. The syscall number is loaded again for what follows.
    f.op(BPF_JEQ_K, 0, 4, SYS_clone as u32);
    f.load(arg_lo(0));
    f.op(BPF_JSET_K, 0, 1, NAMESPACE_FLAGS);
    f.ret(eperm);
    f.load(NR);
    if !processes {
        // Threads only.
        f.op(BPF_JEQ_K, 0, 4, SYS_clone as u32);
        f.load(arg_lo(0));
        f.op(BPF_JSET_K, 1, 0, THREAD_FLAG);
        f.ret(eperm);
        f.ret(RET_ALLOW);
    }
    // Signals only to itself.
    for nr in [SYS_kill, SYS_tgkill, SYS_rt_sigqueueinfo, SYS_rt_tgsigqueueinfo] {
        f.only(nr, 0, &[PID]);
    }
    // Limits, scheduling and memory placement only of itself (0 is the caller).
    for nr in [SYS_prlimit64, SYS_sched_setaffinity, SYS_sched_setparam, SYS_sched_setscheduler, SYS_sched_setattr, SYS_migrate_pages, SYS_move_pages] {
        f.only(nr, 0, &[0, PID]);
    }
    // setpriority(PRIO_PROCESS, 0 or itself, …) only.
    f.op(BPF_JEQ_K, 0, 7, SYS_setpriority as u32);
    f.load(arg_lo(0));
    f.op(BPF_JEQ_K, 0, 3, 0); // PRIO_PROCESS
    f.load(arg_lo(1));
    f.op(BPF_JEQ_K, 2, 0, 0);
    f.op(BPF_JEQ_K, 1, 0, PID);
    f.ret(eperm);
    f.ret(RET_ALLOW);
    f.ret(RET_ALLOW);
    f
}

/// Confine the program `cmd` starts to `policy`: the ruleset and filter are made here; the
/// child applies them between `fork` and `exec` (and marks every descriptor above stderr
/// close-on-exec). A failure in the child fails the spawn with its error; the program never
/// starts unconfined.
pub fn confine(cmd: &mut Command, program: &Path, policy: &Policy) -> Result<(), String> {
    let abi = support()?;
    let ruleset = ruleset(abi, policy, program)?;
    let Filter { mut code, pid_slots } = filter(policy.processes);
    if code.len() > u16::MAX as usize {
        return Err("the sandbox's filter is too long".into());
    }
    let hook = move || -> std::io::Result<()> {
        let fail = || Err(std::io::Error::last_os_error());
        // Only system calls from here: no allocation (this runs between fork and exec).
        // SAFETY: each call is async-signal-safe and takes valid arguments; `code` is this
        // child's own copy of the filter.
        unsafe {
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                return fail();
            }
            if libc::syscall(libc::SYS_landlock_restrict_self, ruleset.as_raw_fd(), 0u32) != 0 {
                return fail();
            }
            let pid = libc::getpid() as u32;
            for &i in &pid_slots {
                code[i].k = pid;
            }
            let prog = libc::sock_fprog { len: code.len() as u16, filter: code.as_mut_ptr() };
            if libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &prog as *const libc::sock_fprog) != 0 {
                return fail();
            }
            if libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, libc::CLOSE_RANGE_CLOEXEC) != 0 {
                return fail();
            }
        }
        Ok(())
    };
    // SAFETY: the hook only makes async-signal-safe system calls (see above).
    unsafe {
        cmd.pre_exec(hook);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every jump lands inside the program and every path ends in a return.
    #[test]
    fn the_filter_is_well_formed() {
        for processes in [false, true] {
            let f = filter(processes);
            let n = f.code.len();
            for (i, ins) in f.code.iter().enumerate() {
                if ins.code & 0x07 == 0x05 {
                    assert!(i + 1 + (ins.jt.max(ins.jf) as usize) < n, "jump out of the program at {i}");
                }
            }
            assert_eq!(f.code.last().unwrap().code, BPF_RET_K);
            assert!(!f.pid_slots.is_empty());
            assert!(f.pid_slots.iter().all(|&i| f.code[i].k == PID));
        }
    }

    /// What the filter answers for a system call, by running its instructions (the pid
    /// placeholder stands for this process, as it does before the child fills it in).
    fn answer(processes: bool, nr: libc::c_long, args: [u32; 2]) -> u32 {
        let f = filter(processes);
        let word = |offset: u32| match offset {
            NR => nr as u32,
            ARCH => AUDIT_ARCH,
            o if o == arg_lo(0) => args[0],
            o if o == arg_lo(1) => args[1],
            o => panic!("the filter reads offset {o}"),
        };
        let (mut a, mut pc) = (0u32, 0usize);
        loop {
            let ins = &f.code[pc];
            pc += 1;
            let jump = |yes: bool| if yes { ins.jt as usize } else { ins.jf as usize };
            match ins.code {
                BPF_LD_W_ABS => a = word(ins.k),
                BPF_JEQ_K => pc += jump(a == ins.k),
                BPF_JSET_K => pc += jump(a & ins.k != 0),
                0x35 => pc += jump(a >= ins.k),
                BPF_RET_K => return ins.k,
                c => panic!("instruction {c:#x}"),
            }
        }
    }

    #[test]
    fn the_filter_answers_as_adr_0040_says() {
        use libc::*;
        let eperm = ret_errno(EPERM);
        const SIGCHLD_ONLY: u32 = 17;
        const THREAD: u32 = 0x003d_0f00; // what pthread_create passes
        const NEWUSER: u32 = 0x1000_0000;
        for processes in [false, true] {
            assert_eq!(answer(processes, SYS_read, [0, 0]), RET_ALLOW);
            assert_eq!(answer(processes, SYS_socket, [2, 1]), ret_errno(EACCES));
            assert_eq!(answer(processes, SYS_socketpair, [1, 1]), ret_errno(EACCES));
            assert_eq!(answer(processes, SYS_clone3, [0, 0]), ret_errno(ENOSYS));
            assert_eq!(answer(processes, SYS_io_uring_setup, [0, 0]), ret_errno(ENOSYS));
            assert_eq!(answer(processes, SYS_ptrace, [0, 0]), eperm);
            assert_eq!(answer(processes, SYS_unshare, [NEWUSER, 0]), eperm);
            assert_eq!(answer(processes, SYS_clone, [THREAD, 0]), RET_ALLOW);
            // A new namespace, with or without a thread.
            assert_eq!(answer(processes, SYS_clone, [NEWUSER | SIGCHLD_ONLY, 0]), eperm);
            assert_eq!(answer(processes, SYS_clone, [NEWUSER | THREAD, 0]), eperm);
            assert_eq!(answer(processes, SYS_clone, [0x4000_0000 | SIGCHLD_ONLY, 0]), eperm);
            // Signals, limits and priority: itself only.
            assert_eq!(answer(processes, SYS_kill, [PID, 9]), RET_ALLOW);
            assert_eq!(answer(processes, SYS_kill, [1, 9]), eperm);
            assert_eq!(answer(processes, SYS_kill, [0, 9]), eperm);
            assert_eq!(answer(processes, SYS_kill, [u32::MAX, 9]), eperm);
            assert_eq!(answer(processes, SYS_prlimit64, [0, 0]), RET_ALLOW);
            assert_eq!(answer(processes, SYS_prlimit64, [1, 0]), eperm);
            assert_eq!(answer(processes, SYS_setpriority, [0, 0]), RET_ALLOW);
            assert_eq!(answer(processes, SYS_setpriority, [0, PID]), RET_ALLOW);
            assert_eq!(answer(processes, SYS_setpriority, [0, 1]), eperm);
            assert_eq!(answer(processes, SYS_setpriority, [1, 0]), eperm);
        }
        // A new process: a build's only.
        assert_eq!(answer(false, SYS_clone, [SIGCHLD_ONLY, 0]), eperm);
        assert_eq!(answer(true, SYS_clone, [SIGCHLD_ONLY, 0]), RET_ALLOW);
    }

    #[test]
    fn rights_follow_the_abi() {
        assert_eq!(handled_fs(1) & (REFER | TRUNCATE | IOCTL_DEV), 0);
        assert_eq!(handled_fs(3) & (REFER | TRUNCATE), REFER | TRUNCATE);
        assert_ne!(handled_fs(5) & IOCTL_DEV, 0);
    }

    #[test]
    fn the_loader_is_read_from_the_program() {
        let interp = elf_interpreter(Path::new("/bin/sh")).expect("a dynamically linked /bin/sh");
        assert!(interp.to_string_lossy().contains("ld-"), "{}", interp.display());
    }
}
