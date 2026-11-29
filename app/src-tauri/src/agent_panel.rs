// SPDX-License-Identifier: GPL-3.0-or-later

//! The agent panel (ADR-0009): an ACP agent (Claude Code, Codex, Gemini CLI, …) working on
//! the open document, in the app. The UX follows looking_glass: streaming replies, thoughts,
//! tool cards, a plan, permission prompts, the agent's model and mode menus, token usage.
//!
//! - The agent reaches the document only through `cruncha-mcp`; the session gets it in
//!   `mcpServers`, and the client offers no file system or terminal (`cruncha-acp`).
//! - Each document gets a working folder in the app's data (`agents/<doc id>/`) with Cruncha's
//!   skills in it (`.claude/skills/…`, `AGENTS.md`), so agents that read project skills find
//!   them. Nothing in the document's own folder is touched.
//! - Events go to the window as `agent-event`; the panel's transcript is kept here too, so it
//!   survives a reload and is saved per conversation (`agents/<doc id>/conversations/`).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use cruncha_acp::{
    AgentHandle, AgentSpec, Command, ConfigCategory, ConfigOption, Event, McpServerSpec, PermissionKind, PermissionReply, PlanItem,
    StopReason, ToolKind, ToolOutput, ToolStatus, UsageTotals,
};
use futures::StreamExt;
use serde::{Deserialize, Serialize};

/// An agent the panel can start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentDef {
    pub id: String,
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Shown under the name in the picker.
    #[serde(default)]
    pub note: String,
}

/// Agents that speak ACP through their adapters (the same table as looking_glass's
/// `config.example.toml`), plus Cruncha's built-in agent (`cruncha-agent`, ported from
/// looking_glass's `lg-agent`), which this program runs when started with [`AGENT_FLAG`].
pub fn catalog() -> Vec<AgentDef> {
    let npx = |id: &str, name: &str, args: &[&str], note: &str| AgentDef {
        id: id.into(),
        name: name.into(),
        command: "npx".into(),
        args: args.iter().map(|s| s.to_string()).collect(),
        env: BTreeMap::new(),
        note: note.into(),
    };
    let mut list = vec![
        npx("claude", "Claude Code", &["-y", "@agentclientprotocol/claude-agent-acp"], "your Claude login or ANTHROPIC_API_KEY"),
        npx("codex", "Codex", &["-y", "@agentclientprotocol/codex-acp"], "your OpenAI login"),
        npx("gemini", "Gemini CLI", &["-y", "@google/gemini-cli", "--acp"], "your Google login"),
        npx("qwen-code", "Qwen Code", &["-y", "@qwen-code/qwen-code", "--acp"], "your Qwen login"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        list.push(AgentDef {
            id: BUILTIN_ID.into(),
            name: "Cruncha agent".into(),
            command: exe.display().to_string(),
            args: vec![AGENT_FLAG.into()],
            env: BTreeMap::new(),
            note: "demo mode until it has a connection in Settings; uses the document's tools and skills".into(),
        });
    }
    list
}

/// The built-in agent's id (kept from when it was looking_glass's `lg-agent`, so saved
/// settings still apply).
pub const BUILTIN_ID: &str = "looking-glass";

/// `cruncha-app --acp-agent [flags]` runs the built-in agent on stdin/stdout.
pub const AGENT_FLAG: &str = "--acp-agent";

/// A model provider: `(id, label, API key variable)`. The ids are lg-agent's `--provider`
/// names (ported from looking_glass's `settings.rs`); local servers need no key.
pub const PROVIDERS: &[(&str, &str, &str)] = &[
    ("anthropic", "Anthropic (Claude)", "ANTHROPIC_API_KEY"),
    ("openai", "OpenAI", "OPENAI_API_KEY"),
    ("google", "Google Gemini", "GEMINI_API_KEY"),
    ("huggingface", "Hugging Face", "HF_TOKEN"),
    ("deepseek", "DeepSeek", "DEEPSEEK_API_KEY"),
    ("qwen", "Qwen", "DASHSCOPE_API_KEY"),
    ("nvidia", "NVIDIA", "NVIDIA_API_KEY"),
    ("tinker", "Thinking Machines", "TINKER_API_KEY"),
    ("ollama", "Ollama (local)", ""),
    ("lmstudio", "LM Studio (local)", ""),
    ("openai-compatible", "OpenAI-compatible server", ""),
];

pub fn provider_key_var(provider: &str) -> &'static str {
    PROVIDERS.iter().find(|p| p.0 == provider).map(|p| p.2).unwrap_or("")
}

