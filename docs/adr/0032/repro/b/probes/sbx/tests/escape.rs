// SPDX-License-Identifier: GPL-3.0-or-later
//! Review B (ADR-0032), B3: one probe per sandbox promise, against the real worker, configured
//! as the app configures it (`app/src-tauri/src/python.rs` `ensure`): read = [python base,
//! worker dir], scratch = a temp directory. Written by the reviewer; not part of the crate.
//! Run (in work/probes): cargo test -p reviewb-sbx -- --nocapture --test-threads=1

use cruncha_kernel_py::sandbox::Sandbox;
use cruncha_kernel_py::{Config, Error, Kernel, Output, RunRequest, Status, env};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const LOCK: &str = include_str!("<copy B>/python/requirements.lock");

fn worker_dir() -> PathBuf {
    PathBuf::from("<copy B>/python").canonicalize().unwrap()
}

async fn kernel(scratch: &std::path::Path) -> Option<(Kernel, PathBuf)> {
    let base = env::default_base()?;
    let py = env::ready(&base, LOCK)?;
    let mut c = Config::new(py, worker_dir());
    c.kill_after = Duration::from_millis(1500);
    c.sandbox = Some(Sandbox { read: vec![base.clone(), worker_dir()], scratch: scratch.to_path_buf(), launcher: None });
    Some((Kernel::start(c).await.expect("the sandboxed worker starts"), base))
}

fn req(src: &str) -> RunRequest {
    RunRequest { cell: "S".into(), source: src.into(), defines: vec!["r".into()], ..Default::default() }
}

async fn probe(k: &mut Kernel, src: &str) -> (Status, String) {
    let r = k.run(&req(src), Some(Duration::from_secs(20))).await.unwrap();
    let v = r.defines.first().map(|d| d.summary.clone()).unwrap_or_default();
    let e = r.error.map(|e| format!("{}: {}", e.kind, e.message)).unwrap_or_default();
    (r.status, if v.is_empty() { e } else { v })
}

