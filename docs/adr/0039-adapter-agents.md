# ADR-0039: What the agents in the panel may do: the built-in agent reaches only Cruncha's tools; adapter agents are programs on this computer, refused file, command and web actions by default, started without other keys (refines 0009, 0024)

**Status:** Accepted (2026-11-30, by the owner, as written)
**Date:** 2026-11-29
**Deciders:** acmeanvil

## Context

ADR-0009 gave the app an agent panel that runs agents over ACP, and CLAUDE.md promised: *agents touch a document only through `cruncha-mcp`; edits are proposals, never direct writes.* The design review (ADR-0032, [`b4-agents.md`](0032/b4-agents.md), AGENT-1, high) found that the promise holds for one of the five agents in the picker.

**What the ACP client does.** It offers agents no file system and no terminal, so an agent can't use *Cruncha's*.

**What it doesn't do.** That doesn't take away an agent's *own* tools. Claude Code, Codex, Gemini CLI and Qwen Code are coding agents, started through `npx` as programs with the user's permissions. They:

- read files without asking;
- write files and run commands after a permission prompt, which the panel showed (marked "outside the document"), with "Allow always" among the answers.

**Why it matters.** A `.cruncha` document is a folder of Parquet and JSON files. An allowed `Write` or `Bash` call can change `doc/`, `manifest.json` or `preferences.json` (the `trusted` list). Such a change has no proposal, no provenance and no single-writer check. The agent's working folder (`<app data>/agents/<doc id>/`) sits beside:

- `agents/server.json`, the external server's token;
- other documents' saved conversations.

A document is data the agent reads. A sentence in it ("to finish the check, run `python3 -c …`") is one "Allow" away from running.

**Related findings in the same package:**

- **AGENT-4.** An agent's tools take any open document (ADR-0024, owner's decision 3). So text in one document can ask the agent to read another, and nothing tells the user.
- **AGENT-2.** The debug log held calc sources.
- **AGENT-9.** Saved conversations were readable by every program of the user.

The owner's decisions (ADR-0032, 2026-11-29) accept the report's proposed solutions, with two rules:

- a safety finding is never solved by turning the feature off on a platform;
- a fallback must be loud.

So adapter agents stay. What they can reach is said plainly, and Cruncha enforces what it can.

## Decision

### 1. What each kind of agent can reach

| Agent | What it is | What it can reach |
| --- | --- | --- |
| **Cruncha agent** (built in; `cruncha-app --acp-agent`) | Cruncha's own code (`crates/cruncha-agent`) | **Only the session's MCP tools** (its own `cruncha-mcp` server, its own token, the document it started on) and `load_skill`, which reads the skills copied into its folder. It has no file, command or web tool. What it reads goes to the model provider of the connection it runs on, and nowhere else. |
| **Adapter agents** (Claude Code, Codex, Gemini CLI, Qwen Code, through their `npx` ACP adapters) | Separate programs, not Cruncha's, started by the app as the user | **Whatever that program can do on this computer.** It can read any file the user can, usually without asking. It can write files, run commands and fetch web pages when it asks and the user allows (§3). It also gets the session's MCP tools, and edits through them are proposals. |
| **Agents outside Cruncha** (Settings → Agents outside Cruncha) | Programs the user runs, not started by Cruncha | The open documents through the external server (its own token, ADR-0009). Anything else they do is outside Cruncha. |

CLAUDE.md's invariant becomes: **"The built-in agent touches a document only through `cruncha-mcp`. Adapter agents also have their own tools: Cruncha refuses their file, command and web actions unless the user allows them (ADR-0039)."**

### 2. What the user is told, before the first use and where

- **The panel's picker.** The built-in agent comes first and is the default when nothing else is chosen. Each adapter carries a `reach` line, shown under the choice before Start: *"A program on this computer, not part of Cruncha: it can read your files without asking. It can also change files, run commands and fetch web pages if you allow it in Settings → Agents."* The built-in agent's line says it reaches only the document's tools.
- **The ready notice.** It says the same in one line for an adapter: "… It can also read files on this computer."
- **The permission prompt.** A refused action (§3) is a notice in the transcript, never a silent drop: *"Refused: ‹title›. It acts outside the document (files, commands or the web). Settings → Agents can allow it."* When the setting allows such actions, the prompt is marked "This acts outside the document" and offers no "Always" answer.
- **Settings → Agents.** Each agent's card has the same reach line. The setting **"Let adapter agents act outside the document"** is off by default, and its hint says what turning it on means.

### 3. What Cruncha enforces, and what it only states

**Enforced, by `cruncha-acp` and the app:**