/// The providers whose key an agent can run on instead of its own login (`None`: any, for
/// the built-in agent).
pub fn compatible_providers(agent_id: &str) -> Option<&'static [&'static str]> {
    match agent_id {
        BUILTIN_ID => None,
        "claude" => Some(&["anthropic"]),
        "codex" => Some(&["openai"]),
        "gemini" => Some(&["google"]),
        _ => Some(&[]),
    }
}

/// A model an agent offered last time (cached for the Settings page's model menu).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownModel {
    pub value: String,
    pub name: String,
    #[serde(default)]
    pub group: Option<String>,
}

/// Per-agent preferences.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentPref {
    /// The model to select when a session starts (`None`: the agent's default).
    pub model: Option<String>,
    /// Run on this connection's API key (or, for the built-in agent, its provider).
    pub connection: Option<String>,
    pub known_models: Vec<KnownModel>,
}

/// One provider account; its key is in the Keychain (`connection:<id>`), never here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub id: String,
    pub provider: String,
    pub name: String,
    /// Overrides the provider's API URL (a proxy, or a local server's address).
    #[serde(default)]
    pub base_url: String,
}

impl Connection {
    pub fn key_account(&self) -> String {
        format!("connection:{}", self.id)
    }
}

/// The agents part of the app's settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentSettings {
    /// Preselected in the Agent panel.
    pub default_agent: Option<String>,
    pub agents: BTreeMap<String, AgentPref>,
    pub connections: Vec<Connection>,
}

/// `def` as it should be launched under `settings`: the built-in agent gets its provider,
/// base URL and model as arguments; an agent set to run on a connection gets that
/// provider's key in its environment. Keys are read from the Keychain here, at launch.
pub fn launch_def(mut def: AgentDef, settings: &AgentSettings) -> AgentDef {
    let pref = settings.agents.get(&def.id).cloned().unwrap_or_default();
    let conn = pref
        .connection
        .as_ref()
        .and_then(|id| settings.connections.iter().find(|c| &c.id == id));
    if def.id == BUILTIN_ID
        && let Some(c) = conn
    {
        def.args.extend(["--provider".into(), c.provider.clone()]);
        if !c.base_url.trim().is_empty() {
            def.args.extend(["--base-url".into(), c.base_url.trim().to_owned()]);
        }
        if let Some(m) = pref.model.as_ref().filter(|m| !m.trim().is_empty()) {
            def.args.extend(["--model".into(), m.trim().to_owned()]);
        }
    }
    if let Some(c) = conn {
        let var = provider_key_var(&c.provider);
        let allowed = compatible_providers(&def.id).is_none_or(|p| p.contains(&c.provider.as_str()));
        if allowed && let Some(key) = crate::secrets::resolve(var, &c.key_account()) {
            def.env.insert(var.to_owned(), key);
        }
    }
    def
}

/// Start `def` briefly, without a document, and return the models its session offers (its
/// `Model` config option), as looking_glass's "Load models" does. The agent is shut down
/// afterwards. Errors if it exits, fails, or offers no model menu within `timeout`.
pub async fn probe_models(def: &AgentDef, cwd: &Path, timeout: std::time::Duration) -> Result<Vec<KnownModel>, String> {
    std::fs::create_dir_all(cwd).map_err(|e| e.to_string())?;
    let (handle, mut events) = cruncha_acp::connect(AgentSpec {
        name: def.name.clone(),
        command: def.command.clone().into(),
        args: def.args.clone(),
        env: def.env.clone(),
        cwd: cwd.to_owned(),
        resume: None,
        mcp_servers: vec![],
    });
    let wait = async {
        let mut ready = false;
        while let Some(ev) = events.next().await {
            match ev {
                Event::ConfigOptions(options) => {
                    if let Some(m) = options.iter().find(|o| o.category == ConfigCategory::Model) {
                        return Ok(m
                            .choices
                            .iter()
                            .map(|c| KnownModel { value: c.value.clone(), name: c.name.clone(), group: c.group.clone() })
                            .collect());
                    }
                }
                Event::SessionReady { .. } => ready = true,
                Event::Error(e) => return Err(e),
                Event::Disconnected { reason } => {
                    return Err(reason.unwrap_or_else(|| "the agent exited before offering its models".into()));
                }
                _ => {}
            }
        }
        Err(if ready { "the agent offers no model menu".into() } else { "the agent exited".into() })
    };
    let out = match tokio::time::timeout(timeout, wait).await {
        Ok(r) => r,
        Err(_) => Err("the agent didn't offer its models in time (is it installed and signed in?)".into()),
    };
    drop(handle);
    out
}

