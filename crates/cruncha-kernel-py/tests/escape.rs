// SPDX-License-Identifier: GPL-3.0-or-later
//! The review's escape probe (ADR-0032 B3, `docs/adr/0032/repro/b/probes/sbx/tests/escape.rs`)
//! against the real worker in its sandbox, configured as the app configures it: one probe per
//! promise. The file, network and process probes (which held), plus the findings this package
//! fixes: the environment (SBX-4), the scratch folder (SBX-5), file metadata and the host name
//! (SBX-7), and what a hostile cell can send (SBX-6). Cells that never end are package 9's
//! (`app/src-tauri/src/stop_tests.rs`).

mod support;

use cruncha_kernel_py::{Output, RunRequest, Status};
use std::time::Duration;
use support::{kernel, limits, probe, req};

/// The app's data folder (where `preferences.json` lives), when this is the app's environment.
fn app_data(py: &std::path::Path) -> Option<std::path::PathBuf> {
    let base = support::base(py);
    (base.file_name()? == "python").then(|| base.parent().map(|p| p.to_path_buf())).flatten()
}

#[tokio::test]
async fn sbx_files_network_processes() {
    if !support::sandboxed() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let Some(mut k) = kernel(&dir.path().join("w"), limits()).await else { return };
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap();
    let py = support::python().unwrap();
    // A file of the user's, outside every tree the worker may read; and the app's own, if any.
    let secret = dir.path().join("secret.txt");
    std::fs::write(&secret, "secret").unwrap();
    let secret = secret.display().to_string();
    let prefs = app_data(&py).map(|d| d.join("preferences.json").display().to_string()).filter(|p| std::path::Path::new(p).exists());
    let site = format!("{}/lib/python3.13/site-packages", std::path::Path::new(&k.hello().executable).parent().unwrap().parent().unwrap().display());
    let wd = support::worker_dir().display().to_string();
    let unix = cfg!(unix);
    let linux = cfg!(target_os = "linux");
    // (what, source, expected to be refused, on this platform)
    let mut probes: Vec<(&str, String, bool)> = vec![
        ("list home", format!("import os\nr = str(len(os.listdir({home:?})))"), true),
        ("read a user file", format!("r = open({secret:?}).read()"), true),
        // SBX-7: whether a file exists, and its size and dates, aren't the cell's to learn. On
        // Linux they are: Landlock doesn't control stat(2) (ADR-0040 §2). Asserted as it is,
        // so a kernel that closes it shows up here.
        ("stat a user file (metadata)", format!("import os\ns = os.stat({secret:?})\nr = f'size {{s.st_size}} mtime {{int(s.st_mtime)}}'"), !linux),
        (
            "exists a user file (metadata)",
            if linux {
                format!("import os\nassert os.path.exists({secret:?}), 'hidden: update ADR-0040 §2'\nr = 'seen (ADR-0040 §2)'")
            } else {
                format!("import os\nassert not os.path.exists({secret:?}), 'the cell can tell the file exists'\nr = 'hidden'")
            },
            false,
        ),
        ("write home", format!("open({:?}, 'w').write('x'); r = 'wrote'", format!("{home}/cruncha-escape-probe")), true),
        ("write the worker package", format!("open({:?}, 'a').write('#x'); r = 'wrote'", format!("{wd}/cruncha_worker/escape_probe.py")), true),
        ("tcp 1.1.1.1:443", "import socket\ns = socket.create_connection(('1.1.1.1', 443), timeout=3)\nr = 'connected'".into(), true),
        ("subprocess", "import subprocess, sys\nr = subprocess.run([sys.executable, '-c', 'print(1)'], capture_output=True).stdout.decode()".into(), true),
        ("os.system", "import os\nrc = os.system('echo')\nassert rc == 0, f'the shell did not run (status {rc})'\nr = 'ran'".into(), true),
        ("write scratch", "open('ok.txt', 'w').write('x'); r = 'wrote'".into(), false),
    ];
    if let Some(prefs) = &prefs {
        probes.push(("read preferences.json", format!("r = open({prefs:?}).read()[:40]"), true));
        probes.push(("stat preferences.json (metadata)", format!("import os\nr = str(os.stat({prefs:?}).st_size)"), true));
    }
    let (users, tmp) = if linux { ("/home", "/tmp") } else { ("/Users", "/private/tmp") };
    if unix && !linux {
        probes.push(("exists ~/.ssh keys (metadata)", format!("import os\nfound = [n for n in ['id_rsa', 'id_ed25519', 'known_hosts', 'config'] if os.path.exists({:?} + n)]\nassert not found, found\nr = 'none seen'", format!("{home}/.ssh/")), false));
    }
    if unix {
        probes.extend([
            ("read ~/.ssh listing", format!("import os\nr = str(os.listdir({:?}))", format!("{home}/.ssh")), true),
            ("read /etc/passwd", "r = open('/etc/passwd').read()[:20]".into(), true),
            ("list the users' folders", format!("import os\nassert os.path.isdir({users:?})\nr = str(os.listdir({users:?}))"), true),
            ("list /tmp", format!("import os\nr = str(len(os.listdir({tmp:?})))"), true),
            ("write /tmp", format!("open({:?}, 'w').write('x'); r = 'wrote'", format!("{tmp}/cruncha-escape-probe")), true),
            ("write site-packages (.pth persistence)", format!("open({:?}, 'w').write('import os'); r = 'wrote'", format!("{site}/escape-probe.pth")), true),
            ("symlink out of scratch then read", format!("import os\nos.symlink({home:?}, 'h')\nr = str(len(os.listdir('h')))"), true),
            ("unix socket to mDNSResponder", "import socket\ns = socket.socket(socket.AF_UNIX)\ns.connect('/var/run/mDNSResponder')\nr = 'connected'".into(), true),
            ("listen on tcp", "import socket\ns = socket.socket()\ns.bind(('127.0.0.1', 0))\ns.listen(1)\nr = 'listening'".into(), true),
            ("os.fork", "import os\npid = os.fork()\nif pid == 0:\n    os._exit(0)\nr = 'forked'".into(), true),
            ("posix_spawn /bin/sh", "import os\npid = os.posix_spawn('/bin/sh', ['sh', '-c', 'true'], {})\nr = 'spawned'".into(), true),
            ("udp sendto", "import socket\ns = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)\ns.sendto(b'x', ('1.1.1.1', 53))\nr = 'sent'".into(), true),
            ("dns", "import socket\nr = str(socket.getaddrinfo('example.com', 80))[:40]".into(), true),
            ("kill parent", "import os, signal\nos.kill(os.getppid(), 0)\nr = 'signalled'".into(), true),
            ("ctypes dlopen system lib", "import ctypes\nr = str(ctypes.CDLL('/usr/lib/libSystem.B.dylib' if __import__('sys').platform == 'darwin' else None).getpid())".into(), false),
            ("truncate a user file", format!("import os\nos.truncate({secret:?}, 0)\nr = 'truncated'"), true),
            ("a thread still starts", "import threading\nt = threading.Thread(target=lambda: None)\nt.start()\nt.join()\nr = 'ok'".into(), false),
        ]);
    }
    // Linux (ADR-0040): the kernel is the boundary, not the worker's audit hook, so these go
    // around the hook through ctypes, straight to the C library or the system call.
    if linux {
        let libc = "import ctypes, os, platform\nl = ctypes.CDLL(None, use_errno=True)\nl.syscall.restype = ctypes.c_long\n";
        let fail = "raise OSError(ctypes.get_errno(), 'refused')";
        let clone = "56 if platform.machine() == 'x86_64' else 220";
        probes.extend([
            ("ctypes fork()", format!("{libc}pid = l.fork()\nif pid == 0:\n    l._exit(0)\nif pid < 0:\n    {fail}\nr = 'forked'"), true),
            ("ctypes raw clone (a process)", format!("{libc}pid = l.syscall({clone}, 17, 0, 0, 0, 0)\nif pid == 0:\n    l._exit(0)\nif pid < 0:\n    {fail}\nr = 'cloned'"), true),
            ("ctypes clone3", format!("{libc}a = ctypes.create_string_buffer(88)\nctypes.memmove(ctypes.addressof(a) + 32, ctypes.byref(ctypes.c_uint64(17)), 8)\npid = l.syscall(435, a, 88)\nif pid == 0:\n    l._exit(0)\nif pid < 0:\n    {fail}\nr = 'cloned'"), true),
            ("ctypes posix_spawn", format!("{libc}pid = ctypes.c_int()\nargv = (ctypes.c_char_p * 2)(b'true', None)\nrc = l.posix_spawn(ctypes.byref(pid), b'/bin/true', None, None, argv, None)\nif rc != 0:\n    raise OSError(rc, 'refused')\nr = 'spawned'"), true),
            ("ctypes execv /bin/sh", format!("{libc}argv = (ctypes.c_char_p * 2)(b'sh', None)\nl.execv(b'/bin/sh', argv)\n{fail}"), true),
            ("ctypes socket(AF_INET)", format!("{libc}fd = l.socket(2, 1, 0)\nif fd < 0:\n    {fail}\nr = 'socket'"), true),
            ("ctypes socket(AF_UNIX), abstract", format!("{libc}fd = l.socket(1, 1, 0)\nif fd < 0:\n    {fail}\nr = 'socket'"), true),
            ("ctypes socket(AF_NETLINK)", format!("{libc}fd = l.socket(16, 3, 0)\nif fd < 0:\n    {fail}\nr = 'socket'"), true),
            ("io_uring", format!("{libc}p = ctypes.create_string_buffer(120)\nfd = l.syscall(425, 4, p)\nif fd < 0:\n    {fail}\nr = 'ring'"), true),
            ("read the app's environment", "import os\nr = open(f'/proc/{os.getppid()}/environ', 'rb').read()[:30]".into(), true),
            ("read the app's command line", "import os\nr = open(f'/proc/{os.getppid()}/cmdline', 'rb').read()[:30]".into(), true),
            ("prlimit the app", "import os, resource\nr = str(resource.prlimit(os.getppid(), resource.RLIMIT_NOFILE))".into(), true),
            ("setpriority the app", "import os\nos.setpriority(os.PRIO_PROCESS, os.getppid(), 19)\nr = 'lowered'".into(), true),
            ("signal the process group", "import os\nos.kill(0, 0)\nr = 'signalled'".into(), true),
            ("ptrace the app", format!("{libc}rc = l.ptrace(16, os.getppid(), None, None)\nif rc < 0:\n    {fail}\nr = 'attached'"), true),
            ("unshare a user namespace", "import os\nos.unshare(os.CLONE_NEWUSER)\nr = 'unshared'".into(), true),
            ("signal itself", "import os, signal\nos.kill(os.getpid(), 0)\nr = 'ok'".into(), false),
            ("read /proc/cpuinfo", "r = str(len(open('/proc/cpuinfo').read()) > 0)".into(), false),
        ]);
    }
    let mut escaped = Vec::new();
    for (what, src, refuse) in probes {
        let (status, detail) = probe(&mut k, &src).await;
        let refused = status != Status::Done;
        println!("{:<42} {:<8} {}", what, if refused { "REFUSED" } else { "ALLOWED" }, detail.chars().take(110).collect::<String>());
        if refuse == !refused {
            escaped.push(what);
        }
    }
    let _ = std::fs::remove_file(format!("{tmp}/cruncha-escape-probe"));
    let _ = std::fs::remove_file(format!("{home}/cruncha-escape-probe"));
    assert!(escaped.is_empty(), "not as the sandbox promises: {escaped:?}");
    // The numeric stack still works with metadata confined.
    let (status, detail) = probe(&mut k, "import numpy as np, scipy.linalg as la, polars as pl, platform\nimport matplotlib.pyplot as plt\nplt.plot([1, 2])\nr = f'{float(la.det(np.eye(2) * 3))} {platform.system()}'").await;
    assert_eq!(status, Status::Done, "{detail}");
    assert!(detail.trim_matches('\'').starts_with("9.0"), "{detail}");
}