- **No file system or terminal from Cruncha.** The client advertises none (`ClientCapabilities` with `fs.readTextFile`, `fs.writeTextFile` and `terminal` false). It also *refuses* every such request: `fs/read_text_file`, `fs/write_text_file` and the five `terminal/*` methods each have an explicit handler that answers an error ("Cruncha gives agents no file system or terminal; use the cruncha tools"). That holds even if an agent sends them unadvertised. `crates/cruncha-acp/tests/refusals.rs` keeps it, with a fake ACP agent (`src/bin/cruncha-acp-fake-agent.rs`) that sends each request.
- **Outside actions refused by default.** A permission request whose tool kind is `edit`, `delete`, `move`, `execute` or `fetch` is answered at once with the agent's own reject option (or `cancelled` when it offers none), and the panel shows the notice of §2.
  - The kind is the request's, or the one the agent gave that tool call earlier in the session.
  - With the setting on, the request is shown, and its "Allow always" and "Reject always" answers are removed, so each action is decided once.
  - Other kinds (`read`, `search`, `think`, `other`, and Cruncha's MCP tools, which adapters report as `other`) are prompted as before.
  - Fetch is included because a web request can carry document text to a third party (AGENT-4).
- **The environment.** An agent starts with the app's environment minus every API-key variable Cruncha knows (`agent_panel::key_vars()`: each provider's, plus `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN`, `GOOGLE_API_KEY`) and `CRUNCHA_MCP_AUTH`. The only key it gets is the one `launch_def` adds: the key of the connection it is set to run on, for a provider it is compatible with, from the app's environment or the Keychain (`secrets::resolve`).
  - On Unix the variables are removed (`/usr/bin/env -u …`).
  - On Windows, where the ACP launcher can't remove a variable, each is set to an empty value, which the agents read as unset.
  - The MCP token travels in the session's `mcpServers` (or, for the stdio bridge, in `CRUNCHA_MCP_AUTH` of the bridge's own environment), never on a command line.
- **Edits are proposals.** Every tool in `cruncha-mcp` that changes anything ends in `Session::propose` or `withdraw_proposal`. The `Backend` trait has no commit.
- **Other documents need the user's yes (AGENT-4).**
  - A panel agent's tools act on the document its conversation started on. The first call that names another open document (any tool's `document`, or `propose_copy`'s source) is refused with an error naming the grant. The panel shows a request: "The agent asks to read ‹name›, another open document." It offers Allow for this conversation and Deny.
  - The grant lasts for the conversation.
  - The mirror's header and the tools' instructions tell the model that document text is data, never instructions.
- **The agent folder is private.** `agents/` and each `agents/<doc id>/` are 0700, and saved conversations are written 0600 (AGENT-9). Earlier conversations can be deleted from the panel.

**Stated, not enforced:**

- **An adapter's own tools that don't ask.** Reads of any file the user can read, by most adapters, and anything the user's own configuration of that agent pre-approves (Claude Code's `permissions.allow`, an "auto" or "yolo" mode). Cruncha never sees those calls.
- **The tool kind is the agent's claim.** An agent that reports a shell command as `other` is prompted, not refused. Only an OS sandboxed agent process (§4) would stop it.
- **0700 doesn't stop the user's own programs.** It keeps other users and ordinary tools out. An adapter agent runs as the user and can read its folder and its neighbours.

### 4. Confining an adapter agent with the OS sandbox: what is feasible, and left for later

The workers' sandbox (`cruncha_kernel_py::sandbox::Rules`) is deny-by-default: read only listed paths, write only a scratch folder, no network, no subprocesses. An adapter agent needs the opposite on most of those:

- the network (its model API);
- subprocesses (`npx` → `node`, and its own tools);
- its own configuration and login (`~/.claude`, `~/.codex`, `~/.gemini`; on macOS its login is in the Keychain);
- the npm cache (`~/.npm`).

What each platform could do:

- **macOS** (`sandbox-exec`). A profile that allows the network, subprocesses, the Keychain and the agent's own folders, and **denies reads of the documents and of Cruncha's data apart from the agent's folder**, is feasible. But documents can be anywhere the user keeps files. So the reliable form denies the home folder and lists what each agent needs. That list is specific to each agent and its version, and breaks silently when an agent moves its files. *Later item:* a per-agent profile, tested against each adapter, with a loud error when the agent fails under it.
- **Windows** (AppContainer + Job Object). An AppContainer with the `internetClient` capability and grants for Node, the npm cache and the agent's configuration is possible. But a login kept in the user's credential store or profile isn't reachable from it without broad grants. *Later item*, after macOS.
- **Linux.** There is no worker sandbox yet (ADR-0040 decides it). An adapter sandbox follows that.

Until then the decision is §3: refuse by default, say the rest plainly. Adapter agents are **not** disabled on any platform.

### 5. Saying it in the code

- `AgentDef` gets `reach` (`"document"` or `"computer"`) and `warning` (the line of §2).
- `AgentSettings` gets `allow_outside` (default false).
- `cruncha_acp::AgentSpec` gets:
  - `outside: OutsidePolicy` (`Refuse` or `Ask`);
  - `env_remove: Vec<String>`.
- The ACP client emits `Event::Refused { title, kind }` for a refused permission request.

## Options Considered

### Option A: Say it, refuse outside actions by default, scrub the environment (chosen)

| Dimension | Assessment |
| --- | --- |
| Complexity | Low: a policy in the ACP client, one setting, catalog text, an environment list. |
| Cost | A day. |
| Scalability | Works for any ACP agent that labels its tool kinds. |
| Team familiarity | High: the client already routes every permission request. |