/// The `cruncha-agent` program Cargo builds next to this one (tests run from `deps/`).
#[cfg(test)]
fn built_agent() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    [dir.join("cruncha-agent"), dir.parent()?.join("cruncha-agent")].into_iter().find(|p| p.is_file())
}

/// What the panel shows, entry by entry.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Entry {
    User { text: String },
    Agent { text: String },
    Thought { text: String },
    Tool { id: String, title: String, kind: String, status: String, output: Vec<ToolOutput> },
    Notice { text: String, error: bool },
}

/// A permission prompt waiting for the user.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionView {
    pub id: u64,
    pub tool_call_id: String,
    pub title: String,
    pub options: Vec<PermissionOptionView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionOptionView {
    pub id: String,
    pub label: String,
    /// `allowOnce`, `allowAlways`, `rejectOnce`, `rejectAlways`.
    pub kind: String,
}

/// The panel's state, sent whole when it opens and after every event.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelView {
    pub agent_id: Option<String>,
    pub agent_name: Option<String>,
    pub agent_version: Option<String>,
    /// An agent process is running (starting, ready or busy).
    pub running: bool,
    /// Connected and the session is ready.
    pub ready: bool,
    /// A turn is running.
    pub busy: bool,
    pub entries: Vec<Entry>,
    pub plan: Vec<PlanItem>,
    pub permissions: Vec<PermissionView>,
    pub options: Vec<ConfigOption>,
    /// Context in use after the last request, and the window size (0 when unknown).
    pub used: u64,
    pub size: u64,
    pub totals: Option<UsageTotals>,
    pub conversation_id: Option<String>,
    /// The document the conversation belongs to (ADR-0024: the tab it started in).
    pub doc_id: Option<String>,
    /// Bumped by every view and patch handed out (ADR-0032 PERF-2): a [`PanelPatch`] applies
    /// to the view whose `seq` is its `base`, and the page fetches the whole view otherwise.
    pub seq: u64,
}

/// What changed since the last view or patch (ADR-0032 PERF-2), sent per agent event instead
/// of the whole transcript: the panel's state without its entries, and the entries from `from`
/// on (those before it are unchanged).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelPatch {
    /// The `seq` of the view this patch applies to; `head.seq` is the one it makes.
    pub base: u64,
    pub head: PanelView,
    pub from: usize,
    pub entries: Vec<Entry>,
}

/// A saved conversation (one per agent session).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    pub id: String,
    pub agent: String,
    pub started_ms: i64,
    pub updated_ms: i64,
    /// The first thing the user asked.
    pub title: String,
    pub turns: usize,
    /// The document version when it started.
    pub version: u64,
}

struct Running {
    handle: AgentHandle,
    /// This agent's own MCP server (its own token), stopped with it.
    server: cruncha_mcp::http::Server,
    replies: HashMap<u64, PermissionReply>,
    started_ms: i64,
    version: u64,
}

