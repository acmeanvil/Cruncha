# ADR-0040: The Linux sandbox: Landlock and a seccomp filter, applied between fork and exec; a kernel without them is an error, never an unconfined run

**Status:** Accepted (2026-11-30, by the owner, as written)
**Date:** 2026-11-30
**Deciders:** acmeanvil

## Context

On macOS the Python worker runs under `sandbox-exec` (ADR-0005), and so does a Rust cell's `rustc` (ADR-0037). On Windows both run in an AppContainer inside a Job Object (ADR-0030, ADR-0037). On Linux neither is confined today:

- the worker started **unconfined** (`sandbox::program()` was `None`, so `Sandbox::command` returned no wrapper), and the page said "Python cells run with your permissions" (PLAT-1 in [`0032/b5-platforms-scale.md`](0032/b5-platforms-scale.md));
- a Rust cell's build failed with "Rust cells can't be built on Linux yet: there is no build sandbox here (ADR-0040)".

The owner's decisions (ADR-0032, 2026-11-29) settle what is acceptable:

- every Python and Rust sandbox finding is solved, on every platform;
- not running Python or Rust cells on a platform is not a solution;
- a sandbox that can't be set up is an error, never an unsandboxed run.

So Linux needs confinement that holds the same rules as the other two platforms.

**The rules to match.**

| | The worker | A cell's `rustc` (and the programs it starts) |
| --- | --- | --- |
| Read | its Python environment, the worker package, system libraries, fonts and time zones | the toolchain, the prelude's artifacts, the cell's folder, system libraries |
| Write | its scratch folder | the cell's `out/` and `tmp/` |
| Run programs | none (it is the interpreter; no new processes) | only the toolchain's (`rustc`, `wasm-component-ld`, `rust-lld`) |
| Network | none | none |
| Environment | six variables (SBX-4) | empty but `PATH` and the temporary folder |
| Other processes | can't signal or inspect them | the same |

**What the runner offers.** We asked GitHub's `ubuntu-24.04` runner first, in a throwaway CI job (run 46444870353, job `linux-facts`, 2026-11-30):

