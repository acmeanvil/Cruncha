// SPDX-License-Identifier: GPL-3.0-or-later
//! Cruncha's desktop shell (ADR-0008): a Tauri backend that holds the open document's
//! `Store`, with a web UI in `app/src`: editing (commit on submit or idle), evaluation (calcs
//! here, Python cells in a worker, ADR-0005), history, snapshots and retention (ADR-0011).
//!
//! Events to the window: `results` (fresh results of the latest version, computed in the
//! background, `session::ResultsEvent`) and `python-setup` (environment setup progress).
//! Reports (spike S6): `export_report` typesets the latest version, a past version or a
//! snapshot to PDF.
//! Agents (ADR-0009): `agent_server_start` serves the open document to agents on this
//! computer through `cruncha-mcp` (127.0.0.1, with a token), until `agent_server_stop`.
//! Their proposals (ADR-0016) are listed by `proposals` and decided by `accept_proposal` /
//! `reject_proposal`; the `proposals` event says a document's proposals changed.

mod agent_panel;
mod agents;
#[cfg(test)]
mod bench;
mod applog;
mod connection;
mod engine;
mod figures;
mod find;
mod image_sources;
mod images;
mod library;
mod materials;
mod overlay;
mod login_path;
mod proposals;
mod python;
mod quit;
mod ran_here;
mod rename;
mod report;
mod report_fonts;
mod scratch;
mod secrets;
mod session;
mod stored;
mod trusted_code;
#[cfg(test)]
mod code_cell_tests;
#[cfg(test)]
mod limits_tests;
#[cfg(test)]
mod report_tests;
#[cfg(test)]
mod agent_tests;
#[cfg(test)]
mod stop_tests;
#[cfg(test)]
mod trust_tests;

use std::path::PathBuf;

use cruncha_store::{Cell, Retention};
use std::collections::HashMap;

use engine::CellResult;
use session::{
    At, ChangeView, CommitView, DocInfo, Prefs, PreviewView, PruneView, PythonStatus, Session,
    VersionView,
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tokio::sync::Mutex;

type Shared = std::sync::Arc<applog::SessionLock<Session>>;

/// The MCP server for agents, while the user allows it.
#[derive(Default)]
struct AgentServer(Mutex<Option<cruncha_mcp::http::Server>>);

/// The connection file's path (`connection::path`); empty without an app data folder.
fn connection_file(app: &AppHandle) -> PathBuf {
    app.path().app_data_dir().map(|d| connection::path(&d)).unwrap_or_default()
}

#[tauri::command]
async fn agent_server_status(app: AppHandle, a: State<'_, AgentServer>) -> Result<Option<agents::AgentServerView>> {
    let file = connection_file(&app);
    Ok(a.0.lock().await.as_ref().map(|s| agents::AgentServerView::new(s, &file)))
}

/// Allow agents on this computer to use the open document (read, results, checks, history).
#[tauri::command]
async fn agent_server_start(
    app: AppHandle,
    s: State<'_, Shared>,
    a: State<'_, AgentServer>,
) -> Result<agents::AgentServerView> {
    let mut slot = a.0.lock().await;
    if let Some(server) = slot.as_ref() {
        return Ok(agents::AgentServerView::new(server, &connection_file(&app)));
    }
    let server = cruncha_mcp::http::serve(agents::AppBackend(s.inner().clone(), agents::EXTERNAL_ACTOR.into(), None, None))
        .await
        .map_err(|e| format!("couldn't start the agent server: {e}"))?;
    // The connection file, so clients on this computer find the server without copy and paste.
    if let Ok(data) = app.path().app_data_dir() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64);
        let c = connection::Connection::new(&server.url, &server.token, report::iso_utc(now));
        if let Err(e) = connection::write(&connection::path(&data), &c) {
            applog::warn("app", format!("couldn't write the agent connection file: {e}"));
        }
    }
    let view = agents::AgentServerView::new(&server, &connection_file(&app));
    *slot = Some(server);
    Ok(view)
}

/// How long a background tab's Python may sit idle before its workers stop (ADR-0024): 10
/// minutes, or `CRUNCHA_IDLE_WORKERS_SECS` seconds (for review).
fn idle_workers() -> std::time::Duration {
    let secs = std::env::var("CRUNCHA_IDLE_WORKERS_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(10 * 60);
    std::time::Duration::from_secs(secs)
}

/// The macOS menu: Tauri's default, except that ⌘W closes the tab (ADR-0024), Close Window
/// moves to ⇧⌘W, and Quit (⌘Q) is our own item (ADR-0032 UI-5): the predefined one sends
/// `terminate:`, which ends the app with no `CloseRequested` and no way for the page to save
/// what it hasn't sent yet. The Edit menu stays, so copy and paste reach the page.
#[cfg(target_os = "macos")]
fn app_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
    let open = MenuItemBuilder::with_id("open", "Open…").accelerator("CmdOrCtrl+O").build(app)?;
    let close_tab = MenuItemBuilder::with_id("close_tab", "Close Tab").accelerator("CmdOrCtrl+W").build(app)?;
    let close_window = MenuItemBuilder::with_id("close_window", "Close Window")
        .accelerator("CmdOrCtrl+Shift+W")
        .build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Quit Cruncha").accelerator("CmdOrCtrl+Q").build(app)?;
    let cruncha = SubmenuBuilder::new(app, "Cruncha")
        .about(None)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .item(&quit)
        .build()?;
    let file = SubmenuBuilder::new(app, "File").item(&open).separator().item(&close_tab).build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let view = SubmenuBuilder::new(app, "View").fullscreen().build()?;
    let window = SubmenuBuilder::new(app, "Window")
        .minimize()
        .maximize()
        .separator()
        .item(&close_window)
        .build()?;
    MenuBuilder::new(app).items(&[&cruncha, &file, &edit, &view, &window]).build()
}

/// Windows and Linux have no default menu: a File menu, so Open (Ctrl+O) and Close Tab
/// (Ctrl+W) reach the page as on macOS, and Exit quits as ⌘Q does. The webview handles copy
/// and paste itself.
#[cfg(not(target_os = "macos"))]
fn app_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
    let open = MenuItemBuilder::with_id("open", "&Open…").accelerator("CmdOrCtrl+O").build(app)?;
    let close_tab = MenuItemBuilder::with_id("close_tab", "&Close Tab").accelerator("CmdOrCtrl+W").build(app)?;
    let exit = MenuItemBuilder::with_id("quit", "E&xit").build(app)?;
    let file = SubmenuBuilder::new(app, "&File").item(&open).separator().item(&close_tab).separator().item(&exit).build()?;
    MenuBuilder::new(app).items(&[&file]).build()
}

/// What a menu item does.
#[derive(Debug, PartialEq, Eq)]
enum MenuAction {
    /// Tell the page (the `menu` event with this payload): it saves first where it must.
    Page(&'static str),
    /// Close the main window (the page's close handler saves first).
    CloseWindow,
}

/// The action of the menu item `id`. Quitting goes to the page like closing a tab
/// (ADR-0032 UI-5): it saves the shown document's edits, or the user chooses to lose them,
/// before it closes the window; the app ends when its last window has gone (`RunEvent::Exit`
/// then releases every document). Nothing in the menu ends the app by itself.
fn menu_action(id: &str) -> Option<MenuAction> {
    match id {
        "close_tab" => Some(MenuAction::Page("close-tab")),
        "open" => Some(MenuAction::Page("open")),
        "quit" => Some(MenuAction::Page("quit")),
        "close_window" => Some(MenuAction::CloseWindow),
        _ => None,
    }
}

/// Quitting from outside the menu on macOS (the Dock's Quit, logging out, an Apple event)
/// sends `terminate:` straight to the application, which tao answers by ending the event loop
/// with no `CloseRequested` (ADR-0032 UI-5). tao's delegate has no
/// `applicationShouldTerminate:`; this adds one that asks the page to quit, as ⌘Q does, and
/// cancels the termination (the page closes the window once the edits are saved or the user
/// chose to lose them; at logout macOS then says Cruncha interrupted it). With no window
/// there is nothing to save and it terminates at once.
#[cfg(target_os = "macos")]
mod mac_quit {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use std::sync::OnceLock;
    use tauri::{AppHandle, Manager};

    static APP: OnceLock<AppHandle> = OnceLock::new();

    /// `NSApplicationTerminateReply`.
    const TERMINATE_CANCEL: usize = 0;
    const TERMINATE_NOW: usize = 1;

    unsafe extern "C-unwind" fn should_terminate(_this: *mut AnyObject, _cmd: Sel, _sender: *mut AnyObject) -> usize {
        match APP.get() {
            Some(app) if app.get_webview_window("main").is_some() => {
                crate::applog::info("app", "quit requested by the system: asking the page");
                super::on_menu(app, "quit");
                TERMINATE_CANCEL
            }
            _ => TERMINATE_NOW,
        }
    }

