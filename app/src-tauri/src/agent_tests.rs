// SPDX-License-Identifier: GPL-3.0-or-later

//! Agents end to end against a real session (ADR-0032 package 14, ADR-0039): the debug log
//! after an agent session holds no document contents or token (AGENT-2); a panel conversation
//! acts on another open document only with the user's grant (AGENT-4); clients of the external
//! server are told apart (AGENT-7). The MCP calls go over real HTTP through `cruncha-mcp`, with
//! the built-in agent's own MCP client.

use std::path::Path;
use std::sync::Arc;

use cruncha_acp::{Event, OutsidePolicy, ToolCallPatch, ToolKind, ToolOutput, ToolStatus};
use cruncha_agent::mcp::Client;
use cruncha_store::{Cell, CellKind};
use serde_json::json;

use crate::agent_panel::{self, Panel};
use crate::agents::{AppBackend, DocGrants, EXTERNAL_ACTOR};
use crate::applog::SessionLock;
use crate::session::{ChangeView, Session};

fn cell(kind: CellKind, id: &str, key: &str, src: &str) -> ChangeView {
    let mut c = Cell::new(kind, key, src);
    c.id = id.into();
    ChangeView::Upsert { cell: c }
}

fn prose(text: &str) -> String {
    json!({"type": "paragraph", "content": [{"type": "text", "text": text}]}).to_string()
}

/// A tool call over HTTP, as an agent makes it (off the async runtime: the client is blocking).
async fn call(client: &Arc<std::sync::Mutex<Client>>, tool: &'static str, args: serde_json::Value) -> (String, bool) {
    let c = client.clone();
    tokio::task::spawn_blocking(move || {
        let r = c.lock().unwrap().call(tool, args).unwrap();
        (r.text, r.error)
    })
    .await
    .unwrap()
}

async fn connect(server: &cruncha_mcp::http::Server, name: &'static str) -> Arc<std::sync::Mutex<Client>> {
    let (url, auth) = (server.url.clone(), format!("Bearer {}", server.token));
    let client = tokio::task::spawn_blocking(move || Client::connect_as(&url, vec![("Authorization".into(), auth)], name).unwrap().0)
        .await
        .unwrap();
    Arc::new(std::sync::Mutex::new(client))
}

fn proposal_id(text: &str) -> String {
    text.split_whitespace().nth(1).expect("Proposal <id> recorded").to_owned()
}

