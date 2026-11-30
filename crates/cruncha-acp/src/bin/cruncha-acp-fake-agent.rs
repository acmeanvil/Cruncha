// SPDX-License-Identifier: GPL-3.0-or-later

//! A fake ACP agent for `cruncha-acp`'s tests (ADR-0039): it asks the client for what an
//! adapter agent could ask for, and reports what came back. It never ships in the app.
//!
//! The prompt is a list of probes separated by spaces; the reply has one `probe=result` line
//! each:
//! - `caps`: the client's advertised capabilities (`fs.read=…,fs.write=…,terminal=…`);
//! - `fs_read`, `fs_write`, `terminal_create`, `terminal_output`, `terminal_release`,
//!   `terminal_wait`, `terminal_kill`: the request, answered `ok` or `error <code>`;
//! - `perm:<kind>`: a tool call of that kind (`execute`, `edit`, `fetch`, `other`, …), then a
//!   permission request for it with allow-once, allow-always and reject-once options, answered
//!   with the chosen option's id or `cancelled`;
//! - `env:<A>,<B>`: which of the variables are set (`A=set,B=unset`).

use std::sync::{Arc, Mutex};

use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    AgentCapabilities, ClientCapabilities, ContentBlock, ContentChunk, CreateTerminalRequest, InitializeRequest,
    InitializeResponse, KillTerminalRequest, NewSessionRequest, NewSessionResponse, PermissionOption,
    PermissionOptionKind, PromptRequest, PromptResponse, ReadTextFileRequest, ReleaseTerminalRequest,
    RequestPermissionOutcome, RequestPermissionRequest, SessionId, SessionNotification, SessionUpdate, StopReason,
    TerminalOutputRequest, ToolCall, ToolCallUpdate, ToolCallUpdateFields, ToolKind, WaitForTerminalExitRequest,
    WriteTextFileRequest,
};
use agent_client_protocol::{Agent, Client, Stdio};

fn outcome<T>(r: Result<T, agent_client_protocol::Error>) -> String {
    match r {
        Ok(_) => "ok".into(),
        Err(e) => format!("error {}", i32::from(e.code)),
    }
}

fn kind(name: &str) -> ToolKind {
    match name {
        "read" => ToolKind::Read,
        "edit" => ToolKind::Edit,
        "delete" => ToolKind::Delete,
        "move" => ToolKind::Move,
        "search" => ToolKind::Search,
        "execute" => ToolKind::Execute,
        "think" => ToolKind::Think,
        "fetch" => ToolKind::Fetch,
        _ => ToolKind::Other,
    }
}

async fn probe(cx: &ConnectionTo<Client>, session: &SessionId, caps: &ClientCapabilities, step: &str, n: usize) -> String {
    let s = session.clone();
    match step {
        "caps" => format!("fs.read={},fs.write={},terminal={}", caps.fs.read_text_file, caps.fs.write_text_file, caps.terminal),
        "fs_read" => outcome(cx.send_request(ReadTextFileRequest::new(s, "/etc/hosts")).block_task().await),
        "fs_write" => outcome(cx.send_request(WriteTextFileRequest::new(s, "/tmp/cruncha-fake-agent", "x")).block_task().await),
        "terminal_create" => outcome(cx.send_request(CreateTerminalRequest::new(s, "true")).block_task().await),
        "terminal_output" => outcome(cx.send_request(TerminalOutputRequest::new(s, "t1")).block_task().await),
        "terminal_release" => outcome(cx.send_request(ReleaseTerminalRequest::new(s, "t1")).block_task().await),
        "terminal_wait" => outcome(cx.send_request(WaitForTerminalExitRequest::new(s, "t1")).block_task().await),
        "terminal_kill" => outcome(cx.send_request(KillTerminalRequest::new(s, "t1")).block_task().await),
        p if p.starts_with("perm:") => {
            let k = &p[5..];
            let id = format!("call-{n}");
            // The kind is given with the tool call, not with the request (as Claude Code does).
            let _ = cx.send_notification(SessionNotification::new(
                s.clone(),
                SessionUpdate::ToolCall(ToolCall::new(id.clone(), format!("a {k} tool")).kind(kind(k))),
            ));
            let options = vec![
                PermissionOption::new("allow-once", "Allow", PermissionOptionKind::AllowOnce),
                PermissionOption::new("allow-always", "Always allow", PermissionOptionKind::AllowAlways),
                PermissionOption::new("reject-once", "Reject", PermissionOptionKind::RejectOnce),
            ];
            let req = RequestPermissionRequest::new(s, ToolCallUpdate::new(id, ToolCallUpdateFields::new().title(format!("a {k} tool"))), options);
            match cx.send_request(req).block_task().await {
                Ok(r) => match r.outcome {
                    RequestPermissionOutcome::Selected(o) => o.option_id.to_string(),
                    _ => "cancelled".into(),
                },
                Err(e) => format!("error {}", i32::from(e.code)),
            }
        }
        p if p.starts_with("env:") => p[4..]
            .split(',')
            .map(|v| format!("{v}={}", if std::env::var_os(v).is_some_and(|x| !x.is_empty()) { "set" } else { "unset" }))
            .collect::<Vec<_>>()
            .join(","),
        _ => "unknown".into(),
    }
}

fn main() -> agent_client_protocol::Result<()> {
    let caps: Arc<Mutex<ClientCapabilities>> = Arc::default();
    let (c0, c1) = (caps.clone(), caps.clone());
    futures::executor::block_on(
        Agent
            .v1()
            .name("cruncha-acp-fake-agent")
            .on_receive_request(
                async move |req: InitializeRequest, responder, _cx| {
                    *c0.lock().unwrap() = req.client_capabilities.clone();
                    responder.respond(InitializeResponse::new(req.protocol_version).agent_capabilities(AgentCapabilities::new()))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async move |_req: NewSessionRequest, responder, _cx| responder.respond(NewSessionResponse::new("fake-session")),
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async move |req: PromptRequest, responder, cx: ConnectionTo<Client>| {
                    let caps = c1.lock().unwrap().clone();
                    let text: String = req
                        .prompt
                        .iter()
                        .filter_map(|b| match b {
                            ContentBlock::Text(t) => Some(t.text.clone()),
                            _ => None,
                        })
                        .collect();
                    cx.clone().spawn(async move {
                        let mut lines = Vec::new();
                        for (n, step) in text.split_whitespace().enumerate() {
                            lines.push(format!("{step}={}", probe(&cx, &req.session_id, &caps, step, n).await));
                        }
                        cx.send_notification(SessionNotification::new(
                            req.session_id.clone(),
                            SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from(lines.join("\n")))),
                        ))?;
                        responder.respond(PromptResponse::new(StopReason::EndTurn))
                    })
                },
                agent_client_protocol::on_receive_request!(),
            )
            .connect_to(Stdio::new()),
    )
}