/// The panel for the open document.
#[derive(Default)]
pub struct Panel {
    view: PanelView,
    running: Option<Running>,
    /// `agents/<doc id>/` in the app's data.
    dir: Option<PathBuf>,
    /// Bumped per start, so events from a stopped agent are ignored.
    generation: u64,
    /// The first entry changed since the last view or patch (none: none changed).
    dirty: Option<usize>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

const AGENTS_MD: &str = "\
# Working on a Cruncha document

You are helping with an engineering calculation document open in the Cruncha app.

- The document is reached **only** through the `cruncha` MCP tools: `read_doc`, `view_image`,
  `explain`, `check`, `history`, `run`, `propose_edit`, `proposals`, `withdraw`. Start with
  `read_doc`. There are no document files to read or edit here.
- An image block is one `[image: …]` line in `read_doc`; `view_image` shows you the picture (a
  plot, a contour map, a screenshotted table). Say what you read from an image as read from it,
  not as a result. You can't add or replace images; `propose_edit` with `op: image` changes a
  caption, alt text, width or crop.
- The engine computes every number. Quote results from the tools with their cell IDs; never compute
  values yourself or present an estimate as a result.
- To change the document, use `propose_edit`: the user accepts or rejects it in the app, and
  nothing changes until they accept. Never write the change into your reply for the user to paste,
  and never say a proposal was applied.
- Plots go in a Python cell: matplotlib (shown as images) or Plotly for interactive figures (zoom,
  hover), as `cruncha-code-cells` describes. You see a figure as its summary in `read_doc` and its
  data ranges in `explain`; quote those, not what a plot looks like. Python cells only get the
  packages in `cruncha-code-cells`; never HTML or JavaScript output. Don't install packages.
- Don't create files or run commands in this folder; it only holds these instructions.

Load the `cruncha-core` skill before anything else; `cruncha-calc-authoring`, `cruncha-calc-review`,
`cruncha-code-cells` and `cruncha-history` cover the rest.
";

/// Copy the skills into `dir/.claude/skills/<name>/SKILL.md` and write `AGENTS.md`/`CLAUDE.md`.
fn prepare_dir(dir: &Path, skills: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir.join("conversations"))?;
    std::fs::write(dir.join("AGENTS.md"), AGENTS_MD)?;
    std::fs::write(dir.join("CLAUDE.md"), AGENTS_MD)?;
    if let Ok(entries) = std::fs::read_dir(skills) {
        for e in entries.flatten() {
            let src = e.path().join("SKILL.md");
            if src.is_file() {
                let dest = dir.join(".claude/skills").join(e.file_name());
                std::fs::create_dir_all(&dest)?;
                std::fs::copy(&src, dest.join("SKILL.md"))?;
            }
        }
    }
    Ok(())
}

fn status_name(s: ToolStatus) -> &'static str {
    match s {
        ToolStatus::Pending => "pending",
        ToolStatus::Running => "running",
        ToolStatus::Done => "done",
        ToolStatus::Failed => "failed",
    }
}

fn kind_name(k: ToolKind) -> &'static str {
    match k {
        ToolKind::Read => "read",
        ToolKind::Edit => "edit",
        ToolKind::Delete => "delete",
        ToolKind::Move => "move",
        ToolKind::Search => "search",
        ToolKind::Execute => "execute",
        ToolKind::Think => "think",
        ToolKind::Fetch => "fetch",
        ToolKind::Other => "other",
    }
}

fn permission_kind(k: PermissionKind) -> &'static str {
    match k {
        PermissionKind::AllowOnce => "allowOnce",
        PermissionKind::AllowAlways => "allowAlways",
        PermissionKind::RejectOnce => "rejectOnce",
        PermissionKind::RejectAlways => "rejectAlways",
    }
}

impl Panel {
    /// The whole view (a command's answer, or the page asking after a patch it can't apply).
    pub fn view(&mut self) -> PanelView {
        self.view.seq += 1;
        self.dirty = None;
        self.view.clone()
    }

    /// What changed since the last view or patch (sent after each agent event).
    pub fn patch(&mut self) -> PanelPatch {
        let base = self.view.seq;
        self.view.seq += 1;
        let entries = std::mem::take(&mut self.view.entries);
        let from = self.dirty.take().unwrap_or(entries.len()).min(entries.len());
        let changed = entries[from..].to_vec();
        let head = self.view.clone();
        self.view.entries = entries;
        PanelPatch { base, head, from, entries: changed }
    }