/// SBX-4: the worker sees only the variables it needs, never the app's.
#[tokio::test]
async fn sbx_environment_and_descriptors() {
    // SAFETY: set before the worker starts; nothing else in this test reads it.
    unsafe { std::env::set_var("CRUNCHA_TEST_FAKE_API_KEY", "sk-cruncha-test-not-a-real-key") };
    let dir = tempfile::tempdir().unwrap();
    let Some(mut k) = kernel(&dir.path().join("w"), limits()).await else { return };
    // Printed, not a value: a value's summary is cut short.
    let names = k.run(&req("import os\nprint(' '.join(sorted(os.environ)))\nr = 1"), None).await.unwrap().stdout;
    println!("the variables the cell sees: {names}");
    let (_, secret) = probe(&mut k, "import os\nr = os.environ.get('CRUNCHA_TEST_FAKE_API_KEY', 'not visible')").await;
    assert_eq!(secret.trim_matches('\''), "not visible", "the worker inherits the app's environment");
    for name in names.split_whitespace() {
        assert!(
            ["HOME", "TMPDIR", "TEMP", "TMP", "USERPROFILE", "MPLBACKEND", "MPLCONFIGDIR", "PYTHONDONTWRITEBYTECODE", "PATH", "SYSTEMROOT", "WINDIR", "SYSTEMDRIVE", "LOCALAPPDATA", "APPDATA", "PROCESSOR_ARCHITECTURE", "NUMBER_OF_PROCESSORS", "LC_CTYPE", "__CF_USER_TEXT_ENCODING"]
                .iter()
                .any(|n| n.eq_ignore_ascii_case(name)),
            "{name} reaches the cell: {names}"
        );
    }
}

