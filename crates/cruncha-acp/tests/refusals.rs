// SPDX-License-Identifier: GPL-3.0-or-later

//! What the client refuses an agent (ADR-0039), against a fake ACP agent that asks for each
//! thing (`src/bin/cruncha-acp-fake-agent.rs`): no file system or terminal, whether advertised
//! or not; actions outside the document refused without a prompt by default, and asked without
//! "always" when allowed; removed variables never reach the agent.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use cruncha_acp::{AgentSpec, Command, Event, OutsidePolicy, PermissionKind, ToolKind};
use futures::StreamExt;

/// What a turn produced: the reply's `probe=result` lines, the prompts shown and the refusals.
#[derive(Default)]
struct Turn {
    results: BTreeMap<String, String>,
    prompts: Vec<(String, Vec<(String, PermissionKind)>)>,
    refused: Vec<(String, ToolKind)>,
}

fn run(spec: AgentSpec, prompt: &str, mut answer: impl FnMut(&str) -> Option<String>) -> Turn {
    let dir = tempfile::tempdir().unwrap();
    let (handle, mut events) = cruncha_acp::connect(AgentSpec {
        name: "fake".into(),
        command: env!("CARGO_BIN_EXE_cruncha-acp-fake-agent").into(),
        cwd: dir.path().to_owned(),
        ..spec
    });
    let start = Instant::now();
    let mut turn = Turn::default();
    let mut text = String::new();
    futures::executor::block_on(async {
        while let Some(ev) = events.next().await {
            assert!(start.elapsed() < Duration::from_secs(30), "timed out");
            match ev {
                Event::SessionReady { .. } => assert!(handle.send(Command::Prompt(prompt.into()))),
                Event::AgentText(t) => text.push_str(&t),
                Event::Permission(mut p) => {
                    turn.prompts.push((p.title.clone(), p.options.iter().map(|o| (o.id.clone(), o.kind)).collect()));
                    let choice = answer(&p.title);
                    p.reply.answer(choice);
                }
                Event::Refused { title, kind } => turn.refused.push((title, kind)),
                Event::TurnEnded(_) => break,
                Event::Disconnected { reason } => panic!("disconnected: {reason:?}"),
                Event::Error(e) => panic!("error: {e}"),
                _ => {}
            }
        }
    });
    for line in text.lines() {
        let (k, v) = line.split_once('=').unwrap();
        turn.results.insert(k.into(), v.into());
    }
    turn
}

#[test]
fn every_file_system_and_terminal_request_is_refused() {
    let probes = "caps fs_read fs_write terminal_create terminal_output terminal_release terminal_wait terminal_kill";
    let t = run(AgentSpec::default(), probes, |_| None);
    assert_eq!(t.results["caps"], "fs.read=false,fs.write=false,terminal=false", "nothing is advertised");
    for p in probes.split_whitespace().skip(1) {
        // -32601: Method not found, from Cruncha's own handler (ADR-0039), not a default.
        assert_eq!(t.results[p], "error -32601", "{p} was not refused");
    }
    assert!(t.prompts.is_empty() && t.refused.is_empty());
}

#[test]
fn actions_outside_the_document_are_refused_without_a_prompt() {
    // AGENT-1: with the default policy, an agent's request to run a command, change a file or
    // fetch a page is answered "reject" at once; the user sees a notice, never a prompt.
    let t = run(AgentSpec::default(), "perm:execute perm:edit perm:delete perm:move perm:fetch perm:other", |title| {
        assert_eq!(title, "a other tool", "only the tool inside the document is asked about");
        Some("allow-once".into())
    });
    for k in ["execute", "edit", "delete", "move", "fetch"] {
        assert_eq!(t.results[&format!("perm:{k}")], "reject-once", "{k}");
    }
    assert_eq!(
        t.refused,
        vec![
            ("a execute tool".to_string(), ToolKind::Execute),
            ("a edit tool".into(), ToolKind::Edit),
            ("a delete tool".into(), ToolKind::Delete),
            ("a move tool".into(), ToolKind::Move),
            ("a fetch tool".into(), ToolKind::Fetch),
        ]
    );
    // A tool inside the document (Cruncha's MCP tools are "other") is asked about as before,
    // "always" included.
    assert_eq!(t.results["perm:other"], "allow-once");
    assert_eq!(t.prompts.len(), 1);
    assert!(t.prompts[0].1.iter().any(|(_, k)| *k == PermissionKind::AllowAlways));
}

#[test]
fn when_allowed_outside_actions_are_asked_once_each() {
    let spec = AgentSpec { outside: OutsidePolicy::Ask, ..Default::default() };
    let t = run(spec, "perm:execute", |_| Some("allow-once".into()));
    assert!(t.refused.is_empty());
    assert_eq!(t.prompts.len(), 1);
    let kinds: Vec<PermissionKind> = t.prompts[0].1.iter().map(|(_, k)| *k).collect();
    assert_eq!(kinds, [PermissionKind::AllowOnce, PermissionKind::RejectOnce], "no \"always\" answers");
    assert_eq!(t.results["perm:execute"], "allow-once");
}

#[test]
fn removed_variables_never_reach_the_agent() {
    // The variables are set in this test's own environment, which the agent inherits; nothing
    // else in this file reads or sets them.
    unsafe {
        std::env::set_var("CRUNCHA_TEST_OTHER_KEY", "sk-other-provider");
        std::env::set_var("CRUNCHA_TEST_KEPT", "1");
    }
    let spec = AgentSpec {
        env: BTreeMap::from([("CRUNCHA_TEST_OWN_KEY".to_string(), "sk-own".to_string())]),
        env_remove: vec!["CRUNCHA_TEST_OTHER_KEY".into(), "CRUNCHA_TEST_OWN_KEY".into()],
        ..Default::default()
    };
    let t = run(spec, "env:CRUNCHA_TEST_OTHER_KEY,CRUNCHA_TEST_KEPT,CRUNCHA_TEST_OWN_KEY", |_| None);
    assert_eq!(
        t.results["env:CRUNCHA_TEST_OTHER_KEY,CRUNCHA_TEST_KEPT,CRUNCHA_TEST_OWN_KEY"],
        "CRUNCHA_TEST_OTHER_KEY=unset,CRUNCHA_TEST_KEPT=set,CRUNCHA_TEST_OWN_KEY=set",
        "the other key is removed, the agent's own key (set by the spec) kept"
    );
}