    /// Start `agent` on the open document (stopping any agent already running).
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        agent: &AgentDef,
        doc_id: &str,
        version: u64,
        data_dir: &Path,
        skills: &Path,
        server: cruncha_mcp::http::Server,
    ) -> Result<(u64, futures::channel::mpsc::UnboundedReceiver<Event>), String> {
        self.stop();
        let mcp = McpServerSpec {
            name: "cruncha".into(),
            url: server.url.clone(),
            headers: vec![("Authorization".into(), format!("Bearer {}", server.token))],
            // Agents without HTTP MCP reach it through this program's stdio bridge.
            bridge: std::env::current_exe().ok(),
        };
        let dir = data_dir.join("agents").join(doc_id);
        prepare_dir(&dir, skills).map_err(|e| format!("couldn't prepare the agent's folder: {e}"))?;
        let (handle, events) = cruncha_acp::connect(AgentSpec {
            name: agent.name.clone(),
            command: agent.command.clone().into(),
            args: agent.args.clone(),
            env: agent.env.clone(),
            cwd: dir.clone(),
            resume: None,
            mcp_servers: vec![mcp],
        });
        self.generation += 1;
        self.dir = Some(dir);
        self.view = PanelView {
            agent_id: Some(agent.id.clone()),
            agent_name: Some(agent.name.clone()),
            running: true,
            conversation_id: Some(format!("{}-{}", now_ms(), self.generation)),
            doc_id: Some(doc_id.to_owned()),
            entries: vec![Entry::Notice { text: format!("Starting {}…", agent.name), error: false }],
            ..PanelView::default()
        };
        self.running = Some(Running { handle, server, replies: HashMap::new(), started_ms: now_ms(), version });
        Ok((self.generation, events))
    }

    /// The document the running agent works on (its folder is `agents/<doc id>/`).
    pub fn doc_id(&self) -> Option<String> {
        self.running.as_ref()?;
        self.dir.as_ref()?.file_name().map(|n| n.to_string_lossy().into_owned())
    }

    pub fn stop(&mut self) {
        if let Some(r) = self.running.take() {
            r.server.stop();
            self.save();
            self.view.running = false;
            self.view.ready = false;
            self.view.busy = false;
            self.view.permissions.clear();
            self.view.entries.push(Entry::Notice { text: "Agent stopped.".into(), error: false });
        }
    }

    pub fn prompt(&mut self, text: String) -> Result<(), String> {
        let r = self.running.as_ref().ok_or("no agent is running")?;
        if !self.view.ready {
            return Err("the agent isn't ready yet".into());
        }
        if !r.handle.send(Command::Prompt(text.clone())) {
            return Err("the agent has stopped".into());
        }
        self.view.entries.push(Entry::User { text });
        self.view.busy = true;
        Ok(())
    }

    pub fn cancel(&mut self) {
        if let Some(r) = &self.running {
            r.handle.send(Command::Cancel);
        }
        // Pending permission prompts are answered "cancelled" by dropping them.
        if let Some(r) = &mut self.running {
            r.replies.clear();
        }
        self.view.permissions.clear();
    }

    pub fn set_option(&mut self, id: String, value: String) {
        if let Some(r) = &self.running {
            r.handle.send(Command::SetConfigOption { id, value });
        }
    }

    pub fn answer(&mut self, id: u64, option: Option<String>) {
        if let Some(r) = &mut self.running
            && let Some(mut reply) = r.replies.remove(&id)
        {
            reply.answer(option);
        }
        self.view.permissions.retain(|p| p.id != id);
    }

    /// Apply an agent event (from the start whose number is `generation`).
    pub fn apply(&mut self, generation: u64, ev: Event) -> bool {
        if generation != self.generation {
            return false;
        }
        // Every event changes at most the last entry or adds one, except a tool call's update,
        // which marks its own entry below.
        let last = self.view.entries.len().saturating_sub(1);
        self.dirty = Some(self.dirty.map_or(last, |d| d.min(last)));
        let dirty = &mut self.dirty;
        let v = &mut self.view;
        let append = |entries: &mut Vec<Entry>, text: String, thought: bool| match (entries.last_mut(), thought) {
            (Some(Entry::Agent { text: t }), false) | (Some(Entry::Thought { text: t }), true) => t.push_str(&text),
            _ => entries.push(if thought { Entry::Thought { text } } else { Entry::Agent { text } }),
        };
        match ev {
            Event::Connected { agent_name, agent_version, .. } => {
                v.agent_name = Some(agent_name);
                v.agent_version = agent_version;
            }
            Event::SessionReady { .. } => {
                v.ready = true;
                if let Some(Entry::Notice { text, .. }) = v.entries.last_mut()
                    && text.starts_with("Starting")
                {
                    *text = format!("{} is ready. It can read this document, its results, checks and history.", v.agent_name.clone().unwrap_or_default());
                }
            }
            Event::UserText(t) => match v.entries.last_mut() {
                Some(Entry::User { text }) => text.push_str(&t),
                _ => v.entries.push(Entry::User { text: t }),
            },
            Event::AgentText(t) => append(&mut v.entries, t, false),
            Event::Thought(t) => append(&mut v.entries, t, true),
            Event::ToolCall(p) => {
                let found = v.entries.iter_mut().enumerate().rev().find_map(|(i, e)| match e {
                    Entry::Tool { id, title, kind, status, output } if *id == p.id => Some((i, title, kind, status, output)),
                    _ => None,
                });
                match found {
                    Some((i, title, kind, status, output)) => {
                        *dirty = Some(dirty.map_or(i, |d| d.min(i)));
                        if let Some(t) = p.title {
                            *title = t;
                        }
                        if let Some(k) = p.kind {
                            *kind = kind_name(k).into();
                        }
                        if let Some(s) = p.status {
                            *status = status_name(s).into();
                        }
                        if let Some(o) = p.output {
                            *output = o;
                        }
                    }
                    None => v.entries.push(Entry::Tool {
                        id: p.id,
                        title: p.title.unwrap_or_default(),
                        kind: p.kind.map(kind_name).unwrap_or("other").into(),
                        status: p.status.map(status_name).unwrap_or("pending").into(),
                        output: p.output.unwrap_or_default(),
                    }),
                }
            }
            Event::Plan(items) => v.plan = items,
            Event::Usage { used, size, totals } => {
                v.used = used;
                v.size = size;
                if totals.is_some() {
                    v.totals = totals;
                }
            }
            Event::Permission(p) => {
                v.permissions.push(PermissionView {
                    id: p.id,
                    tool_call_id: p.tool_call_id,
                    title: p.title,
                    options: p
                        .options
                        .iter()
                        .map(|o| PermissionOptionView { id: o.id.clone(), label: o.label.clone(), kind: permission_kind(o.kind).into() })
                        .collect(),
                });
                if let Some(r) = &mut self.running {
                    r.replies.insert(p.id, p.reply);
                }
            }
            Event::TurnEnded(reason) => {
                v.busy = false;
                v.permissions.clear();
                let note = match reason {
                    StopReason::EndTurn => None,
                    StopReason::Cancelled => Some("Stopped."),
                    StopReason::MaxTokens => Some("The reply hit the token limit."),
                    StopReason::MaxTurns => Some("The agent hit its limit of steps for one turn."),
                    StopReason::Refusal => Some("The agent declined."),
                };
                if let Some(n) = note {
                    v.entries.push(Entry::Notice { text: n.into(), error: false });
                }
                self.save();
            }
            Event::Error(e) => {
                v.busy = false;
                v.entries.push(Entry::Notice { text: e, error: true });
            }
            Event::ConfigOptions(o) => v.options = o,
            Event::Log(line) => crate::applog::info("agent", line),
            Event::Disconnected { reason } => {
                let was = v.ready;
                v.running = false;
                v.ready = false;
                v.busy = false;
                v.permissions.clear();
                let failed = reason.is_some() || !was;
                v.entries.push(Entry::Notice {
                    text: match reason {
                        Some(r) => format!("The agent stopped: {r}"),
                        None if was => "The agent disconnected.".into(),
                        None => "The agent couldn't start. Is it installed (Node.js and npx for the adapters)?".into(),
                    },
                    error: failed,
                });
                if let Some(r) = self.running.take() {
                    r.server.stop();
                }
                self.save();
            }
        }
        true
    }

    /// Save the conversation (after each turn and when it ends).
    fn save(&self) {
        let (Some(dir), Some(id)) = (&self.dir, &self.view.conversation_id) else { return };
        let turns = self.view.entries.iter().filter(|e| matches!(e, Entry::User { .. })).count();
        if turns == 0 {
            return;
        }
        let title = self
            .view
            .entries
            .iter()
            .find_map(|e| match e {
                Entry::User { text } => Some(text.chars().take(120).collect::<String>()),
                _ => None,
            })
            .unwrap_or_default();
        let (started_ms, version) = self.running.as_ref().map(|r| (r.started_ms, r.version)).unwrap_or((now_ms(), 0));
        let summary = ConversationSummary {
            id: id.clone(),
            agent: self.view.agent_name.clone().unwrap_or_default(),
            started_ms,
            updated_ms: now_ms(),
            title,
            turns,
            version,
        };
        let body = serde_json::json!({ "summary": summary, "entries": self.view.entries });
        let path = dir.join("conversations").join(format!("{id}.json"));
        if let Err(e) = std::fs::write(&path, serde_json::to_vec_pretty(&body).unwrap_or_default()) {
            crate::applog::warn("agent", format!("couldn't save the conversation {}: {e}", path.display()));
        }
    }
}

