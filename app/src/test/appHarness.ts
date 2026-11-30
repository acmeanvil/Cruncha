// SPDX-License-Identifier: GPL-3.0-or-later
// The real App.svelte in jsdom over a fake backend with two open documents (from ADR-0032's
// review B harness): ProseMirror, DocSync and every component are the real ones; `invoke`,
// `listen`, the window, the webview and the file dialogs are replaced.
import { afterEach, vi } from "vitest";
import type { Cell } from "../lib/api";

export const para = (text: string) => JSON.stringify({ type: "paragraph", content: text ? [{ type: "text", text }] : [] });
export function cell(id: string, kind: string, key: string, source: string): Cell {
  return { id, kind, order_key: key, parent_id: null, source, attrs: {}, defines: [], reads: [], provenance: { state: "human" }, modified_by: "user:x", modified_at_us: 1 } as Cell;
}

export interface FakeDoc { id: string; name: string; path: string; version: number; cells: Map<string, Cell> }
export const backend = {
  docs: new Map<string, FakeDoc>(),
  active: null as string | null,
  /** Every commit the backend took: the document it named and the changes. */
  commits: [] as { doc: string; changes: any[]; message: string }[],
  /** Every commit the page sent, taken or not: the document and version it named. */
  attempts: [] as { doc: string | null; base: number | null; ids: string[] }[],
  /** A hook to delay or fail a command: return a promise to wait on before it runs. */
  gate: null as null | ((cmd: string, args: any) => Promise<void> | void),
  /** A hook to answer a command differently: a value other than `undefined` is its answer. */
  answer: null as null | ((cmd: string, args: any) => any),
  calls: [] as string[],
  /** Every command with its arguments. */
  invoked: [] as { cmd: string; args: any }[],
  /** What `python_status` answers (null: Python not set up, trusted, no code). */
  python: null as any,
};

function info(d: FakeDoc) {
  return { path: d.path, name: d.name, id: d.id, version: d.version, earliestVersion: 0, historyBytes: 0, assetsBytes: 0, resultsBytes: 0, retention: null, effectiveRetention: { kind: "everything" }, refs: [] };
}
const sorted = (d: FakeDoc) => [...d.cells.values()].sort((a, b) => (a.order_key < b.order_key ? -1 : 1));

export async function invoke(cmd: string, args: any = {}): Promise<any> {
  backend.calls.push(cmd);
  backend.invoked.push({ cmd, args });
  await backend.gate?.(cmd, args);
  const answered = backend.answer?.(cmd, args);
  if (answered !== undefined) return answered;
  const d = backend.docs.get(args?.doc ?? backend.active ?? "");
  switch (cmd) {
    case "get_prefs": return { defaultRetention: { kind: "everything" }, recent: [], openTabs: [], activeTab: null };
    case "open_documents": return [...backend.docs.values()].map((x) => ({ id: x.id, name: x.name, path: x.path, version: x.version, active: x.id === backend.active }));
    case "activate_document": backend.active = args.doc; return info(backend.docs.get(args.doc)!);
    case "document_info": return backend.active ? info(backend.docs.get(backend.active)!) : null;
    case "history": return d ? [{ version: d.version, timestampMs: 0, kind: "edit", actor: "user:x", message: "", restoredFrom: null, prunedBefore: null }] : [];
    case "document_settings": return { textSizes: null };
    case "cells": return d ? sorted(d) : [];
    case "results": return {};
    case "python_status": return backend.python ?? { available: false, interpreter: null, trusted: true, unvetted: [], sandboxed: true, sandboxError: null, hasPython: false, rustAvailable: false, hasRust: false };
    case "proposals": return [];
    case "commit": {
      // As the backend (Session::commit_seen): a save names its document and the version it
      // was made in; one based on another version is refused. (Here only commits change
      // cells, so the version must be the latest.)
      backend.attempts.push({ doc: args.doc ?? null, base: args.base ?? null, ids: args.changes.map((x: any) => x.cell?.id ?? x.id) });
      if (!args.doc) throw "a save must name its document";
      if (!d) throw "no document";
      if (args.base !== d.version) throw `these edits were made in version ${args.base}, but this document is at version ${d.version}`;
      backend.commits.push({ doc: d.id, changes: args.changes, message: args.message });
      for (const ch of args.changes) {
        if (ch.op === "upsert") d.cells.set(ch.cell.id, ch.cell);
        else d.cells.delete(ch.id);
      }
      d.version += 1;
      return { info: info(d), results: {} };
    }
    case "close_document": backend.docs.delete(args.doc); backend.active = [...backend.docs.keys()][0] ?? null; return null;
    case "preview_calc": return { tex: args.source ?? "", error: null };
    case "import_image_bytes": return [{ state: "stored", image: { asset: "ab".repeat(32), mime: "image/png", px: [40, 20], orient: 0, flip: false, reduced: null, origin: "paste", bytes: 100 } }];
    case "image_info": return { bytes: 100, orient: 0, flip: false, source: null };
    case "log_recent": case "log_tail": return [];
    default: return null;
  }
}

