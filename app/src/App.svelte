<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<script lang="ts">
  import { keys } from "./lib/keys";
  import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { listen } from "@tauri-apps/api/event";
  import { onMount, tick } from "svelte";
  import {
    api,
    megabytes,
    missingCharacters,
    setActiveDocument,
    type OpenDocView,
    DEFAULT_TEXT_SIZES,
    KEEP_EVERYTHING,
    type Cell,
    type CellResult,
    type CommitView,
    type DocInfo,
    type ExportView,
    type Prefs,
    type ProposalView,
    type PythonStatus,
    type ResultsEvent,
    type At,
    type Selection,
    type SetupProgress,
    type TextSizes,
    type VersionView,
  } from "./lib/api";
  import DocumentSettings, { type DocTab } from "./lib/DocumentSettings.svelte";
  import Editor from "./lib/Editor.svelte";
  import Sidebar, { type SidebarTab } from "./lib/Sidebar.svelte";
  import BottomPanel, { type BottomTab } from "./lib/BottomPanel.svelte";
  import FunctionReference from "./lib/FunctionReference.svelte";
  import { groupHistory, labelOf } from "./lib/history";
  import SettingsPage, { type SettingsSection } from "./lib/SettingsPage.svelte";
  import SnapshotDialog from "./lib/SnapshotDialog.svelte";
  import AgentPanel from "./lib/AgentPanel.svelte";
  import Modal from "./lib/Modal.svelte";
  import { date, describeRetention } from "./lib/format";
  import type { SaveState } from "./lib/editor/sync";
  import type { OutlineItem } from "./lib/editor/outline";
  import type { Variable } from "./lib/editor/variables";
  import { drawForReport } from "./lib/editor/figures";
  import { logAction, logFailure } from "./lib/log";
  import { logFeed } from "./lib/logFeed.svelte";

  let prefs = $state<Prefs>({ defaultRetention: KEEP_EVERYTHING });
  /** The open document's own type sizes (Document settings), if it sets them. */
  let docSizes = $state<TextSizes | null>(null);
  const sizes = $derived(docSizes ?? prefs.textSizes ?? DEFAULT_TEXT_SIZES);
  /** The Settings page is open, at this section. */
  let settingsPage = $state<SettingsSection | null>(null);
  let docTab = $state<DocTab>("document");

  function documentSettings(tab: DocTab) {
    docTab = tab;
    modal = "doc";
  }
  let doc = $state<DocInfo | null>(null);
  /** The open documents, in tab order (ADR-0024). */
  let tabs = $state.raw<OpenDocView[]>([]);
  /** What each tab was showing when it was left: the version or snapshot, and the scroll. */
  const tabMemory = new Map<string, { selected: Selection; scroll: number }>();
  let mainEl = $state<HTMLElement | undefined>();
  /** Background tabs with new proposals from an agent (ADR-0024). */
  let badged = $state.raw(new Set<string>());
  let history = $state<VersionView[]>([]);
  let selected = $state<Selection>({ kind: "latest" });
  let cells = $state.raw<Cell[]>([]);
  let results = $state.raw<Record<string, CellResult>>({});
  /** Code cells showing a stored result this installation didn't compute (the editor counts them). */
  let notRunHere = $state(0);
  let loads = $state(0);
  let save = $state<SaveState>({ status: "saved", error: null });
  let modal = $state<"doc" | "snapshot" | null>(null);
  /** Agents outside Cruncha may use the document (the external MCP server is running). */
  let agentsOn = $state(false);
  /** The agent panel is shown. */
  let agentPanel = $state(false);

  /** An export in progress, or the last one's result. */
  let exporting = $state(false);
  let exported = $state<ExportView | null>(null);
  let error = $state<string | null>(null);
  let editor = $state<ReturnType<typeof Editor> | undefined>();
  let outline = $state.raw<OutlineItem[]>([]);
  let variables = $state.raw<Variable[]>([]);
  /** IDs of the document's cells, so an agent's mentions become links. */
  const cellIds = $derived(new Set([...cells.map((c) => c.id), ...variables.map((v) => v.id)]));
  let sidebar = $state(true);
  let sidebarTab = $state<SidebarTab>("outline");
  let bottomTab = $state<BottomTab>("variables");
  let bottomOpen = $state(false);
  let functions = $state(false);
  /** Which tab of the reference panel is showing. */
  let refTab = $state<"functions" | "units" | "symbols" | "templates" | "tables" | "constants" | "materials">("functions");
  /** Open the reference panel on `tab`, or close it if it's already showing there. */
  function reference(tab: "functions" | "units" | "symbols" | "templates" | "tables" | "constants" | "materials") {
    if (functions && refTab === tab) functions = false;
    else {
      refTab = tab;
      functions = true;
    }
  }
  const columns = $derived(
    [sidebar && "300px", "minmax(0, 1fr)", agentPanel && "minmax(320px, 400px)", functions && "minmax(300px, 380px)"]
      .filter(Boolean)
      .join(" "),
  );
  /** Agents' proposals for the open document (ADR-0016), newest first. */
  let proposals = $state.raw<ProposalView[]>([]);
  let proposalTimer: ReturnType<typeof setTimeout> | undefined;

  async function refreshProposals() {
    clearTimeout(proposalTimer);
    proposals = doc ? await api.proposals().catch(() => []) : [];
  }

  /** After an edit: open proposals may have gone stale and their "if accepted" results moved. */
  function proposalsSoon() {
    if (!proposals.some((p) => p.status === "open")) return;
    clearTimeout(proposalTimer);
    proposalTimer = setTimeout(() => void refreshProposals(), 800);
  }

  const acceptProposal = (id: string, force: boolean) =>
    attempt(async () => {
      if (!(await leaveEditor("Accept the proposal", "Lose them and accept"))) return;
      try {
        const v = await api.acceptProposal(id, force);
        await committed(v);
        await show({ kind: "latest" });
        await refreshProposals();
      } finally {
        editor?.thaw();
      }
    });

  // Cruncha has no implied multiplication (ADR-0035) and a function call has parentheses
  // (ADR-0042): rewrite a document written for Hurmet's reading, keeping its values, as one
  // commit.
  const makeProductsExplicit = () =>
    attempt(async () => {
      if (!(await leaveEditor("Make multiplication and function calls explicit", "Lose them and rewrite"))) return;
      try {
        const v = await api.makeProductsExplicit();
        if (v.commit) {
          await committed(v.commit);
          await show({ kind: "latest" });
        }
        const left = v.left.length ? ` ${v.left.length} left to write by hand: ${v.left.map((l) => l.note).join("; ")}.` : "";
        error = v.changed
          ? `${v.changed} calc${v.changed === 1 ? "" : "s"} rewritten with explicit multiplication and function calls.${left}`
          : `No calc had an implied product or a function called without parentheses.${left}`;
      } finally {
        editor?.thaw();
      }
    });

  const rejectProposal = (id: string, note: string) =>
    attempt(async () => {
      await api.rejectProposal(id, note);
      await refreshProposals();
    });

  function showProposals() {
    bottomOpen = true;
    bottomTab = "proposals";
  }

  // Markers in the document for open proposals (latest version only).
  $effect(() => {
    const open = selected.kind === "latest" ? proposals.filter((p) => p.status === "open") : [];
    const touched = new Map<string, string>();
    const inserts: { id: string; after: string | null; label: string }[] = [];
    for (const p of open) {
      const who = p.proposedBy.replace(/^ai:/, "");
      for (const c of p.changes) {
        if (c.op === "insert") inserts.push({ id: c.id, after: c.after, label: `${who} proposes a new ${c.kind} cell` });
        else touched.set(c.id, c.op === "delete" ? `${who} proposes deleting this` : `${who} proposes a change`);
      }
    }
    editor?.setProposalMarks({ touched, inserts });
  });
  let fileMenu = $state(false);
  let barH = $state(0);
  let python = $state<PythonStatus | null>(null);
  let setup = $state<string | null>(null);

  const SETUP_LABEL: Record<SetupProgress["step"], string> = {
    installingUv: "Installing uv…",
    installingPython: "Installing Python 3.13…",
    installingPackages: "Installing NumPy, SciPy, Polars, pint, SymPy, matplotlib…",
    done: "Python is ready",
  };

  async function refreshPython() {
    python = doc ? await api.pythonStatus().catch(() => null) : null;
  }

  const RUST_SETUP_LABEL: Record<string, string> = {
    downloading: "Downloading Rust…",
    installing: "Installing Rust 1.99 and the WebAssembly target…",
    warming: "Building the Rust cell prelude (once)…",
    done: "Rust is ready",
  };

  const setUpRust = () =>
    attempt(async () => {
      setup = "Starting…";
      try {
        editor?.applyResults(await api.setupRust());
      } finally {
        setup = null;
        await refreshPython();
      }
    });

  const setUpPython = () =>
    attempt(async () => {
      setup = "Starting…";
      try {
        const r = await api.setupPython();
        editor?.applyResults(r);
      } finally {
        setup = null;
        await refreshPython();
      }
    });

  /** "Run this time" (`remember` false) or "Always trust this document" (ADR-0038). */
  const trustDocument = (remember: boolean) =>
    attempt(async () => {
      editor?.applyResults(await api.trustDocument(remember));
      await refreshPython();
    });

  /** Run the code a trusted document has that this computer hasn't approved (ADR-0038). */
  const runUnvetted = () =>
    attempt(async () => {
      await editor?.runPython(python?.unvetted ?? []);
      await refreshPython();
    });

  /** The document whose ▶ Run code (or "Run all here") left out new or changed code. */
  let runAllLeftOut = $state<string | null>(null);
  /** ▶ Run code: every code cell this computer approved for the document. New or changed
   *  code is left out and listed, unless Settings → Trusted documents says otherwise
   *  (ADR-0042 §2; the backend decides, this only says what happened). */
  const runAll = async () => {
    await editor?.runPython();
    await refreshPython();
    runAllLeftOut = python?.unvetted.length ? (doc?.id ?? null) : null;
  };

  /** The code cells the banner lists: every one in an untrusted document, else the new or
   *  changed ones (ADR-0038, UX-4). */
  const listedCode = $derived(
    python && !python.trusted
      ? cells.filter((c) => c.kind === "python" || c.kind === "rust")
      : cells.filter((c) => python?.unvetted.includes(c.id)),
  );
  const codeLabel = (c: Cell) => {
    const first = c.source.split("\n").find((l) => l.trim() !== "")?.trim() ?? "(empty)";
    return `${c.kind === "rust" ? "Rust" : "Python"}: ${first.length > 60 ? first.slice(0, 59) + "…" : first}`;
  };
  const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  /** What the sandbox does (UX-4). Cells run only in one, on every platform (ADR-0040); a system
   *  without one gets its own banner instead. */
  const sandboxNote =
    "Python and Rust cells run in a sandbox: they can't read your files, use the network or start other programs. They can still produce wrong numbers and use your computer's time.";

  /** ■ Stop was pressed and a cell may still be running: a cell that ignores it is killed
   *  after 3 s (ADR-0038, UX-5). */
  let stopping = $state(false);
  let stoppingTimer: ReturnType<typeof setTimeout> | undefined;
  const stopCode = () => {
    stopping = true;
    clearTimeout(stoppingTimer);
    stoppingTimer = setTimeout(() => (stopping = false), 6000);
    return api.stopPython().catch(() => {});
  };

  const restartPython = () => attempt(async () => editor?.applyResults(await api.restartPython()));

  // The editor reloads only when `show` has fetched a version's cells. (Keyed on the document
  // too, it reloaded as soon as a tab switch changed `doc`, before the cells arrived, and so
  // used up the tab's kept state and undo history on the wrong content.)
  const loadKey = $derived(String(loads));
  const editable = $derived(selected.kind === "latest");

  async function attempt(f: () => Promise<void>) {
    error = null;
    try {
      await f();
    } catch (e) {
      error = String(e);
    }
  }

  /** A handler that logs a user action (ADR-0029: its name only) and then does it. */
  const act = (name: string, f: () => unknown) => () => {
    logAction(name);
    void f();
  };

  // Messages shown to the user as errors go in the debug log too.
  $effect(() => {
    if (error) logFailure("shown to the user", error);
  });
  $effect(() => {
    if (save.error) logFailure("saving failed", save.error);
  });

  /** Open the bottom panel on the Log tab (⌘⌥L, the status bar's dot). */
  function showLog() {
    bottomOpen = true;
    bottomTab = "log";
  }
  // Errors are seen once the Log tab shows.
  $effect(() => {
    void logFeed.lastError;
    if (bottomOpen && bottomTab === "log") logFeed.markSeen();
  });

  /** Save pending edits now. False when they couldn't be saved (the save state says why). */
  async function flush(): Promise<boolean> {
    return (await editor?.flush()) ?? true;
  }

  /** "Your latest edits aren't saved": the user stays, or goes on and loses them. */
  let unsaved = $state<{ action: string; discard: string; resolve: (discard: boolean) => void } | null>(null);
  function answerUnsaved(discard: boolean) {
    const u = unsaved;
    unsaved = null;
    logAction(discard ? `Unsaved edits: ${u?.discard}` : "Unsaved edits: Stay here");
    u?.resolve(discard);
  }

  /** Before the editor shows anything else (another tab, version or document) or its document
   *  closes (ADR-0032 UI-1 to UI-3): it stops taking edits, synchronously, before anything
   *  waits, so none can be made in a document on its way out; then they are saved. If that
   *  fails the user chooses: stay (false; the editor takes edits again) or lose them. On true
   *  the editor stays frozen until it loads again: a caller that doesn't load it thaws it. */
  async function leaveEditor(action: string, discard: string): Promise<boolean> {
    const ed = editor;
    if (!ed) return true;
    ed.freeze();
    if (await ed.flush()) return true;
    const lose = await new Promise<boolean>((resolve) => (unsaved = { action, discard, resolve }));
    if (lose) ed.discard();
    else ed.thaw();
    return lose;
  }

  /** Before the window closes or the app quits (ADR-0032 UI-5): the shown document's edits are
   *  saved, or the user chooses to lose them (true) or to stay (false). Tabs that aren't
   *  showing have nothing unsaved: leaving a tab saves it (or loses its edits, if the user
   *  chose that) before its editor state is kept, and a kept state takes no edits. While one
   *  "unsaved" question or one leaving is open, another way out waits for it: false. */
  let leavingApp = false;
  async function leaveApp(action: string, discard: string): Promise<boolean> {
    if (leavingApp || unsaved) return false;
    leavingApp = true;
    try {
      return await leaveEditor(action, discard);
    } finally {
      leavingApp = false;
    }
  }

  /** Quit (⌘Q, the app menu's Quit; on Windows and Linux File → Exit): the backend asks the
   *  page, which saves as closing the window does and then closes it; the app ends when its
   *  last window has gone (the backend releases every document then). Nothing is lost
   *  without the user choosing it. */
  const quit = () =>
    attempt(async () => {
      if (!(await leaveApp("Quit", "Quit and lose them"))) return;
      try {
        await getCurrentWindow().destroy();
      } catch (e) {
        editor?.thaw();
        throw `Couldn't quit: ${e}`;
      }
    });

  /** Show version `s` of the open document; false if the editor's edits couldn't be saved and
   *  the user stayed. */
  async function show(s: Selection): Promise<boolean> {
    let shown = false;
    await attempt(async () => {
      if (!(await leaveEditor("Show another version", "Lose them"))) return;
      try {
        const at = s.kind === "ref" ? { ref: s.name } : { version: s.kind === "version" ? s.version : null };
        const [c, r] = await Promise.all([
          s.kind === "ref" ? api.cellsAtRef(s.name) : api.cells(s.kind === "version" ? s.version : null),
          api.results(at),
        ]);
        cells = c;
        results = r;
        selected = s;
        loads += 1;
        await tick(); // the editor loads these cells (and takes edits again) before the thaw below
        shown = true;
      } finally {
        editor?.thaw();
      }
    });
    return shown;
  }

  async function load(info: DocInfo | null) {
    doc = info;
    setActiveDocument(info?.id ?? null);
    tabs = await api.openDocuments();
    history = info ? await api.history() : [];
    docSizes = info ? ((await api.documentSettings().catch(() => null))?.textSizes ?? null) : null;
    const memory = info ? tabMemory.get(info.id) : undefined;
    if (info) await show(memory?.selected ?? { kind: "latest" });
    await refreshPython();
    await refreshProposals();
    prefs = await api.getPrefs(); // the recent list changed
    await tick();
    if (mainEl) mainEl.scrollTop = memory?.scroll ?? 0;
  }

  /** Before another tab shows: save pending edits (or the user stays: false), and keep this
   *  tab's editor state (undo history, selection), the version on screen and the scroll. */
  async function leaveTab(action: string, discard: string): Promise<boolean> {
    if (!doc) return true;
    if (!(await leaveEditor(action, discard))) return false;
    if (selected.kind === "latest") editor?.stash(`${doc.id}@${doc.version}`);
    tabMemory.set(doc.id, { selected, scroll: mainEl?.scrollTop ?? 0 });
    return true;
  }

  /** Leave this tab and show the document `next` gives (a tab, an opened or new document). */
  async function goTo(action: string, discard: string, next: () => Promise<DocInfo>) {
    if (!(await leaveTab(action, discard))) return;
    try {
      await load(await next());
    } finally {
      editor?.thaw();
    }
  }

  const switchTab = (id: string) =>
    attempt(async () => {
      if (doc?.id === id) return;
      logAction(`Switch to tab ${id.slice(-6)} (${tabs.length} open)`);
      if (badged.has(id)) badged = new Set([...badged].filter((x) => x !== id));
      await goTo("Switch tabs", "Lose them and switch", () => api.activateDocument(id));
    });

  const closeTab = (id: string) =>
    attempt(async () => {
      logAction(`Close tab ${id.slice(-6)}`);
      const active = doc?.id === id;
      // A tab that isn't showing has nothing unsaved: it was saved when it was left.
      if (active && !(await leaveEditor("Close the document", "Close and lose them"))) return;
      try {
        await api.closeDocument(id);
        tabMemory.delete(id);
        // The closed tab's ID mustn't go with the next calls: the backend's active tab is now
        // its neighbour (or none).
        if (active) setActiveDocument(null);
        // The backend made a neighbouring tab active (or none is left).
        if (doc?.id === id) await load(await api.documentInfo());
        else tabs = await api.openDocuments();
      } finally {
        if (active) editor?.thaw();
      }
    });

  /** The next (+1) or previous (−1) tab, wrapping around. */
  function cycleTab(step: number) {
    if (!doc || tabs.length < 2) return;
    const i = tabs.findIndex((t) => t.id === doc!.id);
    void switchTab(tabs[(i + step + tabs.length) % tabs.length].id);
  }

  const openRecent = (path: string) =>
    attempt(async () => {
      try {
        await goTo("Open another document", "Lose them and open it", () => api.openDocument(path));
      } catch (e) {
        await api.forgetRecent(path);
        prefs = await api.getPrefs();
        throw `Couldn't open ${path}: ${e}`;
      }
    });

  const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;
  const folderOf = (p: string) => p.slice(0, Math.max(0, p.length - fileName(p).length - 1));

  onMount(() => {
    void logFeed.start();
    void attempt(async () => {
      prefs = await api.getPrefs();
      // Reopen last session's tabs (ADR-0024); one that moved or is open elsewhere is skipped.
      const reopen = prefs.openTabs ?? [];
      const failed: string[] = [];
      for (const path of reopen) {
        await api.openDocument(path).catch(() => failed.push(path));
      }
      const active = (await api.openDocuments()).find((t) => t.path === prefs.activeTab);
      if (active) await api.activateDocument(active.id);
      await load(await api.documentInfo());
      if (failed.length) error = `Couldn't reopen ${failed.map(fileName).join(", ")}`;
    });
    // Save pending edits before the window closes (the backend then releases the document);
    // if they can't be saved, the window stays open unless the user chooses to lose them.
    const unlisten = getCurrentWindow().onCloseRequested(async (event) => {
      if (!(await leaveApp("Close the window", "Close and lose them"))) event.preventDefault();
    });
    // Results computed in the background (Python cells finished). Older versions' are ignored.
    const unResults = listen<ResultsEvent>("results", (e) => {
      const ev = e.payload;
      if (!doc || ev.docId !== doc.id || selected.kind !== "latest" || ev.version < doc.version) return;
      editor?.applyResults(ev.results);
      if (stopping && !Object.values(ev.results).some((r) => r.python?.state === "running" || r.python?.state === "starting")) stopping = false;
      // A cell Run approved leaves the banner's list.
      if (python?.unvetted.length) void refreshPython();
    });
    const unProposals = listen<string>("proposals", (e) => {
      if (doc && e.payload === doc.id) void refreshProposals();
      else badged = new Set([...badged, e.payload]);
    });
    const unSetup = listen<SetupProgress>("python-setup", (e) => (setup = SETUP_LABEL[e.payload.step]));
    const unRustSetup = listen<string>("rust-setup", (e) => (setup = RUST_SETUP_LABEL[e.payload] ?? setup));
    // The app menu: File → Open… (⌘O) and Close Tab (⌘W).
    const unMenu = listen<string>("menu", (e) => {
      if (e.payload === "open") act("Menu: Open…", openDocument)();
      if (e.payload === "quit") {
        // Received: said at once, before anything saves or asks, so only a page that can't
        // answer makes the backend quit without it.
        void api.quitAck().catch(() => {});
        logAction("Menu: Quit");
        void quit();
      }
      if (e.payload === "close-tab" && doc) {
        logAction("Menu: Close Tab");
        void closeTab(doc.id);
      }
    });
    return () => {
      void unlisten.then((f) => f());
      void unResults.then((f) => f());
      void unSetup.then((f) => f());
      void unRustSetup.then((f) => f());
      void unProposals.then((f) => f());
      void unMenu.then((f) => f());
    };
  });

  // The file dialog comes first: the tab is left only for a document that will show.
  const openDocument = () =>
    attempt(async () => {
      const path = await openDialog({ directory: true, title: "Open a Cruncha document (.cruncha)" });
      if (typeof path === "string") await goTo("Open another document", "Lose them and open it", () => api.openDocument(path));
    });

  const newDocument = () =>
    attempt(async () => {
      const path = await saveDialog({ title: "New Cruncha document", defaultPath: "Untitled.cruncha" });
      if (path) await goTo("Create a document", "Lose them and create it", () => api.createDocument(path));
    });

  const createSample = () =>
    attempt(async () => {
      const path = await saveDialog({ title: "Create a sample document", defaultPath: "beam-check.cruncha" });
      if (path) await goTo("Create a sample document", "Lose them and create it", () => api.createSampleDocument(path));
    });

  async function committed(v: CommitView) {
    // A save that finished after its tab was left belongs to that tab, not this one.
    if (doc && v.info.id !== doc.id) return;
    if (v.notes?.length) error = v.notes.join(" ");
    doc = v.info;
    history = await api.history();
    if (!python?.hasPython && !python?.hasRust) await refreshPython();
    proposalsSoon();
  }

  /** Typeset a version to a PDF: the latest (pending edits are saved first), or the past
   *  version or snapshot on screen, from its stored results. */
  const exportReport = (which: Selection = { kind: "latest" }) =>
    attempt(async () => {
      if (!doc) return;
      if (which.kind === "latest" && !(await flush())) throw `The report wasn't made: the latest edits couldn't be saved (${save.error})`;
      const base = doc.name.replace(/\.cruncha$/, "");
      const suffix =
        which.kind === "ref" ? ` - ${which.name}` : which.kind === "version" ? ` - v${which.version}` : "";
      const at: At | undefined =
        which.kind === "ref" ? { ref: which.name } : which.kind === "version" ? { version: which.version } : undefined;
      const path = await saveDialog({
        title: which.kind === "latest" ? "Export report" : `Export report of ${suffix.slice(3)}`,
        defaultPath: (base + suffix).replace(/[/\\:]/g, "-") + ".pdf",
        filters: [{ name: "PDF", extensions: ["pdf"] }],
      });
      if (!path) return;
      await exportTo(path, at);
    });

  /** The export last made, so it can be made again once a font is downloaded (ADR-0041). */
  let lastExport = $state<{ path: string; at: At | undefined } | null>(null);
  /** Bytes of the font download so far, while it runs. */
  let fontProgress = $state<[number, number] | null>(null);

  async function exportTo(path: string, at: At | undefined) {
      lastExport = { path, at };
      exported = null;
      exporting = true;
      try {
        // Figures are drawn here (the backend has no renderer) and cached by content;
        // the latest version may finish running while it exports, so draw what's new and
        // export again once (ADR-0017 §4).
        const draw = async () => drawForReport(await api.figuresToRender(at), api.putFigure);
        await draw();
        exported = await api.exportReport(path, at);
        if (exported.figuresMissing > 0 && (await api.figuresToRender(at)).length > 0) {
          await draw();
          exported = await api.exportReport(path, at);
        }
      } finally {
        exporting = false;
      }
  }

  /** The user agreed to download the font the report needs: download it, then export again. */
  const downloadFontAndExport = () =>
    attempt(async () => {
      const again = lastExport;
      logAction("Report: download the CJK fonts");
      fontProgress = [0, exported?.fontNeeded?.bytes ?? 0];
      const un = await listen<[number, number]>("report-fonts", (e) => (fontProgress = e.payload));
      try {
        await api.downloadReportFonts();
      } finally {
        un();
        fontProgress = null;
      }
      if (again) await exportTo(again.path, again.at);
    });

  /** Snapshot the latest version (pending edits are saved first, so they're included). */
  async function takeSnapshot(name: string, note: string) {
    if (!(await flush())) throw `No snapshot taken: the latest edits couldn't be saved (${save.error})`;
    doc = await api.snapshot(name, note);
  }

  /** Make the version on screen the latest again (a new version; it can be undone the same way). */
  /** After archiving (ADR-0023): the history is shorter; a version shown that's gone isn't. */
  async function archived(info: DocInfo) {
    doc = info;
    history = await api.history();
    if (selected.kind === "version" && selected.version < info.earliestVersion) await show({ kind: "latest" });
  }

  const restoreShown = () =>
    attempt(async () => {
      const s = selected;
      if (s.kind === "latest") return;
      const v = await api.restore(s.kind === "ref" ? { ref: s.name } : { version: s.version });
      doc = v.info;
      history = await api.history();
      await show({ kind: "latest" });
    });

  // The open document may follow the default, so its effective policy can change.
  // A new number display (ADR-0034) re-evaluates: the results shown are fetched again.
  const prefsSaved = (p: Prefs) =>
    attempt(async () => {
      const numbers = JSON.stringify(p.numbers) !== JSON.stringify(prefs.numbers);
      prefs = p;
      if (doc) doc = await api.documentInfo();
      if (doc && numbers) {
        const s = selected;
        results = await api.results(s.kind === "ref" ? { ref: s.name } : { version: s.kind === "version" ? s.version : null });
      }
    });

  const heading = $derived.by(() => {
    if (!doc) return "";
    const groups = groupHistory(history, doc.refs, doc.earliestVersion);
    const named = (v: number) => {
      const l = labelOf(groups, v);
      return l ? `${l} · ` : "";
    };
    if (selected.kind === "latest") return `${named(doc.version)}Version ${doc.version}`;
    if (selected.kind === "ref") {
      const name = selected.name;
      const r = doc.refs.find((x) => x.name === name);
      return `“${name}” · version ${r?.version ?? "?"}${r?.pinned ? " (kept copy)" : ""}`;
    }
    const v = (selected as { version: number }).version;
    const info = history.find((h) => h.version === v);
    return `${named(v)}Version ${v}${info ? ` · ${date(info.timestampMs)}` : ""}`;
  });

  const saveLabel = $derived(
    { saved: "Saved", pending: "Editing…", saving: "Saving…", error: "Not saved" }[save.status],
  );
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape") fileMenu = false;
    if (e.key === "," && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      logAction("⌘, Settings");
      settingsPage = settingsPage ?? "agents";
    }
    if (e.key.toLowerCase() === "f" && (e.metaKey || e.ctrlKey) && e.shiftKey && !e.altKey && doc) {
      e.preventDefault();
      logAction("⌘⇧F Functions");
      reference("functions");
    }
    if (e.key.toLowerCase() === "u" && (e.metaKey || e.ctrlKey) && e.shiftKey && !e.altKey && doc) {
      e.preventDefault();
      logAction("⌘⇧U Units");
      reference("units");
    }
    if (e.key.toLowerCase() === "t" && (e.metaKey || e.ctrlKey) && e.shiftKey && !e.altKey && doc) {
      e.preventDefault();
      logAction("⌘⇧T Templates");
      reference("templates");
    }
    if (e.key.toLowerCase() === "l" && (e.metaKey || e.ctrlKey) && e.shiftKey && !e.altKey && doc) {
      e.preventDefault();
      logAction("⌘⇧L Tables");
      reference("tables");
    }
    if (e.key.toLowerCase() === "k" && (e.metaKey || e.ctrlKey) && e.shiftKey && !e.altKey && doc) {
      e.preventDefault();
      logAction("⌘⇧K Constants");
      reference("constants");
    }
    if (e.key.toLowerCase() === "m" && (e.metaKey || e.ctrlKey) && e.shiftKey && !e.altKey && doc) {
      e.preventDefault();
      logAction("⌘⇧M Materials");
      reference("materials");
    }
    // Tabs (ADR-0024): ⌘T opens a document in a new tab; ⌘⇧[ and ⌘⇧] switch.
    if (e.key.toLowerCase() === "t" && (e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      logAction("⌘T Open in a new tab");
      openDocument();
    }
    if ((e.key === "[" || e.key === "{" || e.key === "]" || e.key === "}") && (e.metaKey || e.ctrlKey) && e.shiftKey && doc) {
      e.preventDefault();
      logAction(e.key === "]" || e.key === "}" ? "⌘⇧] Next tab" : "⌘⇧[ Previous tab");
      cycleTab(e.key === "]" || e.key === "}" ? 1 : -1);
    }
    if (e.key === "j" && (e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      logAction(bottomOpen ? "⌘J Hide the bottom panel" : "⌘J Show the bottom panel");
      bottomOpen = !bottomOpen;
    }
    // The debug log (ADR-0029): ⌘⌥L (by key code: ⌥ changes the character).
    if (e.code === "KeyL" && (e.metaKey || e.ctrlKey) && e.altKey && !e.shiftKey) {
      e.preventDefault();
      logAction("⌘⌥L Debug log");
      showLog();
    }
  }}