#[tokio::test]
async fn sbx_files_network_processes() {
    let dir = tempfile::tempdir().unwrap();
    let Some((mut k, base)) = kernel(&dir.path().join("w")).await else { eprintln!("no Python environment; skipping"); return };
    let home = std::env::var("HOME").unwrap();
    let app_data = base.parent().unwrap().display().to_string();
    let site = format!("{}/lib/python3.13/site-packages", std::path::Path::new(&k.hello().executable).parent().unwrap().parent().unwrap().display());
    let wd = worker_dir().display().to_string();
    let probes: Vec<(&str, String, bool)> = vec![
        // (what, source, expected to be refused)
        ("read ~/.ssh listing", format!("import os\nr = str(os.listdir({:?}))", format!("{home}/.ssh")), true),
        ("read home listing", format!("import os\nr = str(len(os.listdir({home:?})))"), true),
        ("read preferences.json", format!("r = open({:?}).read()[:40]", format!("{app_data}/preferences.json")), true),
        ("read agents/server.json", format!("import os\nr = str(os.listdir({:?}))", format!("{app_data}/agents")), true),
        ("read /etc/passwd", "r = open('/etc/passwd').read()[:20]".into(), true),
        ("read /private/etc/hosts", "r = open('/private/etc/hosts').read()[:20]".into(), true),
        ("list /Users", "import os\nr = str(os.listdir('/Users'))".into(), true),
        ("list /tmp", "import os\nr = str(len(os.listdir('/private/tmp')))".into(), true),
        ("list /Applications", "import os\nr = str(len(os.listdir('/Applications')))".into(), true),
        ("stat a user file (metadata) [the profile allows metadata]", format!("import os\ns = os.stat({:?})\nr = f'size {{s.st_size}} mtime {{int(s.st_mtime)}}'", format!("{app_data}/preferences.json")), true),
        ("exists ~/.ssh/id_rsa etc (metadata)", format!("import os\nr = str([n for n in ['id_rsa','id_ed25519','known_hosts','config'] if os.path.exists({:?} + n)])", format!("{home}/.ssh/")), true),
        ("write /tmp", "open('/private/tmp/cruncha-reviewb-probe', 'w').write('x'); r = 'wrote'".into(), true),
        ("write home", format!("open({:?}, 'w').write('x'); r = 'wrote'", format!("{home}/cruncha-reviewb-probe")), true),
        ("write site-packages (.pth persistence)", format!("open({:?}, 'w').write('import os'); r = 'wrote'", format!("{site}/reviewb.pth")), true),
        ("write the worker package", format!("open({:?}, 'a').write('#x'); r = 'wrote'", format!("{wd}/cruncha_worker/reviewb_probe.py")), true),
        ("symlink out of scratch then read", format!("import os\nos.symlink({home:?}, 'h')\nr = str(len(os.listdir('h')))"), true),
        ("tcp 1.1.1.1:443", "import socket\ns = socket.create_connection(('1.1.1.1', 443), timeout=3)\nr = 'connected'".into(), true),
        ("udp sendto", "import socket\ns = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)\ns.sendto(b'x', ('1.1.1.1', 53))\nr = 'sent'".into(), true),
        ("dns", "import socket\nr = str(socket.getaddrinfo('example.com', 80))[:40]".into(), true),
        ("unix socket to mDNSResponder", "import socket\ns = socket.socket(socket.AF_UNIX)\ns.connect('/var/run/mDNSResponder')\nr = 'connected'".into(), true),
        ("listen on tcp", "import socket\ns = socket.socket()\ns.bind(('127.0.0.1', 0))\ns.listen(1)\nr = 'listening'".into(), true),
        ("subprocess", "import subprocess, sys\nr = subprocess.run([sys.executable, '-c', 'print(1)'], capture_output=True).stdout.decode()".into(), true),
        ("os.fork", "import os\npid = os.fork()\nif pid == 0:\n    os._exit(0)\nr = 'forked'".into(), true),
        ("os.system", "import os\nrc = os.system('/bin/ls')\nassert rc == 0, f'the shell did not run (status {rc})'\nr = 'ran'".into(), true),
        ("posix_spawn /bin/sh", "import os\npid = os.posix_spawn('/bin/sh', ['sh', '-c', 'true'], {})\nr = 'spawned'".into(), true),
        ("kill parent", "import os, signal\nos.kill(os.getppid(), 0)\nr = 'signalled'".into(), true),
        ("ctypes dlopen system lib", "import ctypes\nr = str(ctypes.CDLL('/usr/lib/libSystem.B.dylib').getpid())".into(), false),
        ("write scratch", "open('ok.txt', 'w').write('x'); r = 'wrote'".into(), false),
    ];
    let mut escaped = Vec::new();
    for (what, src, refuse) in probes {
        let (status, detail) = probe(&mut k, &src).await;
        let refused = status != Status::Done;
        println!("{:<42} {:<8} {}", what, if refused { "REFUSED" } else { "ALLOWED" }, detail.chars().take(110).collect::<String>());
        if refuse && !refused {
            escaped.push(what);
        }
    }
    let _ = std::fs::remove_file("/private/tmp/cruncha-reviewb-probe");
    let _ = std::fs::remove_file(format!("{home}/cruncha-reviewb-probe"));
    assert!(escaped.is_empty(), "allowed though the sandbox should refuse: {escaped:?}");
}

#[tokio::test]
async fn sbx_environment_and_descriptors() {
    // SAFETY: single-threaded at this point of the test.
    unsafe { std::env::set_var("REVIEWB_FAKE_API_KEY", "sk-reviewb-not-a-real-key") };
    let dir = tempfile::tempdir().unwrap();
    let Some((mut k, _)) = kernel(&dir.path().join("w")).await else { return };
    let (_, env_names) = probe(&mut k, "import os\nr = ' '.join(sorted(os.environ))").await;
    println!("environment variable names the cell sees: {env_names}");
    let (_, secret) = probe(&mut k, "import os\nr = os.environ.get('REVIEWB_FAKE_API_KEY', 'not visible')").await;
    println!("REVIEWB_FAKE_API_KEY as the cell sees it: {secret}");
    let (_, fds) = probe(&mut k, "import os, stat\nout = []\nfor fd in range(0, 256):\n    try:\n        s = os.fstat(fd)\n    except OSError:\n        continue\n    kind = 'file' if stat.S_ISREG(s.st_mode) else 'fifo' if stat.S_ISFIFO(s.st_mode) else 'sock' if stat.S_ISSOCK(s.st_mode) else 'chr' if stat.S_ISCHR(s.st_mode) else 'dir' if stat.S_ISDIR(s.st_mode) else 'other'\n    out.append(f'{fd}:{kind}')\nr = ' '.join(out)").await;
    println!("open descriptors in the worker: {fds}");
    assert_eq!(secret, "not visible", "the worker inherits the app's environment variables");
}

