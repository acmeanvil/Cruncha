// SPDX-License-Identifier: GPL-3.0-or-later
//! What a worker may use and send, enforced from outside it (ADR-0032 SBX-6, pattern 5): the
//! worker's own caps are module globals a cell can lift, so none of them is a limit.
//!
//! - **Memory**, **scratch space** and **CPU while idle** are watched by the app, which samples
//!   the worker's process ([`Usage`]) and its scratch folder ([`scratch_usage`]) and kills a
//!   worker over its [`Limits`]; on Windows the Job Object also caps the job's committed memory
//!   (`sandbox::windows`), so an allocation past it fails in the cell.
//! - **File size**: `RLIMIT_FSIZE`, set before the worker's `exec` on macOS and Linux (a write
//!   past it fails with `EFBIG`; it can't be raised by the cell). Windows has no per-file
//!   limit; the scratch quota covers it.
//! - **Output**: every message the worker sends is read under a per-kind cap
//!   ([`crate::protocol::Caps`]), and every result is cut to the caps here
//!   ([`check_outputs`]) before the app keeps it, whatever the worker did. Stored results are
//!   checked by the same rules when they are read back (the app's `engine.rs`).
//! - **Processes**: the sandbox (macOS: no `process-fork`/`process-exec` but the interpreter;
//!   Windows: the Job's active-process limit; Linux: the seccomp filter refuses `fork`, `vfork`,
//!   and `clone` without `CLONE_THREAD`, so `RLIMIT_NPROC`, which counts threads, isn't needed;
//!   ADR-0040).

use std::path::Path;
use std::time::Duration;

use crate::{FIGURE_MIMES, MAX_FIGURE_SPEC, Output};

/// stdout and stderr each, in bytes.
pub const MAX_STREAM: usize = 200_000;
/// A text output (a value's repr), in bytes.
pub const MAX_TEXT: usize = 20_000;
/// Rows of a table output.
pub const MAX_TABLE_ROWS: usize = 50;
/// Columns of a table output.
pub const MAX_TABLE_COLUMNS: usize = 200;
/// One table cell's text, in bytes.
pub const MAX_TABLE_CELL: usize = 1_000;
/// One image output (a PNG), in bytes.
pub const MAX_IMAGE: usize = 16 << 20;
/// Outputs of one run.
pub const MAX_OUTPUTS: usize = 50;
/// All outputs of one run together, in bytes.
pub const MAX_OUTPUT_BYTES: usize = 64 << 20;
/// An error's message or traceback, in bytes.
pub const MAX_ERROR: usize = 20_000;
/// A value's summary, in bytes.
pub const MAX_SUMMARY: usize = 2_000;

/// What a worker may use (see the module docs).
#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    /// The worker's memory (its footprint: resident plus compressed and swapped), in bytes.
    pub memory: u64,
    /// The largest file it may write, in bytes (macOS and Linux).
    pub file_size: u64,
    /// All the files in its scratch folder together, in bytes.
    pub scratch: u64,
    /// At most this many files and folders in its scratch folder.
    pub scratch_entries: u64,
    /// While no request is in flight, the share of one CPU the worker may use, averaged over
    /// [`Limits::idle_window`]: a cell that leaves a thread spinning after it ends.
    pub idle_cpu: f64,
    pub idle_window: Duration,
    /// How often usage is sampled.
    pub every: Duration,
}

impl Default for Limits {
    /// Memory: half of this computer's, at least 2 GB. A file: 4 GB. Scratch: 8 GB in at most
    /// 100,000 entries. Idle: half a CPU over 10 s.
    fn default() -> Limits {
        let memory = physical_memory().map_or(8 << 30, |m| (m / 2).max(2 << 30));
        Limits {
            memory,
            file_size: 4 << 30,
            scratch: 8 << 30,
            scratch_entries: 100_000,
            idle_cpu: 0.5,
            idle_window: Duration::from_secs(10),
            every: Duration::from_millis(50),
        }
    }
}