export const views: any[] = [];
// A test that failed before unmounting its App leaves its editor's view live: destroyed here, so
// ProseMirror's observer can't fire after the file's jsdom is gone (see test/views.ts).
afterEach(async () => {
  for (const v of views) v.destroy();
  // The debug log's batch (log.ts, 500 ms) goes now rather than after the file.
  (await import("../lib/log")).flushLog();
});
vi.mock("@tauri-apps/api/core", () => ({ invoke: (c: string, a: any) => invoke(c, a), convertFileSrc: (s: string) => s, Channel: class {} }));
export const listeners = new Map<string, ((e: { payload: any }) => void)[]>();
/** Deliver a backend event to the page, as Tauri would. */
export const emit = (name: string, payload: any) => (listeners.get(name) ?? []).forEach((f) => f({ payload }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, f: any) => { listeners.set(name, [...(listeners.get(name) ?? []), f]); return () => {}; },
  emit: async () => {},
}));
/** The page's handler for the window's close button (Tauri's `onCloseRequested`). */
export const windowClose: { handler: null | ((e: { preventDefault: () => void }) => Promise<void>); destroyed: number } = { handler: null, destroyed: 0 };
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onCloseRequested: async (h: (e: { preventDefault: () => void }) => Promise<void>) => {
      windowClose.handler = h;
      return () => {};
    },
    // The window goes (the page quits): the app ends when its last window has gone.
    destroy: async () => {
      backend.calls.push("window.destroy");
      windowClose.destroyed += 1;
    },
  }),
}));
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ onDragDropEvent: async () => () => {} }) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: async () => null, save: async () => null }));
// The real EditorView, only remembered so the test can type into it.
vi.mock("prosemirror-view", async (orig) => {
  const m: any = await orig();
  class V extends m.EditorView {
    constructor(...a: any[]) {
      // @ts-ignore
      super(...a);
      views.push(this);
    }
  }
  return { ...m, EditorView: V };
});

export const settle = async (n = 30) => { for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0)); };
export function seed() {
  backend.docs.clear(); backend.commits.length = 0; backend.attempts.length = 0; backend.gate = null; backend.answer = null; backend.calls.length = 0; backend.invoked.length = 0; backend.python = null; views.length = 0; listeners.clear(); windowClose.destroyed = 0;
  backend.docs.set("DOCA", { id: "DOCA", name: "a.cruncha", path: "/t/a.cruncha", version: 3, cells: new Map([["A1", cell("A1", "prose", "a0", para("Client A: confidential load case"))], ["A2", cell("A2", "calc", "a1", "M = 5 kN")]]) });
  backend.docs.set("DOCB", { id: "DOCB", name: "b.cruncha", path: "/t/b.cruncha", version: 7, cells: new Map([["B1", cell("B1", "prose", "a0", para("Client B report"))]]) });
  backend.active = "DOCA";
}
/** Type `text` at the end of the first block of the shown editor, as a keystroke would. */
export function type(text: string) {
  const v = views[views.length - 1];
  const end = v.state.doc.firstChild.nodeSize - 1;
  v.dispatch(v.state.tr.insertText(text, end));
}
export const shown = () => { const v = views[views.length - 1]; const out: string[] = []; v.state.doc.forEach((n: any) => out.push(`${n.attrs.id}:${n.textContent || n.attrs.source || ""}`)); return out; };

// jsdom lacks these; the app only observes sizes and scrolls with them.
const g = globalThis as any;
g.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} };
g.IntersectionObserver ??= class { observe() {} unobserve() {} disconnect() {} };
if (typeof Element !== "undefined") {
  (Element.prototype as any).scrollIntoView ??= function () {};
  (Element.prototype as any).getClientRects ??= function () { return []; };
}
if (typeof Range !== "undefined") {
  (Range.prototype as any).getClientRects ??= function () { return []; };
  (Range.prototype as any).getBoundingClientRect ??= function () { return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0 }; };
}
if (typeof document !== "undefined") (document as any).elementFromPoint ??= () => null;
g.requestAnimationFrame ??= (f: any) => setTimeout(f, 0);
g.cancelAnimationFrame ??= (id: any) => clearTimeout(id);