| | Answer |
| --- | --- |
| Kernel | `7.0.0-1020-azure` (Ubuntu 24.04.5) |
| Active LSMs (`/sys/kernel/security/lsm`) | `lockdown,capability,landlock,yama,apparmor,bpf,ima,evm` |
| Landlock ABI (`landlock_create_ruleset(NULL, 0, VERSION)`) | **8** |
| seccomp | available (`Seccomp: 0` in `/proc/self/status`: none applied yet) |
| Unprivileged user namespaces | **refused**: `unshare -Ur` fails writing `uid_map` (`kernel.apparmor_restrict_unprivileged_userns = 1`, Ubuntu's AppArmor restriction) |
| bubblewrap | not installed |

What each Landlock ABI adds (kernel documentation, `userspace-api/landlock`):

| ABI | Linux | Adds |
| --- | --- | --- |
| 1 | 5.13 | file-system rights: execute, read file, read directory, write file, remove, make (file, directory, link, socket, FIFO, device) |
| 2 | 5.19 | `REFER`: link or rename into another directory (without it, always refused) |
| 3 | 6.2 | `TRUNCATE` |
| 4 | 6.7 | TCP `bind` and `connect` |
| 5 | 6.10 | `IOCTL_DEV`: ioctls on device files |
| 6 | 6.12 | scopes: abstract Unix sockets and signals stay inside the domain |
| 7 | 6.15 | audit-log flags |
| 8 | (this runner) | `RESTRICT_SELF_TSYNC`: apply to every thread at once |
| 9 and later | | pathname Unix sockets (`RESOLVE_UNIX`), UDP, no-new-privs flag, capability and namespace permissions |

Landlock never restricts `stat(2)`, `access(2)`, `chdir(2)` or `readlink(2)` of a path: the documentation says so.

## Decision

### 1. Landlock plus a seccomp filter plus `no_new_privs`

The Linux sandbox is three kernel mechanisms, all available to an unprivileged process:

- **Landlock** for files.
- **A seccomp-bpf filter** for the network, new processes, other processes and the kernel's riskier interfaces.
- **`PR_SET_NO_NEW_PRIVS`**, which both of them need and which also makes setuid programs useless.

Neither needs user namespaces, a setuid helper or an AppArmor profile.

What each rule comes from:

| Rule | Worker | Build | Mechanism |
| --- | --- | --- | --- |
| Read only the listed trees | yes | yes | Landlock: `READ_FILE`, `READ_DIR` only beneath the rules' directories (opened with `O_PATH`, so a rule follows symlinks to the real tree once, when it is made) |
| Write only the scratch folder / `out/` and `tmp/` | yes | yes | Landlock: write, make, remove, `REFER` (ABI ≥ 2) and `TRUNCATE` (ABI ≥ 3) only there; `/dev/null` writable; device ioctls only on `/dev/null` (ABI ≥ 5) |
| Run only the interpreter / the toolchain's programs | yes | yes | Landlock `EXECUTE` only in the environment's trees and the interpreter's installation (worker), or the toolchain (build), plus the ELF interpreter (`ld-linux`) the program names in its `PT_INTERP` (the kernel opens it for execution, so Landlock checks it) |
| No new processes | yes | — | seccomp: `fork`, `vfork` refused (`EPERM`); `clone` refused unless it has `CLONE_THREAD` (threads are allowed: NumPy, Polars and matplotlib need them); `clone3` answers `ENOSYS`, so the C library falls back to `clone`, whose flags the filter can read |
| A build may start programs | — | yes | seccomp allows `fork`/`clone`, but never `clone` with a new-namespace flag (`EPERM`, for the worker too), so a build's process can't enter a user namespace; Landlock `EXECUTE` limits what they may run |
| No network | yes | yes | seccomp: `socket(2)` and `socketpair(2)` refused (`EACCES`) for every family, Unix included (macOS refuses Unix connections too); `io_uring` refused (`ENOSYS`), since it can make sockets without the `socket` call. Landlock's TCP rules (ABI ≥ 4) are added too, with nothing allowed |
| No signals to, or changes of, other processes | yes | yes | seccomp: `kill`, `tgkill`, `rt_sigqueueinfo` and `rt_tgsigqueueinfo` only to the process's own id (filled in after the fork); `tkill`, `pidfd_*` refused; `prlimit64`, `sched_set*`, `migrate_pages` and `move_pages` only for itself (0 or its own id); `setpriority` only for itself. Landlock already refuses `ptrace` and `/proc/<pid>` inspection outside its domain, and with ABI ≥ 6 scopes signals and abstract Unix sockets |
| No kernel escape hatches | yes | yes | seccomp refuses (`EPERM`): `ptrace`, `process_vm_readv`/`writev`, `bpf`, `perf_event_open`, `userfaultfd`, keyrings, `unshare`, `setns`, `mount` and the new mount API, `pivot_root`, `chroot`, `open_by_handle_at`, `name_to_handle_at`, module loading, `kexec`, `acct`, `swapon`/`swapoff`, `reboot`, `syslog`, `quotactl`, `fanotify_init`, `kcmp`, `process_madvise`, and `truncate(2)` by path (so ABI 1 and 2 kernels, which don't control it, can't truncate a user's file); another architecture's system calls (x32, i386) are refused |
| No inherited descriptors | yes | yes | every descriptor above stderr is marked close-on-exec (`close_range(3, ~0, CLOSE_RANGE_CLOEXEC)`), so nothing the app holds open reaches the program |
| No setuid | yes | yes | `no_new_privs` |
| Environment | yes | yes | the kernel crate clears it and sets only the allowlist, as on the other platforms |

**Readable system files.** The worker:

- `/usr/lib`, `/usr/lib64`, `/lib`, `/lib64`, `/usr/share` (fonts, time zones, locales);
- `/etc/ld.so.cache` and `/etc/localtime`;
- `/proc/cpuinfo`, `/proc/meminfo`, `/proc/stat` and `/sys/devices/system/cpu`;
- `/dev/null`, `/dev/zero`, `/dev/random` and `/dev/urandom`.

The build gets the same, without `/usr/share`.

**Not readable.** The rest of `/etc`, `/home`, `/tmp`, `/proc/<pid>` (the app's command line and environment) and `/run` (D-Bus, the X and Wayland sockets).

### 2. Where the two other platforms' guarantees differ

- **Path metadata (SBX-7).** Landlock does not control `stat(2)`. A Linux cell can learn whether any path exists, and its size, dates and owner, though it can't list a directory it may not read (`READ_DIR`) or open the file. macOS hides size and dates but shows existence (EPERM against ENOENT); Windows shows neither. The escape probe asserts the Linux behaviour as it is, so a future kernel that closes it shows up. A mount namespace would hide it, but it needs unprivileged user namespaces, which the runner (and Ubuntu 24.04 by default) refuses. If a Landlock ABI adds a metadata right, Cruncha uses it.
- **The host name.** `uname(2)` is allowed. The same holds on macOS: NumPy calls it at import.
- **A program may replace itself.** `execve` is allowed by seccomp: the worker has to start, and a filter can't tell its first `exec` from a later one. Landlock limits it to the interpreter's own trees, and no new process can be made. A cell that `exec`s Python again gets a new interpreter in the same sandbox, and loses the protocol. macOS allows the same (`process-exec*` in the environment, no `process-fork`).
- **CPU time and memory** are limited by the kernel crate's watchdog, as everywhere (ADR-0032 SBX-6). It reads `/proc/<pid>` from outside the sandbox. `RLIMIT_FSIZE` and `RLIMIT_CORE` are set before `exec`.
- **A build's processes.** macOS doesn't limit their number; Windows' Job allows 8. Linux doesn't limit them: `RLIMIT_NPROC` counts every thread of the user, the app's included. They can only be the toolchain's own programs, and they end with the build.

### 3. How it is applied: in the child, between `fork` and `exec`, with everything prepared before the fork

`Sandbox::command` (the worker) and `Rules::command` (the build) return a `tokio::process::Command` with a `pre_exec` hook:

- **Before the fork**, in the app, all the work that allocates or can fail with a useful message:
  - the Landlock ruleset is created and every rule added (paths opened `O_PATH`);
  - the BPF program is built as a `Vec`;
  - the kernel's support is checked (§4).
- **In the child**, between `fork` and `exec`, only async-signal-safe system calls, with no allocation:
  - `prctl(PR_SET_NO_NEW_PRIVS)`;
  - `landlock_restrict_self(ruleset)`;
  - the process's own id written into the filter's pid slots;
  - `prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER)`;
  - `close_range(…, CLOSE_RANGE_CLOEXEC)`.
- **A failure** returns its `errno` through the standard library's spawn pipe, so `spawn` fails and the cell gets an error. The program never starts unconfined.

**Rejected: a launcher binary, as on Windows** (`cruncha-app --py-sandbox`). Windows needs one because it has no `fork`: a process is created already confined or not at all. On Linux the hook gives the same guarantee without:

- a second executable to find in tests and the app;
- starting the app's WebKitGTK-linked binary for every build;
- passing the rules on a command line.

**The filter is installed last.** The kernel crate's own hook (`RLIMIT_FSIZE`, `RLIMIT_CORE`) runs after the sandbox's. `setrlimit` on itself is allowed, so the order doesn't matter.

### 4. A kernel without it: an error at start, which says what is missing

Cruncha's Linux build requires, for Python and Rust cells:

- **Linux 5.13 or later with Landlock enabled** (in the active LSM list), any ABI ≥ 1. Rights a newer ABI adds are used when present. Their absence is covered by the seccomp filter (TCP, signals, path truncation), or is stricter (ABI 1 refuses cross-directory renames).
- **seccomp filters** (`CONFIG_SECCOMP_FILTER`), and `close_range` (Linux 5.11, so implied).
- **x86_64 or aarch64** (the filter's system-call numbers and architecture check are per architecture).

`cruncha_kernel_py::sandbox::available()` checks this without changing the app's own process:

- `landlock_create_ruleset(NULL, 0, LANDLOCK_CREATE_RULESET_VERSION)` gives the ABI.
- `seccomp(SECCOMP_GET_ACTION_AVAIL, …)` shows filter support.

The result says what is missing:

- **`ENOSYS` from Landlock:** "this kernel has no Landlock: it needs Linux 5.13 or later built with `CONFIG_SECURITY_LANDLOCK` (a container's seccomp profile can also hide it)".
- **`EOPNOTSUPP`:** "Landlock is built in but not turned on: add `landlock` to the kernel's `lsm=` boot parameter, keeping the modules already listed in `/sys/kernel/security/lsm`, e.g. `lsm=landlock,lockdown,yama,integrity,apparmor`, and restart".
- **No seccomp filters:** says so.

What the app does with it:

- **The page.** `PythonStatus` carries `sandboxed` and the reason (`sandboxError`). The trust banner says "Python and Rust cells can't run on this computer: …" with the reason.
- **Starting a cell.** A worker start or a build fails with the same message.
- **The log.** The app logs it once at start.

**No fallback, no switch.** There is no fallback mechanism and no "run without a sandbox" switch:

- seccomp alone can't confine file reads by path (it sees pointers, not names);
- bubblewrap and user namespaces are refused on the very distribution the runner uses.

The same rule now also holds on macOS: a Mac without `/usr/bin/sandbox-exec` gets an error, not an unconfined worker. The old code fell back silently there too.

### 5. No new dependencies: the system calls are written against `libc`

- **The Landlock structures** are three `repr(C)` structs, and the system calls are three numbers (444–446 on every architecture).
- **The filter** is about 60 BPF instructions from a small builder.

The crates considered (licences checked against ADR-0001):

| Crate | Licence | Needs a C library to build | Why not |
| --- | --- | --- | --- |
| `landlock` 0.4 | MIT OR Apache-2.0 | no | Its `restrict_self` builds a status (allocates) after the fork. We would use it only to make the ruleset in the parent, which is three system calls. |
| `seccompiler` 0.5 (Firecracker) | Apache-2.0 | no | A good fit, and the first choice if the filter grows. For about 60 instructions, a dependency and its JSON front end are more than the filter. |
| `libseccomp` 0.3 | MIT OR Apache-2.0 (binding), LGPL-2.1 (the C library) | yes, `libseccomp-dev` | It would add a C library to the app's Linux build and its packages. |

The code is `crates/cruncha-kernel-py/src/sandbox/linux.rs`, behind `cfg(target_os = "linux")`. Its unit tests check the filter's layout. The real checks are the escape probes on CI (§6).

### 6. Tests, and CI that runs them

The Linux versions of the existing sandbox tests run on CI's `rust` job (ubuntu-24.04). They have a real Python environment, set up by `setup_env` in the app's layout, and Cruncha's Rust toolchain, set up by `setup_rust`:

- `crates/cruncha-kernel-py`: `tests/escape.rs` (the review's probe plus Linux probes that go around the worker's audit hook through `ctypes`: `fork`, `execv`, a raw `clone`, an abstract Unix socket, `prlimit` on the app, the app's `/proc/<pid>/environ`, `io_uring`), `tests/limits.rs`, `tests/kernel.rs`, `sandbox::tests`;
- `crates/cruncha-kernel-rs`: `tests/build_sandbox.rs`, `cell.rs`, `rust_cells.rs`, `stop.rs`;
- the app: `code_cell_tests.rs`, `stop_tests.rs`, `limits_tests.rs`.

**`CRUNCHA_TEST_REQUIRE_CELLS=1`** (set by CI's Linux job) turns every "no Python environment / no Rust toolchain / no sandbox; skipping" into a failure. A skip elsewhere is printed, as before.

### 7. The linker is named by its path on Linux

A cell's `rustc` gets `-C linker=<toolchain>/lib/rustlib/<host>/bin/wasm-component-ld` on Linux.

Named only by its file name, rustc searched `PATH` for it itself, before starting anything. The search failed with `EACCES` at the first folder the sandbox hides (`/usr/bin`), so the build reported "could not exec the linker".

How it was found: the linker started fine in the sandbox, both by itself and from `sh` (`tests/build_sandbox.rs` `the_linker_starts_in_the_build_sandbox`). `strace` on CI then showed that rustc never got as far as a `clone` for it.

`wasm-component-ld` then starts `rust-lld` by its own path search, which works because it uses `execvp`. macOS and Windows are unchanged.

## Measured (2026-11-30, CI)

**Run 46491538729**, on the `ubuntu-24.04` runner (kernel 7.0.0-1020-azure, Landlock ABI 8). The sandbox step passed with `CRUNCHA_TEST_REQUIRE_CELLS=1`, so nothing skipped:
- `cruncha-kernel-py`:
  - unit tests: 15, among them `sandbox::linux::tests` and the Linux runs of `a_confined_program_sees_only_its_trees_and_environment` and `a_confined_program_starts_programs_from_its_trees_only`;
  - `escape.rs`: 5, every probe as expected, including the 18 Linux ones;
  - `kernel.rs`: 6, including `the_sandboxed_worker_computes_but_reaches_nothing`;
  - `limits.rs`: 6.
- `cruncha-kernel-rs`:
  - unit tests: 17;
  - `build_sandbox.rs`: 5;
  - `cell.rs`: 1;
  - `rust_cells.rs`: 2;
  - `stop.rs`: 1.

The escape probe's metadata lines on Linux read `stat a user file: ALLOWED 'size 6 mtime …'` and `exists a user file: ALLOWED`, as §2 says. Every file, network, process and other-process probe was refused:
- `EACCES` from Landlock or from the `socket` refusal;
- `EPERM` from the filter;
- `ENOSYS` for `clone3` and `io_uring`.

A NumPy, SciPy, Polars and matplotlib cell ran in the sandbox.

**The workspace tests could not finish in that run.** The runner ran out of disk while linking (`ld` bus error), so the job now frees the SDKs it doesn't use first.

**Run 46507037559: every job green** (`rust`, `windows`, `python`, `frontend`, `licenses`). The sandbox step passed as above, and the app's 172 backend tests passed on Linux with Python and Rust cells confined (`code_cell_tests`, `stop_tests` and `limits_tests` among them). No test skipped.

## Options Considered

### Option A: Landlock + seccomp + `no_new_privs`, applied in `pre_exec` (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Moderate: about 500 lines of `cfg(linux)` code against `libc` |
| Cost | Microseconds per start: a ruleset of about 15 rules, a filter of about 60 instructions |
| Availability | Every mainstream distribution since 2022 (Ubuntu 22.04+, Debian 12+, Fedora 35+, Arch); no privileges, no packages |
| Team familiarity | New; the kernel's documentation is complete |

**Pros:**
- Unprivileged.
- Works where user namespaces are restricted.
- Nothing to install.
- Rules expressed as directory trees, like the macOS profile and the Windows grants.

**Cons:**
- No control of path metadata (§2).
- A system without Landlock can't run cells.

### Option B: bubblewrap (or our own user-namespace sandbox)

| Dimension | Assessment |
| --- | --- |
| Complexity | Low with `bwrap`: `--unshare-all --ro-bind … --tmpfs …` |
| Availability | Needs unprivileged user namespaces: refused on the runner and Ubuntu 24.04 by AppArmor, disabled on some distributions; otherwise a setuid `bwrap` or a per-program AppArmor profile, which a user-installed app can't add |

**Pros:**
- Hides path metadata.
- Its own network namespace gives "no network" by construction.

**Cons:**
- Doesn't work where the owner's rule needs it most.
- A new package dependency.
- A fallback for the systems where it doesn't work could only be Option A anyway.

### Option C: a network namespace for "no network"

Needs a user namespace too (Option B's problem). seccomp's `socket` refusal gives the same rule without one.

### Option D: seccomp alone

It can't confine file reads by path, so it doesn't meet the rules.

### Option E: a launcher binary, as on Windows

Covered in §3: no gain on Linux, a second executable and a WebKitGTK start per build.

### Option F: not running cells on Linux, or a consent to run them unconfined

Rejected by the owner (ADR-0032, 2026-11-29).

## Trade-off Analysis

Landlock and seccomp are the only confinement an unprivileged desktop app can count on across current Linux distributions. Ubuntu, the most common, has closed the user-namespace route for unconfined programs.

The price is the one rule Landlock doesn't cover, path metadata: whether a path exists, its size and its dates. It's stated rather than hidden. It doesn't expose contents, listings, the network or other processes.

Applying the rules in the child after `fork` keeps one process and no launcher. That needs discipline: only system calls after the fork. Doing every allocation before the fork gives it, and so does keeping the hook small enough to read in one screen.

## Consequences

- **Linux cells.** Python and Rust cells run on Linux, confined. A Linux system without Landlock or seccomp filters runs no cells, says why, and says how to turn Landlock on.
- **The page.** It never says "with your permissions" again. Every platform is sandboxed or the cell doesn't run.
- **CI.** The Linux job downloads the Python environment (about 300 MB) and Cruncha's Rust toolchain (about 650 MB), and builds the prelude. That adds about 10 minutes to the job.
- **SBX-7 on Linux** is weaker than on macOS (§2): a cell can test any path for existence, size and dates.
- **Packaging.** A Flatpak or Snap of Cruncha would run inside another sandbox. Flatpak's own seccomp filter allows Landlock (from 1.15), but this is untested. A Flatpak or Snap is not planned.

## Action Items

1. [x] `sandbox::linux`: support check, Landlock ruleset, seccomp filter, the `pre_exec` hook; `Sandbox::command` and `Rules::command` use it; `sandbox::available()`. *(2026-11-30, branch `linux-sandbox`; the linker by path, §7.)*
2. [x] The page: `PythonStatus.sandboxError`; the trust banner says the truth on every platform. *(`App.trust.test.ts`.)*
3. [x] The Linux tests: `sandbox::tests`, the escape probe with the Linux probes, limits, the Rust build sandbox, the app's code-cell, stop and limits tests; `CRUNCHA_TEST_REQUIRE_CELLS`. *(Kernel tests green on CI run 46491538729; the app's on the run after it, see Measured.)*
4. [x] CI: the `rust` job sets up the Python environment and the Rust toolchain and runs every one of them.
5. [ ] Later: a metadata right, if a Landlock ABI adds one; pathname Unix sockets (ABI 9) as a second line behind the `socket` refusal.