/// `n` bytes for people: `512 MB`, `4 GB`.
pub fn bytes(n: u64) -> String {
    const GB: u64 = 1 << 30;
    const MB: u64 = 1 << 20;
    if n >= GB {
        let g = n as f64 / GB as f64;
        if (g - g.round()).abs() < 0.05 { format!("{} GB", g.round()) } else { format!("{g:.1} GB") }
    } else if n >= MB {
        format!("{} MB", n / MB)
    } else {
        format!("{} kB", n.div_ceil(1000))
    }
}

/// This computer's memory, in bytes.
pub fn physical_memory() -> Option<u64> {
    #[cfg(unix)]
    {
        // SAFETY: sysconf has no preconditions.
        let (pages, size) = unsafe { (libc::sysconf(libc::_SC_PHYS_PAGES), libc::sysconf(libc::_SC_PAGESIZE)) };
        (pages > 0 && size > 0).then(|| pages as u64 * size as u64)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        // SAFETY: a zeroed struct with its size set, as the API requires.
        unsafe {
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            (GlobalMemoryStatusEx(&mut m) != 0).then_some(m.ullTotalPhys)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        None
    }
}

/// A process's use at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Usage {
    /// Memory, in bytes: the footprint on macOS (resident plus compressed), the resident set on
    /// Linux, private bytes on Windows.
    pub memory: u64,
    /// CPU time (user and system) since it started.
    pub cpu: Duration,
}

impl Usage {
    /// The process `pid`'s use, or `None` when it has gone (or can't be read).
    pub fn of(pid: u32) -> Option<Usage> {
        sample(pid)
    }
}

#[cfg(target_os = "macos")]
#[allow(deprecated)] // libc points to the `mach2` crate for mach_timebase_info; one call needs no new dependency
fn sample(pid: u32) -> Option<Usage> {
    // SAFETY: a zeroed rusage_info_v2 is valid, and proc_pid_rusage writes at most its size for
    // RUSAGE_INFO_V2; mach_timebase_info fills the struct it is given.
    unsafe {
        let mut ri: libc::rusage_info_v2 = std::mem::zeroed();
        let p = &mut ri as *mut libc::rusage_info_v2 as *mut libc::c_void;
        if libc::proc_pid_rusage(pid as libc::c_int, libc::RUSAGE_INFO_V2, p as *mut libc::rusage_info_t) != 0 {
            return None;
        }
        // CPU times are in Mach absolute time units (nanoseconds on Intel, ticks on Apple silicon).
        let mut tb = libc::mach_timebase_info { numer: 0, denom: 0 };
        #[allow(deprecated)]
        libc::mach_timebase_info(&mut tb);
        let (numer, denom) = if tb.denom == 0 { (1, 1) } else { (tb.numer as u128, tb.denom as u128) };
        let ns = (ri.ri_user_time as u128 + ri.ri_system_time as u128) * numer / denom;
        Some(Usage { memory: ri.ri_phys_footprint, cpu: Duration::from_nanos(ns as u64) })
    }
}

#[cfg(target_os = "linux")]
fn sample(pid: u32) -> Option<Usage> {
    // SAFETY: sysconf has no preconditions.
    let (page, tick) = unsafe { (libc::sysconf(libc::_SC_PAGESIZE), libc::sysconf(libc::_SC_CLK_TCK)) };
    let statm = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let resident: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // Fields after the command name (which is in parentheses and may hold spaces).
    let rest = &stat[stat.rfind(')')? + 2..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    // utime and stime are fields 14 and 15 of the whole line: 11 and 12 after the name.
    let (u, s): (u64, u64) = (f.get(11)?.parse().ok()?, f.get(12)?.parse().ok()?);
    let tick = tick.max(1) as u64;
    Some(Usage { memory: resident * page.max(1) as u64, cpu: Duration::from_nanos((u + s) * 1_000_000_000 / tick) })
}

#[cfg(windows)]
fn sample(pid: u32) -> Option<Usage> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    const STILL_ACTIVE: u32 = 259;
    // SAFETY: a handle opened here and closed before returning; the out-structs are sized.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut code = 0u32;
        let alive = GetExitCodeProcess(h, &mut code) != 0 && code == STILL_ACTIVE;
        let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        m.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let mem = GetProcessMemoryInfo(h, &mut m as *mut PROCESS_MEMORY_COUNTERS_EX as *mut _, m.cb) != 0;
        let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut c, mut e, mut k, mut u) = (z, z, z, z);
        let times = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) != 0;
        CloseHandle(h);
        if !alive || !mem || !times {
            return None;
        }
        let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) * 100;
        Some(Usage { memory: m.PrivateUsage as u64, cpu: Duration::from_nanos(t(k) + t(u)) })
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn sample(_pid: u32) -> Option<Usage> {
    None
}