/// Saved conversations for a document, newest first.
pub fn conversations(data_dir: &Path, doc_id: &str) -> Vec<ConversationSummary> {
    let dir = data_dir.join("agents").join(doc_id).join("conversations");
    let mut list: Vec<ConversationSummary> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let v: serde_json::Value = serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok()?;
            serde_json::from_value(v["summary"].clone()).ok()
        })
        .collect();
    list.sort_by_key(|c| std::cmp::Reverse(c.updated_ms));
    list
}

/// One saved conversation's entries, as JSON for the panel.
pub fn conversation(data_dir: &Path, doc_id: &str, id: &str) -> Result<serde_json::Value, String> {
    if id.contains(['/', '\\', '.']) {
        return Err("bad conversation id".into());
    }
    let path = data_dir.join("agents").join(doc_id).join("conversations").join(format!("{id}.json"));
    let bytes = std::fs::read(&path).map_err(|e| format!("couldn't read the conversation: {e}"))?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

/// Drive the events of one start into the panel, notifying the window after each.
pub async fn pump<F>(
    panel: std::sync::Arc<tokio::sync::Mutex<Panel>>,
    generation: u64,
    mut events: futures::channel::mpsc::UnboundedReceiver<Event>,
    notify: F,
) where
    F: Fn(PanelPatch) + Send + 'static,
{
    while let Some(ev) = events.next().await {
        let mut p = panel.lock().await;
        if p.apply(generation, ev) {
            notify(p.patch());
        } else {
            break;
        }
    }
}

#[cfg(test)]
mod tests {

    #[tokio::test]
    async fn models_are_probed_from_the_demo_agent() {
        let Some(lg) = built_agent() else {
            eprintln!("skipping: cruncha-agent isn't built (cargo build -p cruncha-agent)");
            return;
        };
        let def = AgentDef {
            id: BUILTIN_ID.into(),
            name: "lg".into(),
            command: lg.display().to_string(),
            args: vec![],
            env: BTreeMap::new(),
            note: String::new(),
        };
        let dir = tempfile::tempdir().unwrap();
        let models = probe_models(&def, dir.path(), std::time::Duration::from_secs(30)).await.unwrap();
        assert!(!models.is_empty(), "the demo agent offers models");
    }

    #[test]
    fn launch_settings_for_the_builtin_agent_and_adapters() {
        let builtin = AgentDef {
            id: BUILTIN_ID.into(),
            name: "Cruncha agent".into(),
            command: "cruncha-app".into(),
            args: vec![AGENT_FLAG.into()],
            env: BTreeMap::new(),
            note: String::new(),
        };
        let mut settings = AgentSettings::default();
        // No connection: demo mode, unchanged.
        assert_eq!(launch_def(builtin.clone(), &settings).args, [AGENT_FLAG]);
        settings.connections.push(Connection {
            id: "ollama".into(),
            provider: "ollama".into(),
            name: "Ollama".into(),
            base_url: "http://localhost:11434/v1".into(),
        });
        settings.agents.insert(
            BUILTIN_ID.into(),
            AgentPref { model: Some("qwen3".into()), connection: Some("ollama".into()), known_models: vec![] },
        );
        let d = launch_def(builtin, &settings);
        assert_eq!(d.args, [AGENT_FLAG, "--provider", "ollama", "--base-url", "http://localhost:11434/v1", "--model", "qwen3"]);
        assert!(d.env.is_empty(), "a local server needs no key");
        // An adapter only takes keys of its own provider.
        assert_eq!(compatible_providers("claude"), Some(&["anthropic"][..]));
        settings.agents.insert("claude".into(), AgentPref { connection: Some("ollama".into()), ..Default::default() });
        let claude = catalog().into_iter().find(|a| a.id == "claude").unwrap();
        let d = launch_def(claude.clone(), &settings);
        assert_eq!(d.args, claude.args);
        assert!(d.env.is_empty());
    }

    use super::*;
    use cruncha_acp::ToolCallPatch;

    #[test]
    fn a_patch_carries_only_what_changed() {
        // ADR-0032 PERF-2: a long conversation (300 tool cards with output), then 1,000 streamed
        // chunks of the reply. Each event used to send the whole transcript.
        let mut p = Panel { generation: 1, ..Default::default() };
        for i in 0..300 {
            p.view.entries.push(Entry::Tool {
                id: format!("t{i}"),
                title: "read_doc".into(),
                kind: "read".into(),
                status: "done".into(),
                output: vec![ToolOutput::Text("x".repeat(2000))],
            });
        }
        let mut page = p.view();
        let whole = serde_json::to_string(&page).unwrap().len();
        let mut sent = 0;
        let mut apply = |page: &mut PanelView, patch: PanelPatch| {
            sent += serde_json::to_string(&patch).unwrap().len();
            assert_eq!(patch.base, page.seq, "a patch out of order");
            let mut entries = std::mem::take(&mut page.entries);
            entries.truncate(patch.from);
            entries.extend(patch.entries);
            *page = PanelView { entries, ..patch.head };
        };
        for _ in 0..1000 {
            assert!(p.apply(1, Event::AgentText("word ".into())));
            apply(&mut page, p.patch());
        }
        // A tool card far back in the transcript changes: it is resent, with what follows.
        assert!(p.apply(1, Event::ToolCall(ToolCallPatch { id: "t5".into(), title: Some("checked".into()), kind: None, status: None, output: None })));
        apply(&mut page, p.patch());
        assert_eq!(serde_json::to_value(&page).unwrap(), serde_json::to_value(&p.view).unwrap(), "the page's copy differs");
        assert!(matches!(&page.entries[5], Entry::Tool { title, .. } if title == "checked"));
        println!("whole view {whole} bytes; 1,001 patches {sent} bytes");
        assert!(sent < 1000 * whole / 50, "patches sent {sent} bytes, the whole view is {whole}");
    }

    #[test]
    fn events_build_the_transcript() {
        let mut p = Panel { generation: 1, ..Default::default() };
        let ev = |p: &mut Panel, e| assert!(p.apply(1, e));
        ev(&mut p, Event::Connected { agent_name: "Claude Code".into(), agent_version: None, images: true, mcp_http: true });
        ev(&mut p, Event::SessionReady { session_id: "s".into(), resumed: false });
        assert!(p.view.ready);
        p.view.entries.push(Entry::User { text: "check it".into() });
        ev(&mut p, Event::Thought("Let me ".into()));
        ev(&mut p, Event::Thought("read.".into()));
        ev(&mut p, Event::ToolCall(ToolCallPatch {
            id: "t1".into(),
            title: Some("read_doc".into()),
            kind: Some(ToolKind::Read),
            status: Some(ToolStatus::Running),
            output: None,
        }));
        ev(&mut p, Event::ToolCall(ToolCallPatch { id: "t1".into(), title: None, kind: None, status: Some(ToolStatus::Done), output: None }));
        ev(&mut p, Event::AgentText("All ".into()));
        ev(&mut p, Event::AgentText("checks hold.".into()));
        ev(&mut p, Event::TurnEnded(StopReason::EndTurn));
        let kinds: Vec<&str> = p
            .view
            .entries
            .iter()
            .map(|e| match e {
                Entry::User { .. } => "user",
                Entry::Agent { .. } => "agent",
                Entry::Thought { .. } => "thought",
                Entry::Tool { .. } => "tool",
                Entry::Notice { .. } => "notice",
            })
            .collect();
        assert_eq!(kinds, ["user", "thought", "tool", "agent"], "{:?}", p.view.entries);
        assert!(matches!(&p.view.entries[1], Entry::Thought { text } if text == "Let me read."));
        assert!(matches!(&p.view.entries[2], Entry::Tool { status, .. } if status == "done"));
        assert!(matches!(&p.view.entries[3], Entry::Agent { text } if text == "All checks hold."));
        assert!(!p.view.busy);
        // Events from an earlier start are ignored.
        assert!(!p.apply(0, Event::AgentText("stale".into())));
    }

    #[test]
    fn the_agent_folder_has_the_skills() {
        let dir = tempfile::tempdir().unwrap();
        let skills = concat!(env!("CARGO_MANIFEST_DIR"), "/../../skills");
        prepare_dir(dir.path(), Path::new(skills)).unwrap();
        assert!(dir.path().join(".claude/skills/cruncha-core/SKILL.md").is_file());
        assert!(std::fs::read_to_string(dir.path().join("AGENTS.md")).unwrap().contains("read_doc"));
        assert!(catalog().iter().any(|a| a.id == "claude"));
    }
}