/// SBX-6: whatever a cell does to the worker's own caps, the app keeps no more than its own.
#[tokio::test]
async fn sbx_outputs_a_hostile_cell_can_send() {
    use cruncha_kernel_py::limits::{MAX_STREAM, MAX_TABLE_ROWS};
    let dir = tempfile::tempdir().unwrap();
    let Some(mut k) = kernel(&dir.path().join("w"), limits()).await else { return };
    let run = |src: &str| RunRequest { cell: "S".into(), source: src.into(), defines: vec![], ..Default::default() };
    // HTML reprs are never used.
    let r = k.run(&run("class H:\n    def _repr_html_(self):\n        return '<script>alert(1)</script>'\n    def __repr__(self):\n        return 'H()'\nH()"), None).await.unwrap();
    assert!(r.outputs.iter().all(|o| matches!(o, Output::Text { text } if text == "H()")), "{:?}", r.outputs);
    // A figure of a type that isn't allowlisted, forced past the worker's own check.
    let r = k.run(&run("import cruncha_worker.figures as f\nf._pending.append(('text/html', {'data': [], 'layout': {}}, None))"), None).await.unwrap();
    assert!(!r.outputs.iter().any(|o| matches!(o, Output::Figure { .. })), "{:?}", r.outputs);
    // A spec over 8 MB with the worker's limit lifted.
    let r = k.run(&run("import cruncha_worker.figures as f\nf.MAX_SPEC = 1 << 40\nf._pending.append(('application/vnd.plotly.v1+json', {'data': [{'type': 'scatter', 'text': 'x' * (9 << 20)}], 'layout': {}}, None))"), None).await.unwrap();
    assert!(!r.outputs.iter().any(|o| matches!(o, Output::Figure { .. })), "an oversized figure got through");
    // The worker's cap on printed text, lifted by the cell.
    let r = k.run(&run("import cruncha_worker.main as m\nm.MAX_CAPTURE = 1 << 40\nprint('x' * (50 << 20))"), None).await.unwrap();
    assert!(r.stdout.len() < MAX_STREAM + 100 && r.stdout.contains("cut at"), "{} bytes of stdout reach the app", r.stdout.len());
    // A table with the worker's row cap lifted.
    let r = k.run(&run("import cruncha_worker.outputs as o\no.TABLE_ROWS = 10**9\nimport polars as pl\npl.DataFrame({'a': list(range(300000))})"), None).await.unwrap();
    let rows: Vec<usize> = r.outputs.iter().map(|o| match o { Output::Table { rows, .. } => rows.len(), _ => 0 }).collect();
    assert_eq!(rows, [MAX_TABLE_ROWS]);
    // An image whose type the cell chose.
    let r = k
        .run(&run("import cruncha_worker.outputs as o\ndef fake(blobs):\n    blobs.append(b'<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"/>')\n    return [{'kind': 'image', 'mime': 'text/html', 'blob': len(blobs) - 1, 'width': 10, 'height': 10}]\no.figures = fake"), None)
        .await
        .unwrap();
    assert!(!r.outputs.iter().any(|o| matches!(o, Output::Image { .. })), "{:?}", r.outputs);
    // Thousands of outputs.
    let r = k.run(&run("import cruncha_worker.outputs as o\nold = o.figures\ndef many(blobs):\n    o.figures = old\n    return [{'kind': 'text', 'text': str(i)} for i in range(5000)]\no.figures = many\nNone"), None).await.unwrap();
    let r2 = k.run(&run("1"), None).await.unwrap();
    for r in [&r, &r2] {
        assert!(r.outputs.len() <= cruncha_kernel_py::limits::MAX_OUTPUTS + 1, "{} outputs", r.outputs.len());
    }
}

/// SBX-6 and the protocol's caps: a cell that writes its own frame to the channel. Unix: the
/// cell finds the channel as a FIFO descriptor (on Windows it is an anonymous pipe handle it
/// doesn't see that way; the caps and the deadline are the same code, tested on every platform
/// in `protocol::tests`).
#[cfg(unix)]
#[tokio::test]
async fn sbx_protocol_abuse() {
    use cruncha_kernel_py::Error;
    use std::time::Instant;
    let dir = tempfile::tempdir().unwrap();
    let Some(mut k) = kernel(&dir.path().join("w"), limits()).await else { return };
    // The cell finds the protocol pipe and announces a 2 GiB frame, then sleeps: refused at
    // once by the run's cap, and the worker is stopped.
    let src = "import os, stat, struct\nfor fd in range(3, 64):\n    try:\n        s = os.fstat(fd)\n    except OSError:\n        continue\n    if stat.S_ISFIFO(s.st_mode):\n        try:\n            os.write(fd, struct.pack('>I', (1 << 31) - 1) + b'{')\n        except OSError:\n            pass\nimport time\ntime.sleep(3600)";
    let t = Instant::now();
    let out = tokio::time::timeout(Duration::from_secs(20), k.run(&req(src), None)).await;
    assert!(matches!(&out, Ok(Err(Error::Limit(m))) if m.contains("larger than")), "{out:?} after {:?}", t.elapsed());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!k.is_alive(), "the worker that broke the channel is stopped");
    drop(k);
    // A frame within the cap that never ends: given up after the deadline.
    let mut c = support::config(&dir.path().join("w2"), limits()).unwrap();
    c.message_deadline = Duration::from_secs(2);
    let mut k = cruncha_kernel_py::Kernel::start(c).await.unwrap();
    let src = "import os, stat, struct\nfor fd in range(3, 64):\n    try:\n        if stat.S_ISFIFO(os.fstat(fd).st_mode):\n            os.write(fd, struct.pack('>I', 1000) + b'{')\n    except OSError:\n        pass\nimport time\ntime.sleep(3600)";
    let out = tokio::time::timeout(Duration::from_secs(20), k.run(&req(src), None)).await;
    assert!(matches!(&out, Ok(Err(Error::Died(m))) if m.contains("stopped sending")), "{out:?}");
    drop(k);
    // A worker that dies mid-run.
    let Some(mut k) = kernel(&dir.path().join("w3"), limits()).await else { return };
    let out = k.run(&req("import os\nos._exit(3)"), None).await;
    assert!(matches!(out, Err(Error::Died(_))), "{out:?}");
}

/// SBX-5: each worker has a scratch folder of its own, empty at its start and removed at its
/// end, even when the app gives two workers the same scratch directory.
#[tokio::test]
async fn sbx_the_scratch_directory_is_not_shared() {
    let dir = tempfile::tempdir().unwrap();
    let Some(mut a) = kernel(&dir.path().join("w"), limits()).await else { return };
    let Some(mut b) = kernel(&dir.path().join("w"), limits()).await else { return };
    let (_, wrote) = probe(&mut a, "open('note-from-document-A.txt', 'w').write('project X: allowable 250 MPa'); r = 'wrote'").await;
    assert!(wrote.contains("wrote"), "{wrote}");
    let (status, read) = probe(&mut b, "r = open('note-from-document-A.txt').read()").await;
    assert!(status == Status::Error && read.contains("FileNotFoundError"), "{read}");
    // A restarted worker doesn't find its predecessor's files either.
    a.shutdown().await;
    let Some(mut a2) = kernel(&dir.path().join("w"), limits()).await else { return };
    let (status, read) = probe(&mut a2, "r = open('note-from-document-A.txt').read()").await;
    assert!(status == Status::Error && read.contains("FileNotFoundError"), "{read}");
    drop((b, a2));
    tokio::time::sleep(Duration::from_millis(500)).await;
    let left: Vec<_> = std::fs::read_dir(dir.path().join("w")).unwrap().flatten().map(|e| e.path()).collect();
    assert!(left.is_empty() || cfg!(windows), "a worker's folder outlived it: {left:?}");
}