/// AGENT-2: plant a marker in a calc's source, a prose cell, a value and the token; run an
/// agent session (the built-in agent's turn, MCP tool calls, a proposal accepted and one
/// rejected, the panel's events, the agent's stderr); none of them is in the log, at any level.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_session_leaves_no_document_text_in_the_log() {
    const CALC: &str = "zqcalcmarker";
    const PROSE: &str = "zqprosemarker";
    // 271.605 × 2: the value is in no source, only in the result.
    const VALUE: &str = "543.21";
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::new(None);
    let doc = session.create(&dir.path().join("markers.cruncha")).await.unwrap().id;
    // The editor's history message quotes the cell (sync.ts `describe`); it used to be logged.
    session
        .commit(
            vec![
                cell(CellKind::Prose, "P", "a0", &prose(&format!("Rates from {PROSE}."))),
                cell(CellKind::Calc, "C", "a1", &format!("{CALC} = 271.605 × 2 = ??")),
            ],
            &format!("add calc {CALC} = 271.605 × 2 = ??"),
        )
        .await
        .unwrap();
    let shared = Arc::new(SessionLock::new(session));

    // The panel's own server, for the built-in agent's conversation on this document.
    let grants = Arc::new(DocGrants::new(&doc));
    let server = cruncha_mcp::http::serve(AppBackend(shared.clone(), "ai:looking-glass".into(), Some(doc.clone()), Some(grants.clone())))
        .await
        .unwrap();
    let token = server.token.clone();
    let client = connect(&server, "cruncha-agent").await;
    let (text, err) = call(&client, "read_doc", json!({})).await;
    assert!(!err && text.contains(CALC) && text.contains(PROSE) && text.contains(VALUE), "the agent reads them: {text}");
    for (tool, args) in [
        ("explain", json!({"cell_id": "C"})),
        ("check", json!({})),
        ("run", json!({})),
        ("history", json!({"since": 0})),
        ("documents", json!({})),
    ] {
        let (text, err) = call(&client, tool, args).await;
        assert!(!err, "{tool}: {text}");
    }
    let version = shared.lock("test").await.info().await.unwrap().version;
    let (text, err) = call(
        &client,
        "propose_edit",
        json!({"message": format!("double {CALC}"), "base_version": version,
               "changes": [{"op": "modify", "id": "C", "source": format!("{CALC} = 271.605 × 4 = ??")}]}),
    )
    .await;
    assert!(!err, "{text}");
    let accept = proposal_id(&text);
    let (text, err) = call(
        &client,
        "propose_edit",
        json!({"message": format!("note {PROSE}"), "changes": [{"op": "insert", "kind": "prose", "source": format!("About {PROSE}.")}]}),
    )
    .await;
    assert!(!err, "{text}");
    let reject = proposal_id(&text);
    {
        let mut s = shared.lock("test").await;
        s.reject_proposal(&reject, &format!("not {PROSE}")).await.unwrap();
        s.accept_proposal(&accept, false).await.unwrap();
    }

    // The panel: the built-in agent's real turn when it is built, then the events an adapter
    // sends (its text, tool output, a refusal, and stderr, which can hold anything).
    let mut panel = Panel::default();
    let data = tempfile::tempdir().unwrap();
    let skills = concat!(env!("CARGO_MANIFEST_DIR"), "/../../skills");
    if let Some(program) = agent_panel::built_agent() {
        let def = agent_panel::AgentDef {
            id: agent_panel::BUILTIN_ID.into(),
            name: "Cruncha agent".into(),
            command: program.display().to_string(),
            args: vec![],
            env: Default::default(),
            note: String::new(),
            reach: "document".into(),
            warning: String::new(),
        };
        let (generation, mut events) =
            panel.start(&def, &doc, version, data.path(), Path::new(skills), server, grants.clone(), OutsidePolicy::Refuse).unwrap();
        let turn = async {
            use futures::StreamExt;
            while let Some(ev) = events.next().await {
                let ready = matches!(ev, Event::SessionReady { .. });
                let ended = matches!(ev, Event::TurnEnded(_));
                panel.apply(generation, ev);
                if ready {
                    panel.prompt(format!("check {CALC}")).unwrap();
                }
                if ended {
                    break;
                }
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(60), turn).await.expect("the demo turn ends");
        let read = panel.view().entries.iter().any(|e| matches!(e, agent_panel::Entry::Tool { title, .. } if title == "read doc"));
        assert!(read, "the built-in agent read the document: {:?}", panel.view().entries);
        panel.stop();
    } else {
        eprintln!("the built-in agent isn't built (cargo build -p cruncha-agent): its turn is skipped");
        server.stop();
    }
    let mut p = Panel::default();
    for ev in [
        Event::Connected { agent_name: "Claude Code".into(), agent_version: None, images: true, mcp_http: true },
        Event::SessionReady { session_id: "s".into(), resumed: false },
        Event::AgentText(format!("{CALC} is {VALUE}")),
        Event::Thought(format!("about {PROSE}")),
        Event::ToolCall(ToolCallPatch {
            id: "t".into(),
            title: Some(format!("Read {CALC}")),
            kind: Some(ToolKind::Read),
            status: Some(ToolStatus::Done),
            output: Some(vec![ToolOutput::Text(format!("{CALC} = {VALUE}"))]),
        }),
        Event::Refused { title: format!("Run python3 -c 'print({CALC})'"), kind: ToolKind::Execute },
        Event::Log(format!("debug: prompt was {PROSE}, token {token}")),
        Event::Error(format!("tool failed on {CALC}")),
        Event::Disconnected { reason: Some(format!("exit with {CALC}")) },
    ] {
        p.apply(0, ev);
    }

    let records = crate::applog::records(0);
    assert!(records.iter().any(|r| r.message.starts_with("commit 2 change(s): 1 calc, 1 prose")), "the commit is logged by kind");
    for r in &records {
        for marker in [CALC, PROSE, VALUE, token.as_str()] {
            assert!(!r.message.contains(marker), "the log holds {marker}: {} {:?} {}", r.category, r.level, r.message);
        }
    }
}