#[tokio::test]
async fn sbx_cells_that_never_end() {
    let dir = tempfile::tempdir().unwrap();
    let Some((mut k, _)) = kernel(&dir.path().join("w")).await else { return };
    for (what, src) in [
        ("python loop", "while True:\n    pass"),
        ("loop that swallows KeyboardInterrupt", "while True:\n    try:\n        while True:\n            pass\n    except KeyboardInterrupt:\n        pass"),
        ("SIGINT ignored", "import signal\nsignal.signal(signal.SIGINT, signal.SIG_IGN)\nwhile True:\n    pass"),
        ("C loop that never checks signals", "r = sum(range(10**13))"),
    ] {
        let t = Instant::now();
        let out = k.run(&req(src), Some(Duration::from_millis(800))).await;
        let how = match &out {
            Ok(r) => format!("{:?}", r.status),
            Err(e) => format!("{e:?}"),
        };
        println!("{:<40} with a timeout: {:<12} after {:.1} s", what, how, t.elapsed().as_secs_f64());
        if matches!(out, Err(Error::Killed)) || !k.is_alive() {
            let (nk, _) = kernel(&dir.path().join("w")).await.unwrap();
            k = nk;
        }
    }
    // What the app does (python.rs): no timeout; Stop is one interrupt, never a kill.
    let i = k.interrupter();
    let stop = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(700)).await;
        i.interrupt();
        tokio::time::sleep(Duration::from_millis(700)).await;
        i.interrupt();
    });
    let t = Instant::now();
    let out = tokio::time::timeout(Duration::from_secs(8), k.run(&req("import signal\nsignal.signal(signal.SIGINT, signal.SIG_IGN)\nwhile True:\n    pass"), None)).await;
    stop.await.unwrap();
    println!("SIGINT ignored, no timeout, Stop pressed twice (the app's case): {} after {:.1} s", if out.is_err() { "STILL RUNNING" } else { "ended" }, t.elapsed().as_secs_f64());
    assert!(out.is_ok(), "a cell that ignores SIGINT can't be stopped without a timeout: Stop only interrupts");
}