    /// Install the handler (on the main thread, once the application has launched).
    pub fn install(app: &AppHandle) {
        let _ = APP.set(app.clone());
        let Some(ns_app_class) = AnyClass::get(c"NSApplication") else {
            crate::applog::error("app", "quit handler: no NSApplication class");
            return;
        };
        // SAFETY: called on the main thread from Tauri's setup; the selectors and types are
        // AppKit's (`-(NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)`,
        // NSUInteger is `Q`), and the function has that signature.
        unsafe {
            let ns_app: *mut AnyObject = msg_send![ns_app_class, sharedApplication];
            let delegate: *mut AnyObject = msg_send![ns_app, delegate];
            if delegate.is_null() {
                crate::applog::error("app", "quit handler: the application has no delegate");
                return;
            }
            let class = (*delegate).class() as *const AnyClass as *mut AnyClass;
            let imp: Imp = std::mem::transmute::<unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize, Imp>(should_terminate);
            let added = objc2::ffi::class_addMethod(class, objc2::sel!(applicationShouldTerminate:), imp, c"Q@:@".as_ptr());
            if !added.as_bool() {
                crate::applog::error("app", "quit handler: the delegate already answers applicationShouldTerminate:");
                return;
            }
            // The application reads which delegate methods exist when its delegate is set.
            let _: () = msg_send![ns_app, setDelegate: delegate];
        }
        crate::applog::info("app", "quit handler installed");
    }
}

fn on_menu(app: &AppHandle, id: &str) {
    match menu_action(id) {
        Some(MenuAction::Page(what)) => {
            if what == "quit" && app.get_webview_window("main").is_none() {
                // No page to ask (and so nothing unsaved): end now.
                app.exit(0);
                return;
            }
            if let Err(e) = app.emit("menu", what) {
                applog::error("app", format!("menu {id}: couldn't reach the page: {e}"));
            }
            if what == "quit" {
                // A page that can't answer (hung, not loaded) doesn't keep the app open.
                quit::expect_ack(app);
            }
        }
        Some(MenuAction::CloseWindow) => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.close();
            }
        }
        None => {}
    }
}

/// The in-app agent panel for the open document.
type PanelState = std::sync::Arc<Mutex<agent_panel::Panel>>;

/// The built-in templates (ADR-0014 §4): the bundled resources, or the repository's `templates/`.
fn templates_dir(app: &AppHandle) -> PathBuf {
    if let Ok(res) = app.path().resource_dir() {
        let d = res.join("templates");
        if d.is_dir() {
            return d;
        }
    }
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../templates"))
}

/// The built-in materials library (ADR-0051): the bundled resource, or the repository's.
fn materials_file(app: &AppHandle) -> PathBuf {
    if let Ok(res) = app.path().resource_dir() {
        let f = res.join("materials").join("cruncha.cruncha-materials.json");
        if f.is_file() {
            return f;
        }
    }
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../materials/cruncha.cruncha-materials.json"))
}

/// Cruncha's skills: `CRUNCHA_SKILLS_DIR`, the bundled resources, or the repository's `skills/`.
fn skills_dir(app: &AppHandle) -> PathBuf {
    if let Some(d) = std::env::var_os("CRUNCHA_SKILLS_DIR") {
        return d.into();
    }
    if let Ok(res) = app.path().resource_dir() {
        let d = res.join("skills");
        if d.join("cruncha-core").is_dir() {
            return d;
        }
    }
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../skills"))
}

/// The page received a quit request (`menu` "quit"): sent at once, before it saves or asks
/// anything (`quit.rs`). Deliberately doesn't take the session lock: a long command holding it
/// must not make a page that answered look hung.
#[tauri::command]
fn quit_ack() {
    quit::WATCH.answer();
    applog::info("app", "quit: the page acknowledged the request");
}

#[tauri::command]
fn agent_catalog() -> Vec<agent_panel::AgentDef> {
    agent_panel::catalog()
}

#[tauri::command]
async fn agent_panel_view(p: State<'_, PanelState>) -> Result<agent_panel::PanelView> {
    Ok(p.lock().await.view())
}

/// Start an agent on the open document, in the panel.
#[tauri::command]
async fn agent_start(
    agent_id: String,
    app: AppHandle,
    s: State<'_, Shared>,
    p: State<'_, PanelState>,
) -> Result<agent_panel::PanelView> {
    let agent = agent_panel::catalog()
        .into_iter()
        .find(|a| a.id == agent_id)
        .ok_or_else(|| format!("unknown agent {agent_id}"))?;
    let (doc_id, version, settings) = {
        let mut s = s.lock("agent_start").await;
        s.select(None)?; // the active tab
        let info = s.info().await?;
        (info.id, info.version, s.prefs().agents.clone())
    };
    let allow_outside = settings.allow_outside;
    // The agent's settings: provider and model for the built-in agent, an API key from the
    // Keychain for one set to run on a connection.
    let agent = tauri::async_runtime::spawn_blocking(move || agent_panel::launch_def(agent, &settings))
        .await
        .map_err(|e| e.to_string())?;
    // The conversation acts on another open document only with the user's grant (ADR-0039).
    let grants = std::sync::Arc::new(agents::DocGrants::new(&doc_id));
    let server = cruncha_mcp::http::serve(agents::AppBackend(
        s.inner().clone(),
        format!("ai:{}", agent.id),
        Some(doc_id.clone()),
        Some(grants.clone()),
    ))
    .await
    .map_err(|e| format!("couldn't start the agent server: {e}"))?;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let panel = p.inner().clone();
    let outside = if allow_outside { cruncha_acp::OutsidePolicy::Ask } else { cruncha_acp::OutsidePolicy::Refuse };
    let (generation, events) = panel
        .lock()
        .await
        .start(&agent, &doc_id, version, &data, &skills_dir(&app), server, grants, outside)?;
    let handle = app.clone();
    tauri::async_runtime::spawn(agent_panel::pump(panel.clone(), generation, events, move |view| {
        let _ = handle.emit("agent-panel", view);
    }));
    Ok(panel.lock().await.view())
}

#[tauri::command]
async fn agent_prompt(text: String, p: State<'_, PanelState>) -> Result<agent_panel::PanelView> {
    let mut p = p.lock().await;
    p.prompt(text)?;
    Ok(p.view())
}

#[tauri::command]
async fn agent_cancel(p: State<'_, PanelState>) -> Result<agent_panel::PanelView> {
    let mut p = p.lock().await;
    p.cancel();
    Ok(p.view())
}

#[tauri::command]
async fn agent_stop(p: State<'_, PanelState>) -> Result<agent_panel::PanelView> {
    let mut p = p.lock().await;
    p.stop();
    Ok(p.view())
}

#[tauri::command]
async fn agent_set_option(id: String, value: String, p: State<'_, PanelState>) -> Result<()> {
    p.lock().await.set_option(id, value);
    Ok(())
}

/// Answer a permission prompt with an option id, or `None` to cancel it.
#[tauri::command]
async fn agent_permission(
    id: u64,
    option: Option<String>,
    p: State<'_, PanelState>,
) -> Result<agent_panel::PanelView> {
    let mut p = p.lock().await;
    p.answer(id, option);
    Ok(p.view())
}

/// Answer an agent's request to act on another open document, for this conversation.
#[tauri::command]
async fn agent_allow_document(id: String, allow: bool, p: State<'_, PanelState>) -> Result<agent_panel::PanelView> {
    let mut p = p.lock().await;
    p.answer_document(&id, allow);
    Ok(p.view())
}

/// Delete one of the active document's saved conversations.
#[tauri::command]
async fn agent_delete_conversation(id: String, app: AppHandle, s: State<'_, Shared>) -> Result<()> {
    let doc_id = s.lock("agent_delete_conversation").await.on(None)?.info().await?.id;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    agent_panel::delete_conversation(&data, &doc_id, &id)
}

#[tauri::command]
async fn agent_conversations(
    app: AppHandle,
    s: State<'_, Shared>,
) -> Result<Vec<agent_panel::ConversationSummary>> {
    let doc_id = s.lock("agent_conversations").await.on(None)?.info().await?.id;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(agent_panel::conversations(&data, &doc_id))
}

#[tauri::command]
async fn agent_conversation(
    id: String,
    app: AppHandle,
    s: State<'_, Shared>,
) -> Result<serde_json::Value> {
    let doc_id = s.lock("agent_conversation").await.on(None)?.info().await?.id;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    agent_panel::conversation(&data, &doc_id, &id)
}

#[tauri::command]
async fn agent_server_stop(app: AppHandle, a: State<'_, AgentServer>) -> Result<()> {
    if let Some(server) = a.0.lock().await.take() {
        stop_server(&app, &server);
    }
    Ok(())
}

/// Stop the agent server and remove its connection file.
fn stop_server(app: &AppHandle, server: &cruncha_mcp::http::Server) {
    server.stop();
    if let Ok(data) = app.path().app_data_dir() {
        connection::remove(&connection::path(&data), &server.token);
    }
}
type Result<T> = session::Result<T>;

#[tauri::command]
async fn open_document(path: PathBuf, s: State<'_, Shared>) -> Result<DocInfo> {
    // A new tab (or the document's tab, if it's open). An agent keeps its own document.
    s.lock("open_document").await.open(&path).await
}

/// Names that pasted cells define and the document already defines (ADR-0024).
#[tauri::command]
async fn paste_clashes(cells: Vec<session::SourceView>, doc: Option<String>, s: State<'_, Shared>) -> Result<Vec<session::ClashView>> {
    s.lock("paste_clashes").await.on(doc.as_deref())?.paste_clashes(cells).await
}

/// Make every implied product in the document's calcs explicit, as one commit (ADR-0035 §8).
#[tauri::command]
async fn make_products_explicit(doc: Option<String>, s: State<'_, Shared>) -> Result<session::ExplicitView> {
    s.lock("make_products_explicit").await.on(doc.as_deref())?.make_products_explicit().await
}

/// The cells' sources with names renamed (old → new), each checked; refused if unsafe.
#[tauri::command]
async fn rename_cells(
    cells: Vec<session::SourceView>,
    names: std::collections::BTreeMap<String, String>,
    doc: Option<String>,
    s: State<'_, Shared>,
) -> Result<Vec<String>> {
    s.lock("rename_cells").await.on(doc.as_deref())?.rename_cells(cells, names).await
}