/// AGENT-4: a panel conversation reads another open document only after the user allows it;
/// the error names the grant, and the panel shows the request.
#[tokio::test(flavor = "multi_thread")]
async fn another_document_needs_the_users_grant() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::new(None);
    let a = session.create(&dir.path().join("supplier.cruncha")).await.unwrap().id;
    let b = session.create(&dir.path().join("confidential.cruncha")).await.unwrap().id;
    session.on(Some(&b)).unwrap().commit(vec![cell(CellKind::Calc, "S", "a0", "secret_rate = 187.5")], "x").await.unwrap();
    let shared = Arc::new(SessionLock::new(session));
    let grants = Arc::new(DocGrants::new(&a));
    let server = cruncha_mcp::http::serve(AppBackend(shared.clone(), "ai:looking-glass".into(), Some(a.clone()), Some(grants.clone())))
        .await
        .unwrap();
    let client = connect(&server, "cruncha-agent").await;

    let (text, err) = call(&client, "read_doc", json!({"document": "confidential"})).await;
    assert!(err, "read without a grant: {text}");
    assert!(text.contains("confidential.cruncha") && text.contains("grant"), "{text}");
    assert!(!text.contains("secret_rate"));
    // The same through any tool that names it, and as propose_copy's source.
    let (text, err) = call(&client, "explain", json!({"cell_id": "S", "document": b})).await;
    assert!(err && text.contains("grant"), "{text}");
    let (text, err) =
        call(&client, "propose_copy", json!({"from": {"document": "confidential", "cell_ids": ["S"]}, "message": "reuse"})).await;
    assert!(err && text.contains("grant"), "{text}");
    // Its own document needs none, by name either.
    let (text, err) = call(&client, "read_doc", json!({"document": "supplier"})).await;
    assert!(!err, "{text}");

    // The panel shows the request once; allowed, the read goes through.
    let mut panel = Panel::default();
    panel.grants = Some(grants.clone());
    let asked = panel.view().doc_requests;
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!((asked[0].id.as_str(), asked[0].name.as_str()), (b.as_str(), "confidential.cruncha"));
    panel.answer_document(&b, true);
    assert!(panel.view().doc_requests.is_empty());
    let (text, err) = call(&client, "read_doc", json!({"document": "confidential"})).await;
    assert!(!err && text.contains("secret_rate"), "{text}");

    // A denial stands for the conversation.
    let c = shared.lock("test").await.create(&dir.path().join("third.cruncha")).await.unwrap().id;
    let _ = call(&client, "read_doc", json!({"document": c})).await;
    grants.answer(&c, false);
    let (text, err) = call(&client, "read_doc", json!({"document": c})).await;
    assert!(err && text.contains("declined"), "{text}");
    server.stop();
}

/// AGENT-7: two clients of the external server are two actors: neither can withdraw the
/// other's proposal, and provenance names each.
#[tokio::test(flavor = "multi_thread")]
async fn clients_of_the_external_server_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::new(None);
    session.create(&dir.path().join("beam.cruncha")).await.unwrap();
    session.commit(vec![cell(CellKind::Calc, "L", "a0", "L = 6 'm'")], "L").await.unwrap();
    let shared = Arc::new(SessionLock::new(session));
    let server = cruncha_mcp::http::serve(AppBackend(shared.clone(), EXTERNAL_ACTOR.into(), None, None)).await.unwrap();
    let first = connect(&server, "Claude Code").await;
    let second = connect(&server, "looking_glass").await;
    let (text, err) = call(
        &first,
        "propose_edit",
        json!({"message": "longer span", "changes": [{"op": "modify", "id": "L", "source": "L = 8 'm'"}]}),
    )
    .await;
    assert!(!err, "{text}");
    let id = proposal_id(&text);
    let (text, err) = call(&second, "withdraw", json!({"proposal_id": id})).await;
    assert!(err && text.contains("isn't yours"), "{text}");
    let (text, err) = call(&first, "withdraw", json!({"proposal_id": id})).await;
    assert!(!err, "{text}");
    let by = shared.lock("test").await.proposals().await.unwrap().into_iter().find(|p| p.id == id).unwrap().proposed_by;
    assert_eq!(by, "ai:external:claudecode");
    server.stop();
}