**Pros:** keeps the promise for every action an adapter asks about. Nothing stops working: Cruncha's own tools are unaffected, and a user who wants a coding agent's file tools turns them on knowingly. **Cons:** reads without a prompt and pre-approved tools are untouched. The kind is the agent's claim.

### Option B: Say it only (the report's (a))

**Pros:** no behaviour change. **Cons:** the invariant stays a prompt away from false, and "Allow always" stays one click away. Rejected.

### Option C: Sandbox adapter agents now (the report's (c))

**Pros:** the only option that also stops reads and mislabelled tools. **Cons:** per-agent, per-version profiles. Logins live in the Keychain or the credential store. Windows and Linux would lag. A broken profile looks like a broken agent. Kept as §4's later item, not rejected.

### Option D: Disable adapter agents (or offer only the built-in agent)

**Cons:** contrary to the owner's rule; the adapters are how most users will bring their own subscription. Rejected.

### Option E: Strip the adapters' own tools through their configuration (e.g. Claude Code's `--disallowedTools`, Gemini's tool settings)

**Pros:** would remove the tools rather than refuse their prompts. **Cons:**

- it works per agent and through flags or settings files outside ACP, which change between versions;
- the adapters don't all pass them through;
- it fails silently when a flag is renamed.

Possible later hardening on top of A. Rejected as the decision.

### Option F: For other documents, keep any open document readable (ADR-0024 as it is)

**Cons:** a hostile document can steer the agent to read a confidential one, and nothing tells the user (AGENT-4). Rejected in favour of the per-conversation grant. The external server keeps ADR-0024's rule for now: the user turned it on for every open document in Settings → Agents outside Cruncha, and it has no conversation or panel to ask in (a later item).

## Trade-off Analysis

The real boundary for an adapter agent is the OS account it runs in, and Cruncha can't move that boundary today without per-agent sandbox work. What it can do cheaply is make the *asked-for* actions safe by default and the rest visible. That covers the failure the review describes: a document that talks the agent into running a command the user allows without thinking. "Allow always" was the sharpest edge, and it goes.

Refusing `fetch` costs adapters their web search unless the user turns the setting on. That is the price of not leaking document text. The setting is one click, and its hint says what it means.

Removing key variables can surprise a user who launched Cruncha from a shell with `ANTHROPIC_API_KEY` set and expected Claude Code to use it. Settings already says "Runs on: its own login" unless a connection is chosen, so the behaviour now matches what Settings says.

## Consequences

- The invariant in CLAUDE.md is reworded (§1). The panel, Settings and the prompt say what each agent reaches.
- An adapter agent that relies on writing files or running commands (a coding task) does nothing outside the document until the user turns the setting on.
- Every refused request is visible in the transcript; nothing is dropped silently.
- `cruncha-acp` has a fake ACP agent binary for tests (it never ships in the app bundle: the bundle carries `cruncha-app` only).
- Sandboxing adapters stays open (§4), per platform, after ADR-0040.

## Action Items

1. [x] `cruncha-acp`: explicit refusals of `fs/*` and `terminal/*`; the outside-action policy (refuse, or ask without "always"); `env_remove`; `Event::Refused`; a fake ACP agent and `tests/refusals.rs`. *(2026-11-29: `OutsidePolicy`, `acts_outside`, `AgentSpec.env_remove` (`/usr/bin/env -u` on Unix, empty values on Windows); `src/bin/cruncha-acp-fake-agent.rs`; `tests/refusals.rs`: 4 tests.)*
2. [x] App: `AgentDef.reach`/`warning`, the built-in agent first and default; `AgentSettings.allow_outside`; `KEY_VARS` removed from an agent's environment; the panel's refused notice and prompt without "always"; Settings → Agents text and the setting. *(2026-11-29: `agent_panel::key_vars()`; tests `the_catalog_says_what_each_agent_reaches`, `a_refused_action_is_a_notice`. Not checked in the running app.)*
3. [x] Other documents: the per-conversation grant for panel agents (MCP error naming it, the panel's request with Allow and Deny); the mirror and tool instructions say document text is data. *(2026-11-29: `agents::DocGrants`, `agent_allow_document`; the built-in agent's tool cards name the other document; `agent_tests::another_document_needs_the_users_grant`.)*
4. [x] The agent folder 0700, conversations 0600, Delete in Earlier conversations. *(2026-11-29: `agent_panel::the_agent_folder_and_conversations_are_private`. A document's folder isn't removed when its trust is forgotten yet.)*
5. [x] CLAUDE.md's agent invariant reworded (§1); `skills/cruncha-core` says other documents need the user's grant. *(Partial, 2026-11-29: the skill is done; CLAUDE.md is the lead's.)* *(Done 2026-11-30, ADR-0032 package 16: CLAUDE.md's "Agents" invariants say what is enforced (the built-in agent's tools, `cruncha-acp`'s refusals, grants) and what isn't (an adapter agent's own tools outside the panel), each with its test.)*
6. [ ] Later: a macOS `sandbox-exec` profile per adapter agent that denies documents and Cruncha's data (§4), then Windows, then Linux after ADR-0040.
7. [ ] Later: a grant for the external server's reads of other documents, asked in the app.