/>

<div class="app">
  <header class="bar">
    {#if doc}
      <button class="icon" title="Toggle sidebar" aria-label="Toggle sidebar" aria-pressed={sidebar} onclick={act("Toggle sidebar", () => (sidebar = !sidebar))}>
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><rect x="1.5" y="2.5" width="13" height="11" rx="2" fill="none" stroke="currentColor" /><line x1="6" y1="2.5" x2="6" y2="13.5" stroke="currentColor" /></svg>
      </button>
    {/if}
    <strong class="brand">Cruncha</strong>
    {#if doc}
      <span class="doc" title={doc.path}>{doc.name.replace(/\.cruncha$/, "")}</span>
      {#if selected.kind === "latest"}
        <span class="status {save.status}" title={save.error ?? ""}>{saveLabel}</span>
      {/if}
    {/if}
    {#if logFeed.unseenErrors}
      <button class="errdot" title={keys("New errors in the debug log (⌘⌥L)")} aria-label="New errors in the debug log" onclick={act("Status bar: new errors", showLog)}></button>
    {/if}
    <span class="spacer"></span>
    <div class="file">
      <button aria-haspopup="menu" aria-expanded={fileMenu} onclick={() => {
        if (!fileMenu) logAction("File menu");
        fileMenu = !fileMenu;
      }}>File ▾</button>
      {#if fileMenu}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="menu" role="menu" tabindex="-1" onclick={() => (fileMenu = false)}>
          <button role="menuitem" onclick={act("File: New document", newDocument)}>New document…</button>
          <button role="menuitem" onclick={act("File: Open", openDocument)}>Open…</button>
          <button role="menuitem" onclick={act("File: New sample document", createSample)}>New sample document…</button>
          {#if doc}
            <hr />
            <button role="menuitem" onclick={act("File: Export report", () => exportReport())} disabled={exporting}>Export report (PDF)…</button>
            <button role="menuitem" onclick={act("File: Report settings", () => documentSettings("report"))}>Report settings…</button>
            <button role="menuitem" title="Write × in every calc that multiplies without an operator, and parentheses round every function's argument (ADR-0035, ADR-0042)" onclick={act("File: Make multiplication and function calls explicit", makeProductsExplicit)} disabled={selected.kind !== "latest"}>Make multiplication and function calls explicit</button>
          {/if}
          {#if prefs.recent?.length}
            <hr />
            <span class="label small muted">Recent</span>
            {#each prefs.recent.slice(0, 6) as p (p)}
              <button role="menuitem" title={p} onclick={act("File: Open recent", () => openRecent(p))}>{fileName(p).replace(/\.cruncha$/, "")}</button>
            {/each}
          {/if}
        </div>
      {/if}
    </div>
    {#if doc}
      <button class:agents-on={agentsOn || agentPanel} aria-pressed={agentPanel} onclick={act(agentPanel ? "Hide the agent panel" : "Show the agent panel", () => (agentPanel = !agentPanel))} title="Work with an AI agent on this document">
        {#if agentsOn}<span class="dot" aria-hidden="true" title="Agents outside Cruncha can use this document"></span>{/if}Agent
      </button>
      <button onclick={act("Document settings", () => documentSettings("document"))}>Document settings</button>
    {/if}
    <button class="icon" title={keys("Settings (⌘,)")} aria-label="Settings" onclick={act("Settings", () => (settingsPage = "agents"))}>
      <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><circle cx="8" cy="8" r="2.2" fill="none" stroke="currentColor" /><path d="M8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2M3.4 3.4l1.4 1.4M11.2 11.2l1.4 1.4M3.4 12.6l1.4-1.4M11.2 4.8l1.4-1.4" stroke="currentColor" stroke-linecap="round" /></svg>
    </button>
  </header>

  {#if tabs.length}
    <nav class="tabs" aria-label="Open documents">
      {#each tabs as t (t.id)}
        <div class="tab" class:active={t.id === doc?.id} title={t.path}>
          <button class="tname" onclick={() => switchTab(t.id)} aria-current={t.id === doc?.id ? "page" : undefined}>
            {t.name.replace(/\.cruncha$/, "")}{#if badged.has(t.id)}<span class="tbadge" title="An agent proposed changes here"></span>{/if}
          </button>
          <button class="tclose" aria-label="Close {t.name}" title={keys("Close tab (⌘W)")} onclick={() => closeTab(t.id)}>×</button>
        </div>
      {/each}
      <button class="tnew" title={keys("Open a document in a new tab (⌘T)")} aria-label="Open a document in a new tab" onclick={act("New tab", openDocument)}>+</button>
    </nav>
  {/if}

  {#if error}
    <div class="error" role="alert">
      {error} <button class="link" onclick={() => (error = null)}>Dismiss</button>
    </div>
  {/if}
  {#if fontProgress}
    <div class="notice" role="status"><span class="spinner" aria-hidden="true"></span> Downloading the font… {megabytes(fontProgress[0])} of {megabytes(fontProgress[1])}</div>
  {:else if exporting}
    <div class="notice" role="status"><span class="spinner" aria-hidden="true"></span> Typesetting the report… (waiting for Python cells that are still running)</div>
  {:else if exported}
    {@const e = exported}
    {@const missing = missingCharacters(e.warnings)}
    <div class="notice" role="status">
      <span>Report saved: {e.pages} {e.pages === 1 ? "page" : "pages"}{#if e.problems} · <strong>{e.problems} {e.problems === 1 ? "cell needs" : "cells need"} attention</strong> (see its summary){/if}{#if e.timedOut} · Python was still running{/if}{#if e.figuresMissing} · {e.figuresMissing} {e.figuresMissing === 1 ? "figure" : "figures"} not rendered{/if}{#if e.imagesMissing} · <strong>{e.imagesMissing} {e.imagesMissing === 1 ? "image" : "images"} missing</strong>{/if}{#if e.mathAsText} · {e.mathAsText} {e.mathAsText === 1 ? "calc" : "calcs"} printed as text{/if}{#if missing.length} · characters the report's fonts lack (printed as boxes): {missing.slice(0, 12).join(" ")}{missing.length > 12 ? " …" : ""}{/if}</span>
      <button onclick={() => void attempt(() => api.openPath(e.path))}>Open</button>
      <button class="link" onclick={() => (exported = null)}>Dismiss</button>
    </div>
    {#if e.fontNeeded}
      {@const need = e.fontNeeded}
      <div class="notice" role="status">
        <span>This report has {need.scripts} text, printed as boxes. Download the font ({need.name}, {megabytes(need.bytes)}) and export again?</span>
        <button onclick={downloadFontAndExport}>Download</button>
        <button class="link" onclick={() => (exported = { ...e, fontNeeded: null })}>Not now</button>
      </div>
    {/if}
  {/if}

  {#if doc}
    <div class="workspace">
    <div class="main" style="grid-template-columns: {columns}">
      {#if sidebar}
        <Sidebar
          {outline}
          {history}
          refs={doc.refs}
          latest={doc.version}
          earliest={doc.earliestVersion}
          {selected}
          onselect={show}
          onjump={(pos) => editor?.jumpTo(pos)}
          onsnapshot={act("Take snapshot (sidebar)", () => (modal = "snapshot"))}
          onarchived={archived}
          bind:tab={sidebarTab}
        />
      {/if}
      <main bind:this={mainEl} style="--bar-h: {barH}px; --text-size: {sizes.text}px; --calc-size: {sizes.calc}px; --code-size: {sizes.code}px">
        <div class="viewing" bind:offsetHeight={barH}>
          <span>{heading}</span>
          {#if selected.kind !== "latest"}
            <span class="muted small">read-only view of history</span>
            <span class="spacer"></span>
            <button onclick={act(`Restore this ${selected.kind === "ref" ? "snapshot" : "version"}`, restoreShown)} title="Adds a new version with this content; nothing is lost">
              Restore this {selected.kind === "ref" ? "snapshot" : "version"}
            </button>
            <button onclick={act(`Export report of a ${selected.kind === "ref" ? "snapshot" : "past version"}`, () => exportReport(selected))} disabled={exporting}
              title="A PDF of this {selected.kind === 'ref' ? 'snapshot' : 'version'}, with the Python results stored for it; nothing runs">
              Export report…
            </button>
            <button class="link" onclick={act("Back to latest", () => show({ kind: "latest" }))}>Back to latest</button>
          {:else}
            <span class="muted small">
              Latest · every change is saved · history: {describeRetention(doc.effectiveRetention).toLowerCase()}{doc.retention == null ? " (app default)" : ""}
            </span>
            <span class="spacer"></span>
            {#if (python?.hasPython && python.available || python?.hasRust && python.rustAvailable) && python?.trusted}
              <button onclick={act("Run code", runAll)} title={prefs.runCodeRunsNewCode ? "Run every code cell again" : "Run every code cell this computer has approved again; new or changed code waits for you to read it"}>▶ Run code</button>
              <button onclick={act("Stop code", stopCode)} disabled={stopping} title="Stop the running cell (one that doesn't stop within 3 s has its Python worker restarted)">{stopping ? "Stopping…" : "■ Stop"}</button>
              <button onclick={act("Restart code", restartPython)} title="Restart the Python worker and recompute every Python value">↻ Restart</button>
            {/if}
            <button class="snap" onclick={act("Take snapshot", () => (modal = "snapshot"))} title="Mark this version as a known-good point">Take snapshot…</button>
          {/if}
        </div>
        {#if python && (python.hasPython || python.hasRust) && selected.kind === "latest" && (setup || !python.sandboxed || !python.trusted || python.unvetted.length > 0 || (python.hasPython && !python.available) || (python.hasRust && !python.rustAvailable) || notRunHere > 0)}
          {#snippet codeList()}
            <ul class="code-list" aria-label="The code that would run">
              {#each listedCode as c (c.id)}
                <li><button class="link" onclick={() => editor?.jumpToCell(c.id)} title="Show this cell">{codeLabel(c)}</button></li>
              {/each}
            </ul>
          {/snippet}
          <div class="python-bar" role="status">
            {#if setup}
              <span class="spinner" aria-hidden="true"></span> {setup}
              <span class="muted small">This takes a minute or two the first time (about 500 MB).</span>
            {:else if !python.sandboxed}
              <!-- ADR-0040: cells run only in a sandbox; where there is none, none run. -->
              <span><strong>Python and Rust cells can't run on this computer.</strong> {python.sandboxError ?? "This system has no sandbox for them."}</span>
            {:else if python.hasRust && !python.rustAvailable && !(python.hasPython && !python.available)}
              <span><strong>Rust cells need Cruncha's Rust toolchain.</strong> Cruncha installs its own Rust 1.99 with the WebAssembly target (about 650 MB, once for all documents); it doesn't touch any Rust you already have. Cells run sandboxed, with no access to files or the network.</span>
              <button class="primary" onclick={act("Set up Rust", setUpRust)}>Set up Rust</button>
            {:else if python.hasPython && !python.available}
              <span><strong>Python cells need a Python environment.</strong> Cruncha installs its own Python 3.13 with NumPy, SciPy, Polars, pint, SymPy and matplotlib (about 500 MB, once for all documents).</span>
              <button class="primary" onclick={act("Set up Python", setUpPython)}>Set up Python</button>
            {:else if !python.trusted}
              <span><strong>This document has {plural(listedCode.length, "code cell that hasn't", "code cells that haven't")} run on this computer.</strong> {sandboxNote} Run {listedCode.length === 1 ? "it" : "them"} only if you trust where the document came from.</span>
              <button onclick={act("Run this time", () => trustDocument(false))} title="Run the code now; the next time the document opens, it asks again">Run this time</button>
              <button class="primary" onclick={act("Always trust this document", () => trustDocument(true))} title="Run its code now and when it opens; code that changes later asks first">Always trust this document</button>
              {@render codeList()}
            {:else if python.unvetted.length === 0}
              <!-- ADR-0032 AGENT-3: results stored in the document that this installation didn't compute. -->
              <span><strong>{notRunHere === 1 ? "One code cell shows a result" : `${notRunHere} code cells show results`} not computed on this computer.</strong> They were stored with the document; running them here checks them.</span>
              <button class="primary" onclick={act("Run all here", runAll)}>Run all here</button>
            {:else if runAllLeftOut === doc?.id}
              <span><strong>{plural(listedCode.length, "code cell is", "code cells are")} new or changed and {listedCode.length === 1 ? "was" : "were"} not run: read {listedCode.length === 1 ? "it" : "them"}, then Run {listedCode.length === 1 ? "it" : "them"}.</strong> The rest of the document's code ran.</span>
              <button class="primary" onclick={act("Run new code", runUnvetted)}>Run {listedCode.length === 1 ? "it" : "them"}</button>
              {@render codeList()}
            {:else}
              <span><strong>{plural(listedCode.length, "code cell is", "code cells are")} new or changed since this document last ran on this computer.</strong> {listedCode.length === 1 ? "It waits" : "They wait"} for Run: read {listedCode.length === 1 ? "it" : "them"} first. The rest of the document runs as before.</span>
              <button class="primary" onclick={act("Run new code", runUnvetted)}>Run {listedCode.length === 1 ? "it" : "them"}</button>
              {@render codeList()}
            {/if}
          </div>
        {/if}
        {#if save.error}
          <div class="error" role="alert">
            Saving failed: {save.error}
            <button class="link" onclick={() => void flush()}>Retry</button>
          </div>
        {/if}
        <div class="page">
          <Editor
            bind:this={editor}
            {cells}
            {results}
            {editable}
            {loadKey}
            oncommitted={committed}
            onsavestate={(s) => (save = s)}
            onoutline={(o) => (outline = o)}
            onvariables={(v) => (variables = v)}
            onnotrunhere={(n) => (notRunHere = n)}
            onerror={(m) => (error = m)}
            onproposal={showProposals}
            onfunctions={act("Toolbar: Functions", () => reference("functions"))}
            onunits={act("Toolbar: Units", () => reference("units"))}
            ontemplates={act("Toolbar: Templates", () => reference("templates"))}
            ontables={act("Toolbar: Tables", () => reference("tables"))}
            onconstants={act("Toolbar: Constants", () => reference("constants"))}
            onmaterials={act("Toolbar: Materials", () => reference("materials"))}
            origin={doc ? `document:${doc.id}@v${selected.kind === "version" ? selected.version : doc.version}` : null}
            docId={doc?.id ?? null}
            version={doc?.version ?? null}
            stashKey={doc && selected.kind === "latest" ? `${doc.id}@${doc.version}` : null}
          />
        </div>
      </main>
      {#if agentPanel}
        <AgentPanel
          {cellIds}
          docId={doc?.id ?? null}
          docName={(id) => tabs.find((t) => t.id === id)?.name.replace(/\.cruncha$/, "") ?? null}
          onjumpcell={(id) => editor?.jumpToCell(id)}
          onclose={act("Close the agent panel", () => (agentPanel = false))}
          onsettings={(section) => (settingsPage = section)}
        />
      {/if}
      {#if functions}
        <FunctionReference
          {editable}
          bind:tab={refTab}
          oninsert={(t, back) => editor?.insertInCalc(t, back)}
          oninserttemplate={(t, suffix) => editor?.insertTemplate(t, suffix)}
          oninsertsymbol={(t) => editor?.insertSymbol(t)}
          selection={() => editor?.selectedCells() ?? []}
          onclose={act("Close the reference panel", () => (functions = false))}
        />
      {/if}
    </div>
    <BottomPanel
      {variables}
      {editable}
      {proposals}
      onjumpcell={(id) => editor?.jumpToCell(id)}
      ondescribe={(id, d) => editor?.setDescription(id, d)}
      rename={{
        plan: (old, to) => editor!.planRename(old, to),
        apply: (old, to) => editor!.renameVariable(old, to),
        review: (old, to) => void editor?.openReplace(old, to),
      }}
      onaccept={acceptProposal}
      onreject={rejectProposal}
      bind:tab={bottomTab}
      bind:open={bottomOpen}
    />
    </div>
  {:else}
    <div class="workspace">
    <div class="welcome-scroll">
    <div class="welcome">
      <h1>Cruncha</h1>
      <p class="muted lede">Live, unit-aware engineering calculations with full version history.</p>
      <p class="actions">
        <button class="primary" onclick={act("Welcome: New document", newDocument)}>New document…</button>
        <button onclick={act("Welcome: Open", openDocument)}>Open…</button>
        <button onclick={act("Welcome: Try a sample", createSample)}>Try a sample…</button>
      </p>
      {#if prefs.recent?.length}
        <section class="recent">
          <h2>Recent</h2>
          {#each prefs.recent as p (p)}
            <button class="recent-row" title={p} onclick={act("Welcome: Open recent", () => openRecent(p))}>
              <span class="name">{fileName(p).replace(/\.cruncha$/, "")}</span>
              <span class="small muted path">{folderOf(p)}</span>
            </button>
          {/each}
        </section>
      {/if}
      <p class="small muted">Every change is saved as a new version as you work; there is no Save button.</p>
    </div>
    </div>
    <BottomPanel
      variables={[]}
      editable={false}
      proposals={[]}
      onjumpcell={() => {}}
      ondescribe={() => {}}
      onaccept={acceptProposal}
      onreject={rejectProposal}
      bind:tab={bottomTab}
      bind:open={bottomOpen}
    />
    </div>
  {/if}
</div>

{#if settingsPage}
  <SettingsPage
    {prefs}
    {doc}
    section={settingsPage}
    onclose={() => (settingsPage = null)}
    onsaved={prefsSaved}
    onagentschange={(on) => (agentsOn = on)}
  />
{/if}
{#if unsaved}
  {@const u = unsaved}
  <Modal title="Your latest edits aren't saved" onclose={() => answerUnsaved(false)}>
    <p role="alert">Couldn't save them: {save.error ?? "the save failed"}.</p>
    <p>{u.action} anyway and lose them, or stay here: they stay on screen and are saved when saving works again.</p>
    <div class="unsaved-buttons">
      <button class="danger" onclick={() => answerUnsaved(true)}>{u.discard}</button>
      <button class="primary" onclick={() => answerUnsaved(false)}>Stay here</button>
    </div>
  </Modal>
{/if}
{#if modal === "snapshot" && doc}
  <SnapshotDialog version={doc.version} taken={doc.refs.map((r) => r.name)} onclose={() => (modal = null)} onsave={takeSnapshot} />
{:else if modal === "doc" && doc}
  <DocumentSettings
    {doc}
    {prefs}
    tab={docTab}
    onclose={() => (modal = null)}
    onchanged={(d) => void load(d)}
    oncommitted={(v, s) => {
      docSizes = s.textSizes;
      void committed(v);
    }}
    onsettings={() => {
      modal = null;
      settingsPage = "reports";
    }}
  />
{/if}

<style>
  .unsaved-buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 4px; }
  .unsaved-buttons .danger { color: var(--danger); }
  .app { display: flex; flex-direction: column; height: 100%; }
  .app > :global(*) { flex: none; }
  .app > .workspace { flex: 1; display: grid; grid-template-rows: minmax(0, 1fr) auto; min-height: 0; }
  .bar {
    display: flex; align-items: center; gap: 8px; padding: 6px 10px;
    background: var(--panel); border-bottom: 1px solid var(--border);
  }
  .brand { color: var(--accent); letter-spacing: 0.01em; }
  .doc { font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .doc::before { content: "/"; color: var(--border); margin-right: 8px; }
  .spacer { flex: 1; }
  .icon { padding: 4px 6px; line-height: 0; color: var(--muted); }
  .icon:hover { color: var(--text); }
  .status { font-size: 12px; padding: 1px 8px; border-radius: 10px; background: var(--sunken); color: var(--muted); }
  .status.saved::before { content: "✓ "; }
  .status.error { color: var(--danger); background: var(--danger-bg); }
  .file { position: relative; }
  .menu {
    position: absolute; right: 0; top: calc(100% + 4px); z-index: 20; min-width: 220px;
    display: grid; padding: 4px; background: var(--panel); border: 1px solid var(--border);
    border-radius: 8px; box-shadow: 0 8px 24px rgb(0 0 0 / 0.14);
  }
  .menu button {
    border: none; background: none; text-align: left; padding: 6px 10px; border-radius: 5px;
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
  }
  .menu button:hover { background: var(--sunken); }
  .menu hr { border: none; border-top: 1px solid var(--border); margin: 4px 0; width: 100%; }
  .menu .label { padding: 2px 10px; }
  .error { background: var(--danger-bg); color: var(--danger); padding: 6px 12px; }
  .tabs {
    display: flex; align-items: flex-end; gap: 2px; padding: 4px 8px 0; overflow-x: auto;
    background: var(--panel); border-bottom: 1px solid var(--border);
  }
  .tab {
    display: flex; align-items: center; max-width: 220px; min-width: 0; border: 1px solid transparent;
    border-bottom: none; border-radius: 6px 6px 0 0; margin-bottom: -1px; color: var(--muted);
  }
  .tab:hover { background: var(--sunken); }
  .tab.active { background: var(--bg); border-color: var(--border); color: var(--text); }
  .tname {
    border: none; background: none; padding: 5px 4px 5px 12px; font-size: 13px; color: inherit;
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0;
  }
  .tab.active .tname { font-weight: 500; }
  .tbadge { display: inline-block; width: 7px; height: 7px; border-radius: 50%; background: var(--accent); margin-left: 6px; vertical-align: 1px; }
  .tclose { border: none; background: none; padding: 2px 8px; color: var(--muted); font-size: 15px; line-height: 1; border-radius: 4px; }
  .tclose:hover { color: var(--text); background: var(--sunken); }
  .tnew { border: none; background: none; padding: 4px 10px; color: var(--muted); font-size: 16px; }
  .tnew:hover { color: var(--text); }
  .agents-on { border-color: var(--accent); color: var(--accent); }
  .dot { display: inline-block; width: 7px; height: 7px; border-radius: 50%; background: var(--accent); margin-right: 6px; vertical-align: 1px; }
  .notice {
    display: flex; align-items: center; gap: 10px; padding: 6px 12px; font-size: 13.5px;
    background: var(--panel); border-bottom: 1px solid var(--border);
  }
  .notice span:first-child { flex: 1; }
  .main { display: grid; min-height: 0; }
  /* Layers: the document is its own stacking context, so its flyouts (block menu, z 5) stay
     under the sticky version bar (z 10); app menus (z 20) and dialogs (Modal, z 30) are above it. */
  main { overflow: auto; min-width: 0; background: var(--bg); isolation: isolate; }
  .viewing {
    position: sticky; top: 0; z-index: 10; display: flex; gap: 10px; align-items: baseline; flex-wrap: wrap;
    padding: 8px 24px; background: color-mix(in srgb, var(--bg) 88%, transparent);
    backdrop-filter: blur(6px); border-bottom: 1px solid var(--border);
  }
  .viewing button { font-size: 12.5px; padding: 2px 10px; }
  .python-bar {
    display: flex; gap: 12px; align-items: center; flex-wrap: wrap; padding: 10px 24px;
    background: var(--warn-bg); color: var(--text); border-bottom: 1px solid var(--border); font-size: 13.5px;
  }
  .python-bar span { flex: 1 1 320px; }
  .code-list { flex: 1 0 100%; margin: 0; padding: 0 0 0 18px; font-size: 13px; }
  .code-list button { font-family: var(--mono, ui-monospace, monospace); text-align: left; }
  .spinner {
    flex: none !important; width: 14px; height: 14px; border-radius: 50%; border: 2px solid var(--border);
    border-top-color: var(--accent); animation: spin 0.9s linear infinite;
  }
  @keyframes spin { to { transform: rotate(360deg); } }
  .viewing .snap { color: var(--accent); }
  .page {
    max-width: 880px; margin: 20px auto 48px; background: var(--panel); border: 1px solid var(--border);
    border-radius: 6px; box-shadow: 0 1px 3px rgb(0 0 0 / 0.05);
    /* The editor's sticky toolbar and block-handle gutter read these. */
    --pad-t: 28px; --pad-l: 104px; --pad-r: 64px; --gutter: 100px;
    padding: var(--pad-t) var(--pad-r) 24px var(--pad-l);
  }
  .welcome-scroll { overflow: auto; min-height: 0; }
  .errdot {
    width: 10px; height: 10px; padding: 0; border-radius: 50%; border: none; background: var(--danger);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--danger) 25%, transparent); cursor: pointer; flex: none;
  }
  .welcome { max-width: 560px; margin: 10vh auto; padding: 0 16px; text-align: center; }
  .welcome h1 { color: var(--accent); margin-bottom: 4px; font-size: 2.2em; letter-spacing: -0.01em; }
  .lede { font-size: 15px; }
  .actions { display: flex; gap: 8px; justify-content: center; margin: 20px 0 28px; }
  .recent { text-align: left; border: 1px solid var(--border); border-radius: 8px; background: var(--panel); padding: 6px; margin-bottom: 20px; }
  .recent h2 { font-size: 11px; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); margin: 6px 8px; }
  .recent-row {
    display: grid; width: 100%; text-align: left; border: none; background: none; padding: 6px 8px;
    border-radius: 5px;
  }
  .recent-row:hover { background: var(--sunken); }
  .recent-row .name { font-weight: 500; }
  .recent-row .path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @media (max-width: 900px) {
    .page { --pad-t: 20px; --pad-l: 96px; --pad-r: 24px; --gutter: 94px; padding: var(--pad-t) var(--pad-r) 20px var(--pad-l); margin: 0; border-radius: 0; border-left: none; border-right: none; }
  }
  @media (max-width: 760px) {
    .main { grid-template-columns: 1fr !important; grid-template-rows: 40% 1fr; }
  }
</style>