/// The bytes and entries under `dir`, stopping once there are more than `max_entries`.
pub fn scratch_usage(dir: &Path, max_entries: u64) -> (u64, u64) {
    let (mut bytes, mut entries) = (0u64, 0u64);
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            entries += 1;
            if entries > max_entries {
                return (bytes, entries);
            }
            // Not followed: a link counts as itself.
            let Ok(m) = e.path().symlink_metadata() else { continue };
            if m.is_dir() {
                stack.push(e.path());
            } else {
                bytes += m.len();
            }
        }
    }
    (bytes, entries)
}

/// `s` cut to at most `max` bytes (at a character boundary), saying so.
pub fn cut(s: &mut String, max: usize, what: &str) {
    if s.len() > max {
        let at = s.floor_char_boundary(max);
        s.truncate(at);
        s.push_str(&format!("\n… ({what} cut at {})", bytes(max as u64)));
    }
}

fn cut_plain(s: &mut String, max: usize) {
    if s.len() > max {
        let at = s.floor_char_boundary(max);
        s.truncate(at);
        s.push('…');
    }
}

/// A run's outputs held to the caps above: text and tables cut, images only as PNG, figures
/// only of an allowlisted type and size, at most [`MAX_OUTPUTS`] of [`MAX_OUTPUT_BYTES`] in
/// all. What is dropped is replaced by a note saying why, so nothing disappears silently.
pub fn check_outputs(outputs: Vec<Output>) -> Vec<Output> {
    let mut out = Vec::new();
    let mut total = 0usize;
    let n = outputs.len();
    for (i, o) in outputs.into_iter().enumerate() {
        if out.len() == MAX_OUTPUTS {
            out.push(Output::Text { text: format!("({} more outputs not shown: a run shows at most {MAX_OUTPUTS})", n - i) });
            break;
        }
        let note = |text: String| Output::Text { text };
        let o = match o {
            Output::Text { mut text } => {
                cut_plain(&mut text, MAX_TEXT);
                Output::Text { text }
            }
            Output::Table { mut columns, mut rows, total_rows } => {
                columns.truncate(MAX_TABLE_COLUMNS);
                rows.truncate(MAX_TABLE_ROWS);
                for r in &mut rows {
                    r.truncate(MAX_TABLE_COLUMNS);
                    for c in r.iter_mut().flatten() {
                        cut_plain(c, MAX_TABLE_CELL);
                    }
                }
                Output::Table { columns, rows, total_rows }
            }
            Output::Image { mime, data, width, height } => {
                if mime != "image/png" || !data.starts_with(b"\x89PNG\r\n\x1a\n") {
                    note("(image not shown: only PNG images are shown)".into())
                } else if data.len() > MAX_IMAGE {
                    note(format!("(image not shown: it is over the {} limit)", bytes(MAX_IMAGE as u64)))
                } else {
                    Output::Image { mime, data, width, height }
                }
            }
            Output::Figure { mime, spec, mut summary, ranges, static_image } => {
                if !FIGURE_MIMES.contains(&mime.as_str()) {
                    note("(figure not shown: not a figure type Cruncha draws)".into())
                } else if spec.len() > MAX_FIGURE_SPEC {
                    note("(figure not shown: its spec is over the 8 MB limit)".into())
                } else if serde_json::from_str::<serde::de::IgnoredAny>(&spec).is_err() {
                    note("(figure not shown: its spec isn't JSON)".into())
                } else {
                    cut_plain(&mut summary, MAX_SUMMARY);
                    let static_image = static_image.filter(|(m, d)| {
                        d.len() <= MAX_IMAGE && (m == "image/png" && d.starts_with(b"\x89PNG\r\n\x1a\n") || m == "image/svg+xml")
                    });
                    Output::Figure { mime, spec, summary, ranges, static_image }
                }
            }
        };
        let size = output_bytes(&o);
        if total + size > MAX_OUTPUT_BYTES {
            out.push(Output::Text { text: format!("({} more outputs not shown: a run's outputs are at most {} in all)", n - i, bytes(MAX_OUTPUT_BYTES as u64)) });
            break;
        }
        total += size;
        out.push(o);
    }
    out
}

