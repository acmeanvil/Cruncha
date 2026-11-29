// SPDX-License-Identifier: GPL-3.0-or-later
//! Review B (ADR-0032), B4: the HTTP guard, probed with raw requests (exact Host, Origin and
//! Authorization headers). Written by the reviewer; not part of the crate.
//! Run: cargo test -p cruncha-mcp --test reviewb_guard -- --nocapture

use cruncha_mcp::{Backend, CellChange, DocSnapshot, Edit, ProposalInfo, VersionInfo};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Clone)]
struct Fake;
impl Backend for Fake {
    async fn snapshot(&self, _wait: bool) -> Result<DocSnapshot, String> { Ok(DocSnapshot { name: "secret-doc".into(), ..Default::default() }) }
    async fn history(&self) -> Result<Vec<VersionInfo>, String> { Ok(vec![]) }
    async fn diff(&self, _f: u64, _t: u64) -> Result<Vec<CellChange>, String> { Ok(vec![]) }
    async fn propose(&self, _b: Option<u64>, _m: String, _e: Vec<Edit>) -> Result<ProposalInfo, String> { Err("no".into()) }
    async fn proposals(&self) -> Result<Vec<ProposalInfo>, String> { Ok(vec![]) }
    async fn withdraw(&self, _id: String) -> Result<ProposalInfo, String> { Err("no".into()) }
}

/// One raw HTTP/1.1 request to the server; returns the status line and body.
async fn raw(port: u16, method: &str, path: &str, headers: &[(&str, String)], body: &str) -> (u16, String) {
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()));
    s.write_all(req.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    let _ = tokio::time::timeout(std::time::Duration::from_secs(3), s.read_to_end(&mut out)).await;
    let text = String::from_utf8_lossy(&out).into_owned();
    let status = text.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    (status, text)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_guard_under_raw_requests() {
    let server = cruncha_mcp::http::serve(Fake).await.unwrap();
    let port = server.port;
    let ok_host = format!("127.0.0.1:{port}");
    let bearer = format!("Bearer {}", server.token);
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"probe","version":"0"}}}"#;
    let json = ("Content-Type", "application/json".to_string());
    let accept = ("Accept", "application/json, text/event-stream".to_string());
    let cases: Vec<(&str, Vec<(&str, String)>, bool)> = vec![
        // (what, headers, should be let in)
        ("right host and token", vec![("Host", ok_host.clone()), ("Authorization", bearer.clone())], true),
        ("no token", vec![("Host", ok_host.clone())], false),
        ("wrong token", vec![("Host", ok_host.clone()), ("Authorization", "Bearer 0000".into())], false),
        ("token prefix only", vec![("Host", ok_host.clone()), ("Authorization", format!("Bearer {}", &server.token[..32]))], false),
        ("token as Basic", vec![("Host", ok_host.clone()), ("Authorization", format!("Basic {}", server.token))], false),
        ("token in the query, none in the header", vec![("Host", ok_host.clone())], false),
        ("a rebinding host name", vec![("Host", format!("evil.example:{port}")), ("Authorization", bearer.clone())], false),
        ("host without the port", vec![("Host", "127.0.0.1".into()), ("Authorization", bearer.clone())], false),
        ("host with a trailing dot", vec![("Host", format!("localhost.:{port}")), ("Authorization", bearer.clone())], false),
        ("no Host header", vec![("Authorization", bearer.clone())], false),
        ("two Host headers, the second hostile", vec![("Host", ok_host.clone()), ("Host", format!("evil.example:{port}")), ("Authorization", bearer.clone())], false),
        ("two Host headers, the first hostile", vec![("Host", format!("evil.example:{port}")), ("Host", ok_host.clone()), ("Authorization", bearer.clone())], false),
        ("Origin: a web page", vec![("Host", ok_host.clone()), ("Authorization", bearer.clone()), ("Origin", "https://evil.example".into())], false),
        ("Origin: null", vec![("Host", ok_host.clone()), ("Authorization", bearer.clone()), ("Origin", "null".into())], false),
        ("Origin: the server itself", vec![("Host", ok_host.clone()), ("Authorization", bearer.clone()), ("Origin", format!("http://127.0.0.1:{port}"))], false),
    ];
    let mut wrong = Vec::new();
    for (what, mut headers, allow) in cases {
        headers.push(json.clone());
        headers.push(accept.clone());
        let path = if what.starts_with("token in the query") { format!("/mcp?token={}&authorization=Bearer%20{}", server.token, server.token) } else { "/mcp".to_string() };
        let (status, text) = raw(port, "POST", &path, &headers, init).await;
        let let_in = status == 200;
        println!("{:<44} -> {} {}", what, status, if text.contains("secret-doc") { "(leaks the document)" } else { "" });
        if let_in != allow {
            wrong.push(what);
        }
    }
    // Other paths and methods are behind the guard too.
    for (m, p) in [("GET", "/"), ("GET", "/mcp"), ("OPTIONS", "/mcp"), ("DELETE", "/mcp"), ("GET", "/mcp/../")] {
        let (status, _) = raw(port, m, p, &[("Host", ok_host.clone())], "").await;
        println!("{m} {p} without a token -> {status}");
        if status != 401 { wrong.push("an unguarded path or method"); }
    }
    // It listens on loopback only.
    let ext = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| { s.connect("8.8.8.8:80")?; s.local_addr() }).ok().map(|a| a.ip());
    if let Some(ip) = ext {
        let reach = tokio::time::timeout(std::time::Duration::from_secs(2), tokio::net::TcpStream::connect((ip, port))).await;
        let open = matches!(reach, Ok(Ok(_)));
        println!("connect to {ip}:{port} (this machine's LAN address): {}", if open { "ACCEPTED" } else { "refused" });
        if open { wrong.push("reachable on the LAN address"); }
    }
    println!("token: {} hex characters", server.token.len());
    server.stop();
    assert!(wrong.is_empty(), "guard decisions that differ from the promise: {wrong:?}");
}