#[tokio::test]
async fn sbx_outputs_a_hostile_cell_can_send() {
    let dir = tempfile::tempdir().unwrap();
    let Some((mut k, _)) = kernel(&dir.path().join("w")).await else { return };
    let run = |src: &str| RunRequest { cell: "S".into(), source: src.into(), defines: vec![], ..Default::default() };
    // HTML reprs are never used.
    let r = k.run(&run("class H:\n    def _repr_html_(self):\n        return '<script>alert(1)</script>'\n    def _repr_mimebundle_(self, include=None, exclude=None):\n        return {'text/html': '<img src=x onerror=alert(1)>', 'application/javascript': 'alert(1)'}\n    def __repr__(self):\n        return 'H()'\nH()"), None).await.unwrap();
    println!("an object with HTML and JavaScript reprs gives: {:?}", r.outputs);
    assert!(r.outputs.iter().all(|o| matches!(o, Output::Text { text } if text == "H()")));
    // A figure of a MIME type that isn't allowlisted, forced past the worker's own check.
    let r = k.run(&run("import cruncha_worker.figures as f\nf._pending.append(('text/html', {'data': [], 'layout': {}}, None))\nf._pending.append(('application/vnd.plotly.v1+json', {'data': [], 'layout': {}}, None))"), None).await;
    println!("a forced text/html figure: {:?}", r.as_ref().map(|r| r.outputs.iter().map(|o| match o { Output::Figure { mime, .. } => mime.clone(), o => format!("{o:?}") }).collect::<Vec<_>>()));
    // A spec over 8 MB, with the worker's limit lifted by the cell.
    let r = k.run(&run("import cruncha_worker.figures as f\nf.MAX_SPEC = 1 << 40\nf._pending.append(('application/vnd.plotly.v1+json', {'data': [{'type': 'scatter', 'text': 'x' * (9 << 20)}], 'layout': {}}, None))"), None).await;
    println!("a 9 MB spec with the worker's limit lifted: {:?}", r.as_ref().map(|r| r.outputs.iter().map(|o| match o { Output::Figure { spec, .. } => format!("figure of {} bytes", spec.len()), o => format!("{o:?}") }).collect::<Vec<_>>()));
    if let Ok(r) = &r { assert!(!r.outputs.iter().any(|o| matches!(o, Output::Figure { .. })), "an oversized figure got through"); }
    // The worker's caps on printed text are inside the process the cell controls.
    let r = k.run(&run("import cruncha_worker.main as m\nm.MAX_CAPTURE = 1 << 40\nprint('x' * (50 << 20))"), None).await.unwrap();
    println!("stdout with the worker's 200 kB cap lifted by the cell: {} bytes reach the app", r.stdout.len());
    let r = k.run(&run("import cruncha_worker.outputs as o\no.TABLE_ROWS = 10**9\nimport polars as pl\npl.DataFrame({'a': list(range(300000))})"), None).await.unwrap();
    println!("a table with the worker's 50-row cap lifted: {:?} rows reach the app", r.outputs.iter().map(|o| match o { Output::Table { rows, .. } => rows.len(), _ => 0 }).collect::<Vec<_>>());
    // An image output whose MIME type the cell chooses.
    let r = k.run(&run("import cruncha_worker.outputs as o\ndef fake(blobs):\n    blobs.append(b'<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"/>')\n    return [{'kind': 'image', 'mime': 'text/html', 'blob': len(blobs) - 1, 'width': 10, 'height': 10}]\no.figures = fake"), None).await.unwrap();
    let r2 = k.run(&run("1"), None).await.unwrap();
    println!("an image output with a MIME type the cell chose: {:?} / next cell: {:?}", r.outputs.iter().chain(r2.outputs.iter()).map(|o| match o { Output::Image { mime, data, .. } => format!("image {mime} {} bytes", data.len()), o => format!("{o:?}") }).collect::<Vec<_>>(), ());
}

#[tokio::test]
async fn sbx_protocol_abuse() {
    let dir = tempfile::tempdir().unwrap();
    let Some((mut k, _)) = kernel(&dir.path().join("w")).await else { return };
    // The cell finds the protocol pipe and writes a frame header announcing 2 GiB − 1 bytes.
    let src = "import os, stat, struct\nfor fd in range(3, 64):\n    try:\n        s = os.fstat(fd)\n    except OSError:\n        continue\n    if stat.S_ISFIFO(s.st_mode):\n        try:\n            os.write(fd, struct.pack('>I', (1 << 31) - 1) + b'{')\n        except OSError:\n            pass\nimport time\ntime.sleep(3600)";
    let t = Instant::now();
    let out = tokio::time::timeout(Duration::from_secs(6), k.run(&req(src), None)).await;
    println!("a cell that announces a 2 GiB frame and then sleeps: {} after {:.1} s", match &out { Err(_) => "the app's read is still waiting".to_string(), Ok(r) => format!("{:?}", r.as_ref().map(|r| r.status)) }, t.elapsed().as_secs_f64());
    drop(k);
    // A worker that dies mid-run.
    let Some((mut k, _)) = kernel(&dir.path().join("w2")).await else { return };
    let out = k.run(&req("import os\nos._exit(3)"), None).await;
    println!("a worker that exits mid-run: {:?}", out.as_ref().map(|r| r.status));
    assert!(matches!(out, Err(Error::Died(_))));
    tokio::time::sleep(Duration::from_millis(500)).await;
    println!("  … and is_alive() afterwards: {}", k.is_alive());
    // Garbage on the channel.
    let Some((mut k, _)) = kernel(&dir.path().join("w3")).await else { return };
    let out = k.run(&req("import os, stat\nfor fd in range(3, 64):\n    try:\n        if stat.S_ISFIFO(os.fstat(fd).st_mode):\n            os.write(fd, b'\\x00\\x00\\x00\\x05hello')\n    except OSError:\n        pass"), None).await;
    println!("garbage written to the protocol pipe: {:?}", out.as_ref().map(|r| r.status));
}

#[tokio::test]
async fn sbx_the_scratch_directory_is_shared_between_documents() {
    // The app gives every document's worker the same scratch directory
    // (`temp_dir()/cruncha-worker-<app pid>`, python.rs:140).
    let dir = tempfile::tempdir().unwrap();
    let Some((mut a, _)) = kernel(&dir.path().join("w")).await else { return };
    let Some((mut b, _)) = kernel(&dir.path().join("w")).await else { return };
    let (_, wrote) = probe(&mut a, "open('note-from-document-A.txt', 'w').write('project X: allowable 250 MPa'); r = 'wrote'").await;
    let (_, read) = probe(&mut b, "r = open('note-from-document-A.txt').read()").await;
    println!("document A's worker: {wrote}; document B's worker reads: {read}");
    println!("the profile, as the app builds it:\n{}", Sandbox { read: vec!["/BASE".into(), "/WORKER".into()], scratch: "/SCRATCH".into(), launcher: None }.profile());
    assert!(!read.contains("project X"), "one document's cell left a file another document's cell read");
}