fn output_bytes(o: &Output) -> usize {
    match o {
        Output::Text { text } => text.len(),
        Output::Table { columns, rows, .. } => {
            columns.iter().map(|c| c.to_string().len()).sum::<usize>() + rows.iter().flatten().flatten().map(String::len).sum::<usize>()
        }
        Output::Image { data, .. } => data.len(),
        Output::Figure { spec, summary, ranges, static_image, .. } => {
            spec.len() + summary.len() + ranges.to_string().len() + static_image.as_ref().map_or(0, |(_, d)| d.len())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_are_held_to_the_caps() {
        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        let mut many = vec![
            Output::Text { text: "x".repeat(MAX_TEXT * 3) },
            Output::Image { mime: "text/html".into(), data: b"<svg onload=alert(1)>".to_vec(), width: 1, height: 1 },
            Output::Image { mime: "image/png".into(), data: png.clone(), width: 1, height: 1 },
            Output::Figure { mime: "text/html".into(), spec: "{}".into(), summary: String::new(), ranges: serde_json::json!([]), static_image: None },
            Output::Table { columns: vec![serde_json::json!({"name": "a"}); 300], rows: vec![vec![Some("y".repeat(5000))]; 300_000], total_rows: 300_000 },
        ];
        many.extend((0..100).map(|i| Output::Text { text: i.to_string() }));
        let out = check_outputs(many);
        assert_eq!(out.len(), MAX_OUTPUTS + 1, "the cap and one note");
        assert!(matches!(&out[0], Output::Text { text } if text.len() <= MAX_TEXT + 3));
        assert!(matches!(&out[1], Output::Text { text } if text.contains("only PNG")));
        assert!(matches!(&out[2], Output::Image { data, .. } if *data == png));
        assert!(matches!(&out[3], Output::Text { text } if text.contains("not a figure type")));
        let Output::Table { columns, rows, .. } = &out[4] else { panic!() };
        assert_eq!((columns.len(), rows.len()), (MAX_TABLE_COLUMNS, MAX_TABLE_ROWS));
        assert!(rows[0][0].as_ref().unwrap().len() <= MAX_TABLE_CELL + 3);
        assert!(matches!(out.last().unwrap(), Output::Text { text } if text.contains("more outputs not shown")));
    }

    #[test]
    fn sizes_read_as_people_write_them() {
        assert_eq!(bytes(512 << 20), "512 MB");
        assert_eq!(bytes(4 << 30), "4 GB");
        assert_eq!(bytes(200_000), "200 kB");
        let mut s = "é".repeat(10);
        cut(&mut s, 5, "stdout");
        assert!(s.starts_with("éé") && s.contains("stdout cut at"), "{s}");
    }

    #[test]
    fn this_process_can_be_sampled() {
        if cfg!(not(any(target_os = "macos", target_os = "linux", windows))) {
            return;
        }
        let u = Usage::of(std::process::id()).expect("this process's usage");
        // 64 MB, touched: the footprint grows by about that.
        let touched = std::hint::black_box(vec![1u8; 64 << 20]);
        let grown = Usage::of(std::process::id()).unwrap();
        assert!(grown.memory >= u.memory + (48 << 20), "{u:?} then {grown:?}");
        drop(touched);
        let spin = std::time::Instant::now();
        while spin.elapsed() < Duration::from_millis(200) {
            std::hint::black_box(0u64);
        }
        assert!(Usage::of(std::process::id()).unwrap().cpu > u.cpu);
        assert!(physical_memory().unwrap() > 1 << 30);
    }
}