/// Where a regular expression matches in each of the texts the page would search (ADR-0045).
/// It needs nothing of the session, so it doesn't take (or wait for) its lock; and it isn't
/// logged: the pattern and the texts are the document's words.
#[tauri::command]
async fn find_regex(pattern: String, match_case: bool, whole_word: bool, texts: Vec<String>, replacement: Option<String>) -> Result<find::FoundAll> {
    find::find_regex(&pattern, match_case, whole_word, &texts, replacement.as_deref())
}

/// What renaming a variable changes in the document's calc and code cells, checked as an
/// insert's renames are, or why it can't be done (ADR-0045 §3). The editor applies it.
#[tauri::command]
async fn rename_variable(cells: Vec<session::SourceView>, old: String, new: String, doc: Option<String>, s: State<'_, Shared>) -> Result<session::RenamePlan> {
    s.lock("rename_variable").await.on(doc.as_deref())?.rename_variable(cells, &old, &new).await
}

/// The renames that add `suffix` to every name the cells define (one addition on insert).
#[tauri::command]
async fn suffix_names(
    cells: Vec<session::SourceView>,
    suffix: String,
    doc: Option<String>,
    s: State<'_, Shared>,
) -> Result<std::collections::BTreeMap<String, String>> {
    s.lock("suffix_names").await.on(doc.as_deref())?.suffix_names(&cells, &suffix).await
}

/// The open documents, in tab order (ADR-0024).
#[tauri::command]
async fn open_documents(s: State<'_, Shared>) -> Result<Vec<session::OpenDocView>> {
    Ok(s.lock("open_documents").await.documents())
}

/// Switch to a tab.
#[tauri::command]
async fn activate_document(doc: String, s: State<'_, Shared>) -> Result<DocInfo> {
    s.lock("activate_document").await.activate(&doc).await
}

#[tauri::command]
async fn create_document(path: PathBuf, s: State<'_, Shared>) -> Result<DocInfo> {
    s.lock("create_document").await.create(&path).await
}

// ---- Images (ADR-0031) ----

/// Import image files chosen in the file dialog or dropped on the editor. The files are read
/// and decoded off the session lock; only storing them takes it.
#[tauri::command]
async fn import_image_files(
    paths: Vec<String>,
    decision: Option<bool>,
    doc: Option<String>,
    s: State<'_, Shared>,
) -> Result<Vec<session::ImportOutcome>> {
    let prefs = s.lock("import_image_files").await.on(doc.as_deref())?.image_prefs();
    let planned = tokio::task::spawn_blocking(move || session::read_image_files(paths, &prefs, decision))
        .await
        .map_err(|e| e.to_string())?;
    s.lock("import_image_files").await.on(doc.as_deref())?.store_planned(planned).await
}

/// Import a pasted image: its bytes are the request body (not base64); the document, the file
/// name (URI-encoded) and the answer to "reduce?" (`reduce` or `keep`) come as headers.
#[tauri::command]
async fn import_image_bytes(request: tauri::ipc::Request<'_>, s: State<'_, Shared>) -> Result<Vec<session::ImportOutcome>> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("expected the image's bytes".into());
    };
    let header = |k: &str| request.headers().get(k).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let doc = header("x-cruncha-doc");
    let name = header("x-cruncha-name").map(|n| percent_decode(&n)).unwrap_or_default();
    let decision = match header("x-cruncha-decision").as_deref() {
        Some("reduce") => Some(true),
        Some("keep") => Some(false),
        _ => None,
    };
    let bytes = bytes.clone();
    let prefs = s.lock("import_image_bytes").await.on(doc.as_deref())?.image_prefs();
    let planned = tokio::task::spawn_blocking(move || {
        let plan = images::plan(&bytes, &prefs, decision);
        vec![session::ImportFile { name, size: bytes.len(), plan, from: None }]
    })
    .await
    .map_err(|e| e.to_string())?;
    s.lock("import_image_bytes").await.on(doc.as_deref())?.store_planned(planned).await
}

/// `%XX` escapes decoded (a pasted file's name, sent with `encodeURIComponent`).
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Answer "reduce?" for imports that asked (their tokens).
#[tauri::command]
async fn decide_images(tokens: Vec<String>, reduce: bool, s: State<'_, Shared>) -> Result<Vec<session::ImportOutcome>> {
    s.lock("decide_images").await.decide_images(tokens, reduce).await
}

/// Reload from file (ADR-0031 §8): re-import the file the image came from. The file is read
/// and decoded off the session lock.
#[tauri::command]
async fn reload_image(asset: String, doc: Option<String>, s: State<'_, Shared>) -> Result<session::ReloadOutcome> {
    let (source, prefs) = {
        let s = s.lock("reload_image").await;
        let source = s.image_source(&asset).ok_or("this computer doesn't know the file this image came from (it was pasted, or imported elsewhere)")?;
        (source, s.image_prefs())
    };
    let file = tokio::task::spawn_blocking(move || session::read_reload(&source, &prefs)).await.map_err(|e| e.to_string())??;
    match file {
        None => Ok(session::ReloadOutcome::Unchanged),
        Some(f) => s.lock("reload_image").await.on(doc.as_deref())?.store_reload(&asset, f).await,
    }
}

/// What the info strip and Reset edits need about a stored image.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ImageFacts {
    /// Bytes stored.
    bytes: u64,
    /// The image's own orientation (its EXIF tag), what Reset edits returns to.
    orient: u8,
    flip: bool,
    /// The file it was imported from, when this computer knows it (Reload from file).
    source: Option<String>,
}

/// An image's stored size and own orientation, read off the session lock (header only).
#[tauri::command]
async fn image_info(
    asset: String,
    doc: String,
    r: State<'_, std::sync::Arc<images::Renditions>>,
    sources: State<'_, image_sources::Shared>,
) -> Result<ImageFacts> {
    let file = r.asset_file(&doc, &asset).ok_or("the image isn't in this document")?;
    let source = sources.lock().ok().and_then(|m| m.get(&asset).map(|s| s.path.clone()));
    tokio::task::spawn_blocking(move || -> Result<ImageFacts> {
        let bytes = std::fs::metadata(&file).map_err(|e| e.to_string())?.len();
        let (orient, flip) = images::natural_file(&file)?;
        Ok(ImageFacts { bytes, orient, flip, source })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What "Reduce stored size…" would store, or (with `apply`) stores: the image as shown,
/// smaller. Without `apply` only the size comes back (the dialog's "15.2 MB → 0.9 MB").
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn reduce_image(
    asset: String,
    orient: u8,
    flip: bool,
    crop: Option<[u32; 4]>,
    angle: Option<f64>,
    adjust: Option<[f64; 2]>,
    max_edge: u32,
    format: images::ReduceFormat,
    quality: u8,
    apply: bool,
    doc: String,
    s: State<'_, Shared>,
    r: State<'_, std::sync::Arc<images::Renditions>>,
) -> Result<session::ImageView> {
    let file = r.asset_file(&doc, &asset).ok_or("the image isn't in this document")?;
    let view = images::View {
        orient: orient % 4,
        flip,
        crop,
        width: 0,
        print: false,
        angle: images::angle_of(angle.unwrap_or(0.0)),
        adjust: adjust.and_then(|[b, c]| images::adjust_of(b, c)),
    };
    let p = tokio::task::spawn_blocking(move || -> Result<images::Prepared> {
        let src = std::fs::read(&file).map_err(|e| e.to_string())?;
        images::reduce(&src, &view, max_edge, format, quality)
    })
    .await
    .map_err(|e| e.to_string())??;
    if !apply {
        return Ok(session::ImageView::unstored(&p));
    }
    s.lock("reduce_image").await.on(Some(&doc))?.store_reduced(p, &asset).await
}

/// Copy Image: the image as shown (turned, mirrored, cropped; at most `width` pixels wide) onto
/// the system clipboard, for email, other reports and other tools.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn copy_image(
    asset: String,
    orient: u8,
    flip: bool,
    crop: Option<[u32; 4]>,
    width: u32,
    overlay: Option<String>,
    angle: Option<f64>,
    adjust: Option<[f64; 2]>,
    doc: String,
    r: State<'_, std::sync::Arc<images::Renditions>>,
) -> Result<()> {
    let file = r.asset_file(&doc, &asset).ok_or("the image isn't in this document")?;
    let view = images::View {
        orient: orient % 4,
        flip,
        crop,
        width,
        print: false,
        angle: images::angle_of(angle.unwrap_or(0.0)),
        adjust: adjust.and_then(|[b, c]| images::adjust_of(b, c)),
    };
    tokio::task::spawn_blocking(move || -> Result<()> {
        let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
        let (img, _) = images::shown(&bytes, &view)?;
        // As shown: with its annotations (ADR-0031 §11).
        let rgba = match overlay::draw(&img, overlay.as_deref().unwrap_or("[]"))? {
            Some(drawn) => drawn,
            None => img.to_rgba8(),
        };
        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
        let mut clip = arboard::Clipboard::new().map_err(|e| format!("can't reach the clipboard: {e}"))?;
        clip.set_image(arboard::ImageData { width: w, height: h, bytes: std::borrow::Cow::Owned(rgba.into_raw()) })
            .map_err(|e| format!("can't copy the image: {e}"))?;
        applog::info("image", format!("copied {} to the clipboard ({w}×{h})", &asset[..12]));
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Bytes of image renditions in the cache (Settings → Images).
#[tauri::command]
async fn image_cache_bytes(s: State<'_, Shared>) -> Result<u64> {
    Ok(s.lock("image_cache_bytes").await.image_cache_bytes())
}

#[tauri::command]
async fn clear_image_cache(s: State<'_, Shared>) -> Result<u64> {
    Ok(s.lock("clear_image_cache").await.clear_image_cache())
}

/// A `cruncha-image://localhost/<doc>/<asset>?o=…&f=…&c=…&w=…` request: the asset's rendition,
/// found and made without the session lock (ADR-0031 §4).
fn image_response(renditions: &images::Renditions, uri: &tauri::http::Uri) -> tauri::http::Response<Vec<u8>> {
    let fail = |status: u16, why: &str| {
        tauri::http::Response::builder()
            .status(status)
            .header("Content-Type", "text/plain")
            .body(why.as_bytes().to_vec())
            .unwrap()
    };
    let mut parts = uri.path().trim_start_matches('/').split('/');
    let (Some(doc), Some(asset), None) = (parts.next(), parts.next(), parts.next()) else {
        return fail(400, "bad image address");
    };
    let Some(file) = renditions.asset_file(doc, asset) else {
        return fail(404, "no such image in an open document");
    };
    let view = images::View::from_query(uri.query().unwrap_or_default());
    match renditions.get(asset, &file, &view) {
        Ok((bytes, mime)) => tauri::http::Response::builder()
            .status(200)
            .header("Content-Type", mime)
            // The address names everything that made the rendition, and assets never change.
            .header("Cache-Control", "max-age=31536000, immutable")
            .header("X-Content-Type-Options", "nosniff")
            .body(bytes)
            .unwrap(),
        Err(e) => {
            applog::warn("image", format!("rendition of {} failed: {e}", &asset[..12]));
            fail(500, &e)
        }
    }
}

#[tauri::command]
async fn commit(
    changes: Vec<ChangeView>,
    message: String,
    base: u64,
    doc: Option<String>, s: State<'_, Shared>,
) -> Result<CommitView> {
    // The page's saves name their document and the version they were made in (ADR-0032 UI-1).
    let doc = doc.ok_or_else(|| "a save must name its document".to_string())?;
    s.lock("commit").await.on(Some(&doc))?.commit_seen(changes, &message, base).await
}

#[tauri::command]
async fn results(at: At, doc: Option<String>, s: State<'_, Shared>) -> Result<HashMap<String, CellResult>> {
    s.lock("results").await.on(doc.as_deref())?.results(&at).await
}

#[tauri::command]
async fn snapshot(name: String, note: String, doc: Option<String>, s: State<'_, Shared>) -> Result<DocInfo> {
    s.lock("snapshot").await.on(doc.as_deref())?.snapshot(&name, &note).await
}

#[tauri::command]
async fn restore(at: At, doc: Option<String>, s: State<'_, Shared>) -> Result<CommitView> {
    s.lock("restore").await.on(doc.as_deref())?.restore(&at).await
}

#[tauri::command]
async fn preview_calc(source: String, doc: Option<String>, s: State<'_, Shared>) -> Result<CellResult> {
    s.lock("preview_calc").await.on(doc.as_deref())?.preview_calc(&source)
}

/// A `plot` calc's chart read at `x` (ADR-0050 §4): the engine's values there, not the samples'.
#[tauri::command]
async fn chart_probe(source: String, x: f64, doc: Option<String>, s: State<'_, Shared>) -> Result<engine::ProbeView> {
    s.lock("chart_probe").await.on(doc.as_deref())?.chart_probe(&source, x)
}

#[tauri::command]
async fn create_sample_document(path: PathBuf, s: State<'_, Shared>) -> Result<DocInfo> {
    s.lock("create_sample_document").await.create_sample(&path).await
}

#[tauri::command]
async fn close_document(
    doc: Option<String>, s: State<'_, Shared>,
    p: State<'_, PanelState>,
) -> Result<Option<PruneView>> {
    let mut s = s.lock("close_document").await;
    s.select(doc.as_deref())?;
    // The agent working on this document stops with it.
    let closing = s.info().await.ok().map(|i| i.id);
    let mut panel = p.lock().await;
    if closing.is_some() && panel.doc_id() == closing {
        panel.stop();
    }
    drop(panel);
    Ok(s.close().await)
}

#[tauri::command]
async fn document_info(doc: Option<String>, s: State<'_, Shared>) -> Result<Option<DocInfo>> {
    let mut s = s.lock("document_info").await;
    s.select(doc.as_deref())?;
    if !s.is_open() {
        return Ok(None);
    }
    s.info().await.map(Some)
}

#[tauri::command]
async fn cells(version: Option<u64>, doc: Option<String>, s: State<'_, Shared>) -> Result<Vec<Cell>> {
    s.lock("cells").await.on(doc.as_deref())?.cells(version).await
}

#[tauri::command]
async fn cells_at_ref(name: String, doc: Option<String>, s: State<'_, Shared>) -> Result<Vec<Cell>> {
    s.lock("cells_at_ref").await.on(doc.as_deref())?.cells_at_ref(&name).await
}

#[tauri::command]
async fn history(doc: Option<String>, s: State<'_, Shared>) -> Result<Vec<VersionView>> {
    s.lock("history").await.on(doc.as_deref())?.history().await
}

#[tauri::command]
async fn get_prefs(s: State<'_, Shared>) -> Result<Prefs> {
    Ok(s.lock("get_prefs").await.prefs().clone())
}

#[tauri::command]
async fn forget_recent(path: String, s: State<'_, Shared>) -> Result<()> {
    s.lock("forget_recent").await.forget_recent(&path)
}

#[tauri::command]
async fn set_prefs(mut prefs: Prefs, s: State<'_, Shared>) -> Result<()> {
    let mut s = s.lock("set_prefs").await;
    // The recent and trusted lists are the backend's; the front end's copy may be stale.
    prefs.recent = s.prefs().recent.clone();
    prefs.trusted = s.prefs().trusted.clone();
    prefs.trusted_paths = s.prefs().trusted_paths.clone();
    prefs.open_tabs = s.prefs().open_tabs.clone();
    prefs.active_tab = s.prefs().active_tab.clone();
    // Connections are changed only by their own commands (their keys live in the Keychain).
    prefs.agents.connections = s.prefs().agents.connections.clone();
    s.set_prefs(prefs)
}

#[tauri::command]
async fn forget_trusted(id: String, s: State<'_, Shared>) -> Result<Prefs> {
    let mut s = s.lock("forget_trusted").await;
    s.forget_trusted(&id)?;
    Ok(s.prefs().clone())
}

#[tauri::command]
async fn python_env(s: State<'_, Shared>) -> Result<session::PythonEnv> {
    Ok(s.lock("python_env").await.python_env())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderView {
    id: &'static str,
    label: &'static str,
    /// The API key's environment variable (empty: no key needed).
    key_var: &'static str,
}

#[tauri::command]
fn providers() -> Vec<ProviderView> {
    agent_panel::PROVIDERS
        .iter()
        .map(|&(id, label, key_var)| ProviderView { id, label, key_var })
        .collect()
}

/// Where each connection's key comes from. Reads the Keychain (which may ask the user once).
#[tauri::command]
async fn connection_keys(s: State<'_, Shared>) -> Result<HashMap<String, secrets::KeySource>> {
    let conns = s.lock("connection_keys").await.prefs().agents.connections.clone();
    tauri::async_runtime::spawn_blocking(move || {
        conns
            .iter()
            .map(|c| (c.id.clone(), secrets::source(agent_panel::provider_key_var(&c.provider), &c.key_account())))
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

/// Add a provider account; its key (if given) goes to the Keychain, never to a file.
#[tauri::command]
async fn connection_add(
    provider: String,
    name: String,
    base_url: String,
    key: String,
    s: State<'_, Shared>,
) -> Result<Prefs> {
    if !agent_panel::PROVIDERS.iter().any(|p| p.0 == provider) {
        return Err(format!("unknown provider {provider}"));
    }
    let mut s = s.lock("connection_add").await;
    let mut prefs = s.prefs().clone();
    let taken = |id: &str| prefs.agents.connections.iter().any(|c| c.id == id);
    let mut id = provider.clone();
    let mut n = 2;
    while taken(&id) {
        id = format!("{provider}-{n}");
        n += 1;
    }
    let label = agent_panel::PROVIDERS.iter().find(|p| p.0 == provider).map(|p| p.1).unwrap_or_default();
    let conn = agent_panel::Connection {
        id,
        provider,
        name: if name.trim().is_empty() { label.to_owned() } else { name.trim().to_owned() },
        base_url: base_url.trim().to_owned(),
    };
    if !key.trim().is_empty() {
        let (account, key) = (conn.key_account(), key.clone());
        tauri::async_runtime::spawn_blocking(move || secrets::set(&account, &key))
            .await
            .map_err(|e| e.to_string())??;
    }
    prefs.agents.connections.push(conn);
    s.set_prefs(prefs)?;
    Ok(s.prefs().clone())
}

/// Replace a connection's key in the Keychain.
#[tauri::command]
async fn connection_set_key(id: String, key: String, s: State<'_, Shared>) -> Result<()> {
    let conn = s
        .lock("connection_set_key")
        .await
        .prefs()
        .agents
        .connections
        .iter()
        .find(|c| c.id == id)
        .cloned()
        .ok_or_else(|| format!("no connection {id}"))?;
    tauri::async_runtime::spawn_blocking(move || secrets::set(&conn.key_account(), &key))
        .await
        .map_err(|e| e.to_string())?
}

/// Remove a connection and its key; agents that used it go back to their own login.
#[tauri::command]
async fn connection_remove(id: String, s: State<'_, Shared>) -> Result<Prefs> {
    let mut s = s.lock("connection_remove").await;
    let mut prefs = s.prefs().clone();
    let Some(conn) = prefs.agents.connections.iter().find(|c| c.id == id).cloned() else {
        return Ok(prefs);
    };
    tauri::async_runtime::spawn_blocking(move || secrets::delete(&conn.key_account()))
        .await
        .map_err(|e| e.to_string())??;
    prefs.agents.connections.retain(|c| c.id != id);
    for p in prefs.agents.agents.values_mut() {
        if p.connection.as_deref() == Some(id.as_str()) {
            p.connection = None;
        }
    }
    s.set_prefs(prefs)?;
    Ok(s.prefs().clone())
}

/// Start an agent briefly to list its models, and remember them for Settings.
#[tauri::command]
async fn agent_models(agent_id: String, app: AppHandle, s: State<'_, Shared>) -> Result<Prefs> {
    let def = agent_panel::catalog()
        .into_iter()
        .find(|a| a.id == agent_id)
        .ok_or_else(|| format!("unknown agent {agent_id}"))?;
    let settings = s.lock("agent_models").await.prefs().agents.clone();
    let def = tauri::async_runtime::spawn_blocking(move || agent_panel::launch_def(def, &settings))
        .await
        .map_err(|e| e.to_string())?;
    let cwd = app.path().app_data_dir().map_err(|e| e.to_string())?.join("agents").join("probe");
    let models = agent_panel::probe_models(&def, &cwd, std::time::Duration::from_secs(90)).await?;
    let mut s = s.lock("agent_models").await;
    let mut prefs = s.prefs().clone();
    prefs.agents.agents.entry(agent_id).or_default().known_models = models;
    s.set_prefs(prefs)?;
    Ok(s.prefs().clone())
}

#[tauri::command]
async fn document_settings(doc: Option<String>, s: State<'_, Shared>) -> Result<session::DocumentSettings> {
    s.lock("document_settings").await.on(doc.as_deref())?.document_settings().await
}

#[tauri::command]
async fn set_document_settings(settings: session::DocumentSettings, doc: Option<String>, s: State<'_, Shared>) -> Result<CommitView> {
    s.lock("set_document_settings").await.on(doc.as_deref())?.set_document_settings(settings).await
}

#[tauri::command]
async fn set_document_retention(
    policy: Option<Retention>,
    doc: Option<String>, s: State<'_, Shared>,
) -> Result<DocInfo> {
    s.lock("set_document_retention").await.on(doc.as_deref())?.set_document_retention(policy).await
}

#[tauri::command]
async fn archive_preview(cutoff: u64, doc: Option<String>, s: State<'_, Shared>) -> Result<session::ArchivePreviewView> {
    s.lock("archive_preview").await.on(doc.as_deref())?.archive_preview(cutoff).await
}

/// Archive the oldest snapshot groups, up to the one starting at `cutoff` (ADR-0023).
#[tauri::command]
async fn archive_history(cutoff: u64, doc: Option<String>, s: State<'_, Shared>) -> Result<DocInfo> {
    s.lock("archive_history").await.on(doc.as_deref())?.archive(cutoff).await
}

/// The save log: removed saves, oldest first; with `cell`, those that wrote it.
#[tauri::command]
async fn archived_saves(cell: Option<String>, doc: Option<String>, s: State<'_, Shared>) -> Result<Vec<session::ArchivedSaveView>> {
    s.lock("archived_saves").await.on(doc.as_deref())?.archived(cell.as_deref()).await
}

#[tauri::command]
async fn retention_preview(policy: Option<Retention>, doc: Option<String>, s: State<'_, Shared>) -> Result<PreviewView> {
    s.lock("retention_preview").await.on(doc.as_deref())?.retention_preview(policy).await
}

#[tauri::command]
async fn python_status(doc: Option<String>, s: State<'_, Shared>) -> Result<Option<PythonStatus>> {
    let mut s = s.lock("python_status").await;
    s.select(doc.as_deref())?;
    if !s.is_open() {
        return Ok(None);
    }
    s.python_status_full().await.map(Some)
}

/// Set up the Python environment (minutes on first use; progress as `python-setup` events).
/// The session isn't locked meanwhile, so editing goes on.
#[tauri::command]
async fn setup_python(app: AppHandle, doc: Option<String>, s: State<'_, Shared>) -> Result<HashMap<String, CellResult>> {
    let base = s.lock("setup_python").await.on(doc.as_deref())?.python_base();
    let progress = |p: cruncha_kernel_py::env::Progress| {
        let _ = app.emit("python-setup", p);
    };
    cruncha_kernel_py::env::setup(&base, python::LOCK, progress).await?;
    let mut s = s.lock("setup_python").await;
    s.select(doc.as_deref())?;
    if !s.is_open() {
        return Ok(HashMap::new());
    }
    s.python_ready().await
}

/// Set up Rust for Rust cells (ADR-0006): Cruncha's own toolchain, then a first build of the
/// prelude (a minute or two; progress as `rust-setup` events). The session isn't locked meanwhile.
/// The calc language's function reference (`cruncha_eval::REFERENCE`).
/// One name of the backslash completion and the Symbols palette (ADR-0052,
/// `cruncha_lang::symbols`).
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SymbolView {
    name: &'static str,
    text: &'static str,
    group: &'static str,
    /// Calcs read it (else it is for text: prose, descriptions, captions).
    calc: bool,
    note: &'static str,
}

#[tauri::command]
fn symbol_table() -> Vec<SymbolView> {
    use cruncha_lang::symbols::{SYMBOLS, TEXT_ONLY};
    SYMBOLS
        .iter()
        .map(|s| SymbolView {
            name: s.name,
            text: s.text,
            group: s.group.title(),
            calc: !s.note.starts_with("text only"),
            note: if s.note == TEXT_ONLY { "" } else { s.note },
        })
        .collect()
}

/// The units a calc can use, for the Units palette (from `cruncha_units::catalog`).
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct UnitCatalog {
    quantities: Vec<QuantityView>,
    prefixes: Vec<PrefixView>,
    units: Vec<UnitView>,
}

#[derive(serde::Serialize)]
struct QuantityView {
    name: &'static str,
    si: &'static str,
}

#[derive(serde::Serialize)]
struct PrefixView {
    symbol: &'static str,
    word: &'static str,
    factor: f64,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct UnitView {
    name: &'static str,
    aliases: Vec<&'static str>,
    quantity: &'static str,
    si_factor: f64,
    gauge: f64,
    prefixes: Option<&'static str>,
    currency: Option<&'static str>,
}

#[tauri::command]
fn unit_catalog() -> UnitCatalog {
    use cruncha_units::catalog;
    let units = catalog::catalog();
    UnitCatalog {
        quantities: catalog::QUANTITIES
            .iter()
            .filter(|q| units.iter().any(|u| u.quantity == q.name))
            .map(|q| QuantityView { name: q.name, si: q.si })
            .collect(),
        prefixes: catalog::prefixes()
            .iter()
            .map(|&(symbol, word, factor)| PrefixView { symbol, word, factor })
            .collect(),
        units: units
            .into_iter()
            .map(|u| UnitView {
                name: u.name,
                aliases: u.aliases,
                quantity: u.quantity,
                si_factor: u.si_factor,
                gauge: u.gauge,
                prefixes: u.prefixes,
                currency: u.currency,
            })
            .collect(),
    }
}

#[tauri::command]
fn function_reference() -> Result<serde_json::Value> {
    serde_json::from_str(cruncha_eval::REFERENCE).map_err(|e| e.to_string())
}

#[tauri::command]
async fn setup_rust(app: AppHandle, doc: Option<String>, s: State<'_, Shared>) -> Result<HashMap<String, CellResult>> {
    let base = s.lock("setup_rust").await.on(doc.as_deref())?.rust_base();
    let progress = |step: cruncha_kernel_rs::env::Step| {
        let _ = app.emit("rust-setup", step);
    };
    cruncha_kernel_rs::env::setup(&base, progress).await?;
    let mut s = s.lock("setup_rust").await;
    s.select(doc.as_deref())?;
    if !s.is_open() {
        return Ok(HashMap::new());
    }
    s.rust_ready().await
}

#[tauri::command]
async fn trust_document(doc: Option<String>, remember: Option<bool>, s: State<'_, Shared>) -> Result<HashMap<String, CellResult>> {
    // `remember`: "Always trust this document" (the default); false: "Run this time" (ADR-0038).
    s.lock("trust_document").await.on(doc.as_deref())?.trust_document(remember.unwrap_or(true)).await
}

#[tauri::command]
async fn run_python(
    ids: Option<Vec<String>>,
    doc: Option<String>, s: State<'_, Shared>,
) -> Result<HashMap<String, CellResult>> {
    s.lock("run_python").await.on(doc.as_deref())?.run_python(ids).await
}

#[tauri::command]
async fn stop_python(doc: Option<String>, s: State<'_, Shared>) -> Result<()> {
    s.lock("stop_python").await.on(doc.as_deref())?.stop_python()
}

#[tauri::command]
async fn restart_python(doc: Option<String>, s: State<'_, Shared>) -> Result<HashMap<String, CellResult>> {
    s.lock("restart_python").await.on(doc.as_deref())?.restart_python().await
}

/// The `cruncha_worker` package: `CRUNCHA_WORKER_DIR`, the app's bundled resources, or the
/// repository's `python/` (development builds).
fn worker_dir(app: &tauri::App) -> PathBuf {
    if let Some(d) = std::env::var_os("CRUNCHA_WORKER_DIR") {
        return d.into();
    }
    if let Ok(res) = app.path().resource_dir() {
        let d = res.join("python");
        if d.join("cruncha_worker").is_dir() {
            return d;
        }
    }
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../python"))
}

#[tauri::command]
async fn report_settings(doc: Option<String>, s: State<'_, Shared>) -> Result<report::ReportSettings> {
    s.lock("report_settings").await.on(doc.as_deref())?.report_settings().await
}

#[tauri::command]
async fn set_report_settings(
    settings: report::ReportSettings,
    doc: Option<String>, s: State<'_, Shared>,
) -> Result<CommitView> {
    s.lock("set_report_settings").await.on(doc.as_deref())?.set_report_settings(settings).await
}

/// What an export produced.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportView {
    path: String,
    pages: usize,
    bytes: usize,
    ms: f64,
    /// Checks that fail, errors, and cells not calculated (the cover's summary).
    problems: usize,
    /// Python cells were still running when the wait ran out.
    timed_out: bool,
    /// Figures printed as FIGURE NOT RENDERED (the app hadn't drawn them; ADR-0017 §4).
    figures_missing: usize,
    /// Image blocks printed as IMAGE MISSING (ADR-0031 §6).
    images_missing: usize,
    /// Calcs printed as plain text: their TeX couldn't be converted (REP-4; noted on the page).
    math_as_text: usize,
    /// Typst's warnings, e.g. characters no report font has (printed as boxes; REP-3).
    warnings: Vec<String>,
    /// The report has Chinese, Japanese or Korean text and the font isn't downloaded
    /// (ADR-0041): the page offers the download, then exports again.
    font_needed: Option<report_fonts::FontNeed>,
}

/// Typeset a version to a PDF at `path`: the latest (`at` absent), a past version or a
/// snapshot. For the latest, waits (up to two minutes) for Python cells that are due to run,
/// so the report shows their results; a past version uses its stored results and runs
/// nothing. Whatever isn't computed is printed as NOT CALCULATED.
#[tauri::command]
async fn export_report(path: PathBuf, at: Option<At>, doc: Option<String>, s: State<'_, Shared>) -> Result<ExportView> {
    let start = std::time::Instant::now();
    let mut timed_out = false;
    let at = at.unwrap_or_default();
    let latest = at.ref_name.is_none() && at.version.is_none();
    if latest {
        loop {
            // The session lock is taken per check, so the window stays usable while Python runs.
            if !s.lock("export_report").await.on(doc.as_deref())?.python_busy().await? {
                break;
            }
            if start.elapsed() > std::time::Duration::from_secs(120) {
                timed_out = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    }
    let (report, files) = s.lock("export_report").await.on(doc.as_deref())?.report_at(&at).await?;
    let report::Counts { problems, figures_missing, images_missing, math_as_text } = report::counts(&report);
    let rendered = tokio::task::spawn_blocking(move || {
        cruncha_report::render_in(cruncha_report::CALC_PACKAGE, &report, files, &report_fonts::extra())
    })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    std::fs::write(&path, &rendered.pdf).map_err(|e| format!("couldn't write {}: {e}", path.display()))?;
    if !rendered.warnings.is_empty() || math_as_text > 0 {
        // Counts only: a warning can quote document text (a character no font has).
        applog::warn("report", format!("export: {} typesetting warnings, {math_as_text} calcs printed as text", rendered.warnings.len()));
    }
    Ok(ExportView {
        path: path.display().to_string(),
        pages: rendered.pages,
        bytes: rendered.pdf.len(),
        ms: start.elapsed().as_secs_f64() * 1e3,
        problems,
        timed_out,
        figures_missing,
        images_missing,
        math_as_text,
        font_needed: report_fonts::need(&rendered.missing, report_fonts::status().installed),
        warnings: rendered.warnings,
    })
}

/// The fonts a report can download (ADR-0041): Settings → Reports shows them.
#[tauri::command]
async fn report_fonts_status(s: State<'_, Shared>) -> Result<report_fonts::FontStatus> {
    let _s = s.lock("report_fonts_status").await;
    Ok(report_fonts::status())
}

/// Download the pinned Noto Sans CJK fonts (only ever when the user asked), with progress as
/// `report-fonts` events `[done, total]` in bytes. A file that doesn't match its pin isn't kept.
#[tauri::command]
async fn download_report_fonts(app: AppHandle) -> Result<report_fonts::FontStatus> {
    let dir = report_fonts::dir().ok_or("the app's data folder isn't known")?;
    let op = applog::Op::new("report", "download the CJK fonts");
    let r = report_fonts::download(&dir, report_fonts::CJK_URL, &report_fonts::CJK, |done, total| {
        let _ = app.emit("report-fonts", (done, total));
    })
    .await;
    drop(op);
    if let Err(e) = &r {
        applog::warn("report", format!("the CJK fonts weren't downloaded: {e}"));
    }
    r?;
    report_fonts::reload();
    Ok(report_fonts::status())
}

/// The figures a report of `at` needs drawn first (ADR-0017 §4): the front end draws each in
/// a figure frame and hands back its SVG with `put_figure`.
#[tauri::command]
async fn figures_to_render(at: Option<At>, doc: Option<String>, s: State<'_, Shared>) -> Result<Vec<figures::FigureJob>> {
    s.lock("figures_to_render").await.on(doc.as_deref())?.figures_to_render(&at.unwrap_or_default()).await
}

#[tauri::command]
async fn put_figure(key: String, svg: String, s: State<'_, Shared>) -> Result<()> {
    s.lock("put_figure").await.put_figure(&key, &svg)
}

/// Open a file with the system's default application (the exported PDF).
#[tauri::command]
fn open_path(path: PathBuf) -> Result<()> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(&path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("couldn't open {}: {e}", path.display()))
}

/// Open a link from a prose cell in the system's browser (or mail app): http, https and
/// mailto only, so a document can't make the app open a file or another scheme.
#[tauri::command]
fn open_url(url: String) -> Result<()> {
    let url = cruncha_prose::safe_href(&url).ok_or_else(|| format!("not a web or mail link: {url}"))?;
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(&url)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("couldn't open {url}: {e}"))
}

/// A cell made from pasted Markdown.
#[derive(serde::Serialize)]
struct PastedCell {
    kind: &'static str,
    source: String,
    /// The cell's attributes from the fence (`{description="…"}`).
    attrs: serde_json::Value,
}

/// A fence's attributes as a cell's: only `description` for now (ADR-0014 §1).
fn fence_attrs(mut attrs: std::collections::BTreeMap<String, String>) -> serde_json::Value {
    match attrs.remove("description") {
        Some(d) if !d.trim().is_empty() => serde_json::json!({ "description": d.trim() }),
        _ => serde_json::json!({}),
    }
}

/// Pasted Markdown as cells: prose blocks (as the editor stores them), and fenced `calc`
/// lines and `python`/`rust`/`tex` blocks as their own cells.
#[tauri::command]
fn markdown_cells(markdown: String) -> Vec<PastedCell> {
    cruncha_prose::from_markdown(&markdown)
        .into_iter()
        .map(|p| match p {
            cruncha_prose::Piece::Prose(b) => PastedCell { kind: "prose", source: cruncha_prose::to_json(&b), attrs: serde_json::json!({}) },
            cruncha_prose::Piece::Calc { source, attrs } => PastedCell { kind: "calc", source, attrs: fence_attrs(attrs) },
            cruncha_prose::Piece::Code { lang, source, attrs } => PastedCell {
                attrs: fence_attrs(attrs),
                kind: match lang.as_str() {
                    "rust" => "rust",
                    "tex" => "tex",
                    _ => "python",
                },
                source,
            },
        })
        .collect()
}

/// The open document's proposals (ADR-0016), newest first, with "if accepted" results.
#[tauri::command]
async fn proposals(doc: Option<String>, s: State<'_, Shared>) -> Result<Vec<proposals::ProposalView>> {
    s.lock("proposals").await.on(doc.as_deref())?.proposals().await
}

/// Accept a proposal: one commit by the user. `force` accepts a stale one anyway.
#[tauri::command]
async fn accept_proposal(id: String, force: bool, doc: Option<String>, s: State<'_, Shared>) -> Result<CommitView> {
    s.lock("accept_proposal").await.on(doc.as_deref())?.accept_proposal(&id, force).await
}

#[tauri::command]
async fn reject_proposal(id: String, note: String, doc: Option<String>, s: State<'_, Shared>) -> Result<proposals::ProposalView> {
    s.lock("reject_proposal").await.on(doc.as_deref())?.reject_proposal(&id, &note).await
}

#[tauri::command]
async fn prune_now(doc: Option<String>, s: State<'_, Shared>) -> Result<Option<PruneView>> {
    s.lock("prune_now").await.on(doc.as_deref())?.prune_now().await
}

/// Drop the open document's stored code-cell results (ADR-0018).
#[tauri::command]
async fn clear_results(doc: Option<String>, s: State<'_, Shared>) -> Result<DocInfo> {
    s.lock("clear_results").await.on(doc.as_deref())?.clear_results().await
}

// ---------------------------------------------------------------------------------------
// Templates and snippets (ADR-0014 §4, §5)

/// Both template libraries, the user's first.
#[tauri::command]
async fn templates(s: State<'_, Shared>) -> Result<Vec<library::TemplateSummary>> {
    Ok(s.lock("templates").await.templates())
}

/// One template: its cells, references, validation and worked examples.
#[tauri::command]
async fn template(key: String, s: State<'_, Shared>) -> Result<library::TemplateDetail> {
    s.lock("template").await.template(&key)
}

/// A table template with the cells a row inserts (ADR-0027 §2): its line, the values of
/// `columns` (all when omitted), then the template's own cells.
#[tauri::command]
async fn template_row(key: String, row: String, columns: Option<Vec<String>>, s: State<'_, Shared>) -> Result<library::TemplateDetail> {
    s.lock("template_row").await.template_row(&key, &row, columns.as_deref())
}

/// A template's figure as a PNG data URL (ADR-0049 §3): the app theme's colours, one label
/// highlighted; `scale` × its own size.
#[tauri::command]
async fn template_figure(key: String, dark: bool, highlight: Option<String>, scale: f64, s: State<'_, Shared>) -> Result<String> {
    s.lock("template_figure").await.template_figure(&key, dark, highlight.as_deref(), scale)
}

/// A template's figure relabelled with an insert's renames, stored in the document (ADR-0049 §4).
#[tauri::command]
async fn template_figure_cell(
    key: String,
    renames: std::collections::BTreeMap<String, String>,
    doc: Option<String>,
    s: State<'_, Shared>,
) -> Result<library::FigureCell> {
    s.lock("template_figure_cell").await.on(doc.as_deref())?.template_figure_cell(&key, &renames).await
}

/// A set of constants with the cells the named constants insert (ADR-0043 §1): one calc each.
#[tauri::command]
async fn template_constants(key: String, names: Vec<String>, s: State<'_, Shared>) -> Result<library::TemplateDetail> {
    s.lock("template_constants").await.template_constants(&key, &names)
}

/// Every materials library with its materials (ADR-0051 §3).
#[tauri::command]
async fn materials_list(s: State<'_, Shared>) -> Result<Vec<materials::LibraryView>> {
    Ok(s.lock("materials_list").await.materials_list())
}

/// One material's page: its properties, curves, fits and facts, each with its pick key.
#[tauri::command]
async fn material(library: String, id: String, s: State<'_, Shared>) -> Result<materials::MaterialView> {
    s.lock("material").await.material(&library, &id)
}

/// The cells a material's picks insert, or its whole record (`picks` absent) (ADR-0051 §4).
#[tauri::command]
async fn material_insert(library: String, id: String, picks: Option<Vec<String>>, s: State<'_, Shared>) -> Result<library::TemplateDetail> {
    s.lock("material_insert").await.material_insert(&library, &id, picks.as_deref())
}

/// Copy a materials library file into the user's folder; its key.
#[tauri::command]
async fn add_materials_library(path: String, s: State<'_, Shared>) -> Result<String> {
    s.lock("add_materials_library").await.add_materials_library(&path)
}

// ---------------------------------------------------------------------------------------
// The debug log (ADR-0029)

/// One record from the page: a user action, an error, a stall.
#[derive(serde::Deserialize)]
struct PageRecord {
    level: String,
    category: String,
    message: String,
}

/// Records from the page, in a batch.
#[tauri::command]
fn log_write(records: Vec<PageRecord>) {
    for r in records {
        let level = applog::Level::parse(&r.level).unwrap_or(applog::Level::Info);
        let category = if r.category.starts_with("ui") { r.category } else { format!("ui.{}", r.category) };
        applog::log(level, &category, r.message);
    }
}

/// The records in memory after `since` (0: all), for the Log viewer.
#[tauri::command]
fn log_records(since: u64) -> Vec<applog::Record> {
    applog::records(since)
}

/// The log file's path and its last `bytes` (Earlier sessions).
#[tauri::command]
fn log_file(bytes: Option<u64>) -> Result<(String, String)> {
    let path = applog::path().ok_or("the debug log isn't open")?;
    let text = applog::read_tail(&path, bytes.unwrap_or(400 * 1024)).map_err(|e| e.to_string())?;
    Ok((path.display().to_string(), text))
}

/// Show the log file in Finder (Explorer on Windows; its folder elsewhere).
#[tauri::command]
fn log_reveal() -> Result<()> {
    let path = applog::path().ok_or("the debug log isn't open")?;
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg("-R").arg(&path);
        c
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("explorer");
        c.arg(format!("/select,{}", path.display()));
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path.parent().unwrap_or(&path));
        c
    };
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Write the Log viewer's shown records to a file the user chose (Save as…).
#[tauri::command]
fn log_save(path: PathBuf, text: String) -> Result<()> {
    std::fs::write(&path, text).map_err(|e| format!("Couldn't save {}: {e}", path.display()))
}

/// Save cells from the editor as a new snippet; returns its key.
#[tauri::command]
async fn template_save(details: library::Details, cells: Vec<library::CellView>, doc: Option<String>, s: State<'_, Shared>) -> Result<String> {
    let mut s = s.lock("template_save").await;
    let assets = if s.is_open() { s.on(doc.as_deref())?.snippet_assets(&cells).await? } else { vec![] };
    s.library().save_snippet(&details, &cells, assets)
}

/// Replace a snippet's cells with the editor's selection.
#[tauri::command]
async fn template_update_cells(key: String, cells: Vec<library::CellView>, doc: Option<String>, s: State<'_, Shared>) -> Result<String> {
    let mut s = s.lock("template_update_cells").await;
    let assets = if s.is_open() { s.on(doc.as_deref())?.snippet_assets(&cells).await? } else { vec![] };
    s.library().update_cells(&key, &cells, assets)
}

/// Store a template's images (ADR-0031 item 13) in the document before inserting its cells.
#[tauri::command]
async fn template_store_assets(key: String, doc: Option<String>, s: State<'_, Shared>) -> Result<usize> {
    s.lock("template_store_assets").await.on(doc.as_deref())?.store_template_assets(&key).await
}

/// Change a snippet's title, summary, category and tags; returns its (new) key.
#[tauri::command]
async fn template_update_details(key: String, details: library::Details, s: State<'_, Shared>) -> Result<String> {
    s.lock("template_update_details").await.library().update_details(&key, &details)
}

#[tauri::command]
async fn template_duplicate(key: String, s: State<'_, Shared>) -> Result<String> {
    s.lock("template_duplicate").await.library().duplicate(&key)
}

/// Move a snippet to the library's trash.
#[tauri::command]
async fn template_delete(key: String, s: State<'_, Shared>) -> Result<()> {
    s.lock("template_delete").await.library().delete(&key)
}

#[tauri::command]
async fn template_hide(id: String, hidden: bool, s: State<'_, Shared>) -> Result<()> {
    s.lock("template_hide").await.hide_template(&id, hidden)
}

#[tauri::command]
async fn template_trash(s: State<'_, Shared>) -> Result<Vec<library::TrashedView>> {
    Ok(s.lock("template_trash").await.library().trash())
}

#[tauri::command]
async fn template_restore(name: String, s: State<'_, Shared>) -> Result<String> {
    s.lock("template_restore").await.library().restore(&name)
}

#[tauri::command]
async fn template_empty_trash(s: State<'_, Shared>) -> Result<()> {
    s.lock("template_empty_trash").await.library().empty_trash()
}

/// Copy `.cruncha.md` files into the user's library.
#[tauri::command]
async fn template_import(paths: Vec<PathBuf>, s: State<'_, Shared>) -> Result<Vec<String>> {
    s.lock("template_import").await.library().import(&paths)
}

/// Copy a template's file out.
#[tauri::command]
async fn template_export(key: String, dest: PathBuf, s: State<'_, Shared>) -> Result<()> {
    s.lock("template_export").await.library().export(&key, &dest)
}

#[tauri::command]
async fn library_info(s: State<'_, Shared>) -> Result<session::LibraryInfo> {
    Ok(s.lock("library_info").await.library_info())
}

/// Keep the user's library in another folder (`None`: the default).
#[tauri::command]
async fn set_library_dir(dir: Option<String>, s: State<'_, Shared>) -> Result<session::LibraryInfo> {
    s.lock("set_library_dir").await.set_library_dir(dir)
}

/// Show the user's library folder in Finder (made if it doesn't exist yet).
#[tauri::command]
async fn library_reveal(s: State<'_, Shared>) -> Result<()> {
    let dir = s.lock("library_reveal").await.library().user;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    open_path(dir)
}

pub fn run() {
    // Opened from Finder: take the login shell's PATH, so agents and tools are found.
    let login_path = login_path::adopt_login_path();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            // The debug log first (ADR-0029), so everything after it is recorded.
            if let Ok(dir) = app.path().app_log_dir() {
                match applog::init(&dir, env!("CARGO_PKG_VERSION")) {
                    Ok(path) => applog::info("app", format!("log at {}", path.display())),
                    Err(e) => eprintln!("cruncha: the debug log couldn't open in {}: {e}", dir.display()),
                }
            }
            applog::bridge_tracing();
            login_path.log();
            // ADR-0040: a system that can't sandbox cells runs none, and says why once here
            // (the page says it in the trust banner; a run says it in the cell).
            match cruncha_kernel_py::sandbox::available() {
                Ok(()) => applog::info("python", "the sandbox for Python and Rust cells is available"),
                Err(why) => applog::warn("python", format!("Python and Rust cells can't run here: {why}")),
            }
            let logger = app.handle().clone();
            // The page gets INFO and above live; DEBUG records (every command's time) stay in
            // the ring buffer, which the Log tab reads when it opens.
            applog::on_record(move |r| {
                if r.level <= applog::Level::Info {
                    let _ = logger.emit("log", r);
                }
            });
            // Scan fonts for reports in the background, so the first export is quick.
            std::thread::spawn(cruncha_report::warm_up);
            // A crash can leave the agents' connection file behind; its server is gone.
            if let Ok(data) = app.path().app_data_dir() {
                connection::clean_stale(&connection::path(&data));
                // Downloaded report fonts (ADR-0041) live beside the Python environment.
                report_fonts::init(&data);
            }
            let prefs = app.path().app_config_dir()?.join("preferences.json");
            let python = app.path().app_data_dir()?.join("python");
            let mut session = Session::new(Some(prefs))
                .with_python(python, worker_dir(app))
                .with_rust(app.path().app_data_dir()?.join("rust"))
                .with_figure_cache(app.path().app_cache_dir()?.join("figures"))
                .with_image_cache(app.path().app_cache_dir()?.join("images"))
                .with_library(templates_dir(app.handle()), app.path().app_data_dir()?.join("library"))
                .with_materials(materials_file(app.handle()), app.path().app_data_dir()?.join("materials"));
            let handle = app.handle().clone();
            session.on_results(move |ev| {
                let doc_id = ev.doc_id.clone();
                let _ = handle.emit("results", ev);
                // Keep finished runs with their document (ADR-0018), off the run loop. With
                // several tabs open, that's the run's document, not whichever is selected.
                if let Some(shared) = handle.try_state::<Shared>() {
                    let shared = shared.inner().clone();
                    tauri::async_runtime::spawn(async move {
                        let mut s = shared.lock("run").await;
                        if s.select(Some(&doc_id)).is_ok()
                            && let Err(e) = s.flush_results().await
                        {
                            applog::warn("app", format!("storing results failed: {e}"));
                        }
                    });
                }
            });
            let handle = app.handle().clone();
            session.on_proposals(move |doc_id| {
                let _ = handle.emit("proposals", doc_id);
            });
            // For review (`scripts/run-app.sh --open <doc>`): start with that document open.
            if let Some(path) = std::env::var_os("CRUNCHA_OPEN")
                && let Err(e) = tauri::async_runtime::block_on(session.open(std::path::Path::new(&path)))
            {
                applog::warn("app", format!("couldn't open {}: {e}", PathBuf::from(&path).display()));
            }
            app.manage(session.renditions());
            app.manage(session.image_sources());
            let shared: Shared = std::sync::Arc::new(applog::SessionLock::new(session));
            shared.watch();
            // Background tabs' Python stops after 10 idle minutes (ADR-0024), checked each minute
            // (or as often as the limit, when it's shorter).
            let sleeper = shared.clone();
            let idle = idle_workers();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(idle.min(std::time::Duration::from_secs(60))).await;
                    let stopped = sleeper.lock("run").await.sleep_idle_workers(idle).await;
                    for id in stopped {
                        applog::warn("app", format!("stopped the idle Python workers of document {id}"));
                    }
                }
            });
            app.manage::<Shared>(shared);
            app.set_menu(app_menu(app.handle())?)?;
            app.on_menu_event(|app, event| on_menu(app, event.id().as_ref()));
            #[cfg(target_os = "macos")]
            mac_quit::install(app.handle());
            #[cfg(windows)]
            quit::windows::install(app.handle());
            // Scratch folders left by sessions that ended without closing their documents.
            std::thread::spawn(|| {
                let n = scratch::sweep(&std::env::temp_dir());
                if n > 0 {
                    applog::info("python", format!("removed {n} scratch folder(s) left by earlier sessions"));
                }
            });
            app.manage(AgentServer::default());
            app.manage::<PanelState>(Default::default());
            Ok(())
        })
        // Images' renditions (ADR-0031 §4), made on a blocking thread, never under the session lock.
        .register_asynchronous_uri_scheme_protocol("cruncha-image", |ctx, req, responder| {
            let renditions = ctx.app_handle().try_state::<std::sync::Arc<images::Renditions>>().map(|r| r.inner().clone());
            let uri = req.uri().clone();
            tauri::async_runtime::spawn_blocking(move || {
                let resp = match renditions {
                    Some(r) => image_response(&r, &uri),
                    None => tauri::http::Response::builder().status(503).body(Vec::new()).unwrap(),
                };
                responder.respond(resp);
            });
        })
        // Figure frames (ADR-0020): their own origin and CSP, sandboxed by the page.
        .register_uri_scheme_protocol("cruncha-figure", |_ctx, req| {
            let (status, mime, body) = figures::frame_file(req.uri().path());
            tauri::http::Response::builder()
                .status(status)
                .header("Content-Type", mime)
                .header("Content-Security-Policy", figures::FRAME_CSP)
                .header("X-Content-Type-Options", "nosniff")
                .body(body.to_vec())
                .unwrap()
        })
        .invoke_handler(tauri::generate_handler![
            quit_ack,
            import_image_files,
            image_info,
            reduce_image,
            copy_image,
            import_image_bytes,
            decide_images,
            reload_image,
            image_cache_bytes,
            clear_image_cache,
            open_document,
            open_documents,
            paste_clashes,
            rename_cells,
            rename_variable,
            find_regex,
            suffix_names,
            activate_document,
            create_document,
            create_sample_document,
            make_products_explicit,
            commit,
            results,
            preview_calc,
            snapshot,
            restore,
            close_document,
            document_info,
            cells,
            cells_at_ref,
            history,
            get_prefs,
            set_prefs,
            forget_recent,
            forget_trusted,
            python_env,
            providers,
            connection_keys,
            connection_add,
            connection_set_key,
            connection_remove,
            document_settings,
            set_document_settings,
            agent_models,
            set_document_retention,
            retention_preview,
            prune_now,
            archive_preview,
            archive_history,
            archived_saves,
            clear_results,
            proposals,
            accept_proposal,
            reject_proposal,
            python_status,
            setup_python,
            trust_document,
            setup_rust,
            function_reference,
            unit_catalog,
            symbol_table,
            run_python,
            stop_python,
            restart_python,
            report_settings,
            set_report_settings,
            export_report,
            report_fonts_status,
            download_report_fonts,
            figures_to_render,
            put_figure,
            open_path,
            open_url,
            markdown_cells,
            templates,
            template,
            template_row,
            template_figure,
            chart_probe,
            template_figure_cell,
            template_constants,
            materials_list,
            material,
            material_insert,
            add_materials_library,
            log_write,
            log_records,
            log_file,
            log_reveal,
            log_save,
            template_save,
            template_update_cells,
            template_store_assets,
            template_update_details,
            template_duplicate,
            template_delete,
            template_hide,
            template_trash,
            template_restore,
            template_empty_trash,
            template_import,
            template_export,
            library_info,
            set_library_dir,
            library_reveal,
            agent_server_status,
            agent_server_start,
            agent_server_stop,
            agent_catalog,
            agent_panel_view,
            agent_start,
            agent_prompt,
            agent_cancel,
            agent_stop,
            agent_set_option,
            agent_permission,
            agent_conversations,
            agent_conversation,
            agent_allow_document,
            agent_delete_conversation,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Cruncha")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                // Release the document (and apply its retention policy if this session edited
                // it) before the process ends.
                let s = app.state::<Shared>();
                let a = app.state::<AgentServer>();
                tauri::async_runtime::block_on(async {
                    if let Some(server) = a.0.lock().await.take() {
                        stop_server(app, &server);
                    }
                    s.lock("quit").await.close_all().await;
                });
                applog::stopped();
            }
        });
}

#[cfg(test)]
mod menu_tests {
    use super::{MenuAction, menu_action};

    /// ADR-0032 UI-5: no menu item ends the app by itself. Quit (⌘Q on macOS, File → Exit on
    /// Windows and Linux) asks the page, which saves (or the user chooses to lose the edits)
    /// before it closes the window, as closing a tab and opening a document do.
    #[test]
    fn quit_and_the_tab_items_go_through_the_page() {
        assert_eq!(menu_action("quit"), Some(MenuAction::Page("quit")));
        assert_eq!(menu_action("close_tab"), Some(MenuAction::Page("close-tab")));
        assert_eq!(menu_action("open"), Some(MenuAction::Page("open")));
        // Close Window closes the window, whose close the page handles (it saves first).
        assert_eq!(menu_action("close_window"), Some(MenuAction::CloseWindow));
        assert_eq!(menu_action("something else"), None);
    }

    /// Both platforms' menus (read from this file, as only one is compiled here) name only
    /// items `menu_action` knows, have our Quit, and never the predefined one (`terminate:`,
    /// which ends the app without asking the page). Menus can't be built without a window
    /// server, so the source is what is checked.
    #[test]
    fn every_menu_item_has_an_action_and_quit_is_ours() {
        let src = include_str!("lib.rs");
        let menus = &src[src.find("fn app_menu").unwrap()..src.find("/// What a menu item does.").unwrap()];
        let ids: Vec<&str> = menus.split("with_id(\"").skip(1).map(|s| &s[..s.find('"').unwrap()]).collect();
        assert_eq!(ids.iter().filter(|id| **id == "quit").count(), 2, "{ids:?}");
        for id in ids {
            assert!(menu_action(id).is_some(), "menu item {id} does nothing");
        }
        assert!(!menus.contains(".quit()"), "the predefined Quit item ends the app without asking the page");
    }
}
