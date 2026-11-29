// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// An open calc and a quit don't lose work (ADR-0032 package 2: UI-4, UI-5). The real App over
// a fake backend with two open documents (test/appHarness.ts); UI-4's cases are review B's
// `calcopen` reproduction.
import { beforeEach, expect, test } from "vitest";
import { backend, cell, emit, seed, settle, shown, type, views, windowClose } from "./test/appHarness";
import { mount, unmount, flushSync } from "svelte";
import { insertBlock, newCalc } from "./lib/editor/plugins";

const { default: App } = await import("./App.svelte");

beforeEach(() => {
  document.body.innerHTML = "";
  seed();
});

const step = async () => {
  await settle();
  flushSync();
};
async function start() {
  const app = mount(App, { target: document.body });
  await step();
  expect(views.length).toBe(1);
  return app;
}
const view = () => views[views.length - 1];
const stored = (doc: string, id: string) => backend.docs.get(doc)!.cells.get(id)?.source ?? null;
const calcInput = () => document.querySelector<HTMLTextAreaElement>("textarea.calc-input");
const dialog = () => document.querySelector<HTMLElement>("[role=dialog]");
const dialogButton = (label: string) => [...(dialog()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent!.trim() === label)!;
const tabButton = (name: string) =>
  [...document.querySelectorAll<HTMLButtonElement>("nav.tabs button.tname")].find((b) => b.textContent!.trim().startsWith(name))!;
const key = (k: string, mods: KeyboardEventInit = {}, target: EventTarget = window) =>
  target.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...mods }));

/** Open calc `id`'s editor and type `text` into it (Enter not pressed). */
async function typeInCalc(id: string, text: string) {
  let pos = -1;
  view().state.doc.forEach((n: any, p: number) => {
    if (n.attrs.id === id) pos = p;
  });
  (view().nodeDOM(pos) as any).calcView.open();
  await typeInOpenCalc(text);
}
async function typeInOpenCalc(text: string) {
  const input = calcInput()!;
  input.focus();
  input.value = text;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await settle(5);
  expect(document.activeElement).toBe(input);
}
const committed = (doc: string, text: string) => backend.commits.some((c) => c.doc === doc && JSON.stringify(c.changes).includes(text));

// UI-4: the text in an open calc editor is in the document before any way out saves it.

test("UI-4: ⌘W (File → Close Tab) with a calc editor open saves what was typed in it", async () => {
  const app = await start();
  await typeInCalc("A2", "M = 50 kN"); // was "M = 5 kN"
  emit("menu", "close-tab"); // what the backend emits for ⌘W
  await step();
  expect(committed("DOCA", "M = 50 kN"), "the calc text typed before ⌘W was never committed").toBe(true);
  expect(backend.docs.has("DOCA")).toBe(false);
  unmount(app);
});

test("UI-4: ⌘⇧] (next tab) with a calc editor open saves it, and it shows when the tab comes back", async () => {
  const app = await start();
  await typeInCalc("A2", "M = 50 kN");
  key("]", { metaKey: true, shiftKey: true });
  await step();
  expect(shown()).toEqual(["B1:Client B report"]);
  expect(stored("DOCA", "A2")).toBe("M = 50 kN");
  expect(backend.attempts.filter((c) => c.doc === "DOCB")).toEqual([]);
  key("]", { metaKey: true, shiftKey: true });
  await step();
  let source = "";
  view().state.doc.forEach((n: any) => {
    if (n.attrs.id === "A2") source = n.attrs.source;
  });
  expect(source).toBe("M = 50 kN");
  unmount(app);
});

test("UI-4: closing the window with a calc editor open saves it", async () => {
  const app = await start();
  await typeInCalc("A2", "M = 50 kN");
  let prevented = false;
  await windowClose.handler!({ preventDefault: () => (prevented = true) });
  expect(prevented).toBe(false);
  expect(stored("DOCA", "A2")).toBe("M = 50 kN");
  unmount(app);
});

test("UI-4: a new calc being typed (never submitted) is added when the tab is closed", async () => {
  const app = await start();
  // ⌘E: a new calc below the cursor, its editor open (the command the key runs).
  view().focus();
  insertBlock(newCalc())(view().state, view().dispatch);
  await step();
  expect(calcInput()).not.toBeNull();
  await typeInOpenCalc("x = 2 m");
  emit("menu", "close-tab");
  await step();
  const added = backend.commits.flatMap((c) => c.changes).filter((ch) => ch.op === "upsert" && ch.cell.kind === "calc" && ch.cell.source === "x = 2 m");
  expect(added.length, "the new calc vanished").toBe(1);
  unmount(app);
});

test("UI-4: ⌘S in an open calc editor saves what is typed and leaves the editor open", async () => {
  const app = await start();
  await typeInCalc("A2", "M = 50 kN");
  const input = calcInput()!;
  expect(key("s", { metaKey: true }, input)).toBe(false); // handled: the browser's Save never shows
  await step();
  expect(stored("DOCA", "A2")).toBe("M = 50 kN");
  expect(calcInput()).toBe(input);
  expect(document.activeElement).toBe(input);
  // Enter afterwards closes it with nothing more to save.
  const commits = backend.commits.length;
  key("Enter", {}, input);
  await step();
  expect(calcInput()).toBeNull();
  expect(backend.commits.length).toBe(commits);
  unmount(app);
});

test("UI-4: an emptied calc being typed is left as stored by a save from elsewhere (only Enter or leaving the editor removes it)", async () => {
  const app = await start();
  await typeInCalc("A2", "   ");
  emit("menu", "close-tab");
  await step();
  expect(backend.commits).toEqual([]);
  unmount(app);
});

test("UI-4 (sibling): an image caption being typed is saved when the tab is closed", async () => {
  const img = JSON.stringify({ type: "image", attrs: { asset: "ab".repeat(32), mime: "image/png", px: [40, 20], caption: "" } });
  backend.docs.get("DOCA")!.cells.set("A3", cell("A3", "prose", "a2", img));
  const app = await start();
  const caption = document.querySelector<HTMLInputElement>("input.image-caption")!;
  caption.focus();
  caption.value = "Figure: the loaded beam";
  caption.dispatchEvent(new Event("input", { bubbles: true }));
  emit("menu", "close-tab");
  await step();
  expect(committed("DOCA", "Figure: the loaded beam"), "the caption typed before ⌘W was never committed").toBe(true);
  unmount(app);
});

// UI-5: quitting (⌘Q, the Dock's Quit, File → Exit) asks the page, which saves first.

test("UI-5: quit inside the idle window saves the edit, then closes the window", async () => {
  const app = await start();
  type(" EDIT");
  expect(backend.commits).toEqual([]); // still inside the idle pause
  emit("menu", "quit");
  await step();
  expect(stored("DOCA", "A1")).toContain("load case EDIT");
  expect(windowClose.destroyed).toBe(1);
  expect(backend.calls.lastIndexOf("commit")).toBeLessThan(backend.calls.indexOf("window.destroy"));
  unmount(app);
});

test("UI-5: quit with a calc editor open saves what was typed in it", async () => {
  const app = await start();
  await typeInCalc("A2", "M = 50 kN");
  emit("menu", "quit");
  await step();
  expect(stored("DOCA", "A2")).toBe("M = 50 kN");
  expect(windowClose.destroyed).toBe(1);
  unmount(app);
});

test("UI-5: quit over a failed save asks; staying keeps the app and the edit, quitting anyway loses it", async () => {
  const app = await start();
  backend.gate = (cmd) => {
    if (cmd === "commit") throw "disk full";
  };
  type(" EDIT");
  emit("menu", "quit");
  await step();
  expect(dialog()?.textContent).toContain("disk full");
  expect(dialog()?.textContent).toContain("Quit anyway");
  dialogButton("Stay here").click();
  await step();
  expect(windowClose.destroyed).toBe(0);
  expect(shown()[0]).toBe("A1:Client A: confidential load case EDIT");
  type("!"); // the editor takes edits again
  expect(shown()[0]).toBe("A1:Client A: confidential load case EDIT!");
  emit("menu", "quit");
  await step();
  dialogButton("Quit and lose them").click();
  await step();
  expect(windowClose.destroyed).toBe(1);
  expect(backend.commits).toEqual([]);
  unmount(app);
});

test("UI-5: quit with two tabs edited saves both: the one left was saved when it was left, the shown one at quit", async () => {
  const app = await start();
  type(" EDIT A");
  tabButton("b").click();
  await step();
  expect(shown()).toEqual(["B1:Client B report"]);
  type(" EDIT B");
  await typeInCalcNone();
  emit("menu", "quit");
  await step();
  expect(stored("DOCA", "A1")).toContain("EDIT A");
  expect(stored("DOCB", "B1")).toContain("EDIT B");
  expect(windowClose.destroyed).toBe(1);
  // Each save went to its own document.
  expect(backend.attempts.map((a) => a.doc)).toEqual(["DOCA", "DOCB"]);
  unmount(app);
});
async function typeInCalcNone() {
  expect(calcInput()).toBeNull();
}

test("UI-5: a second quit while the first is saving doesn't quit twice or ask twice", async () => {
  const app = await start();
  let release!: () => void;
  backend.gate = (cmd) => (cmd === "commit" ? new Promise<void>((r) => (release = r)) : undefined);
  type(" EDIT");
  emit("menu", "quit");
  await settle();
  emit("menu", "quit"); // ⌘Q again, impatient
  let prevented = false;
  await windowClose.handler!({ preventDefault: () => (prevented = true) }); // and the close button
  expect(prevented).toBe(true);
  backend.gate = null;
  release();
  await step();
  expect(windowClose.destroyed).toBe(1);
  expect(backend.commits.length).toBe(1);
  unmount(app);
});

test("UI-5: quit while a tab switch is asking about a failed save leaves that question to be answered", async () => {
  const app = await start();
  backend.gate = (cmd) => {
    if (cmd === "commit") throw "disk full";
  };
  type(" EDIT");
  tabButton("b").click();
  await step();
  expect(dialogButton("Lose them and switch")).toBeTruthy();
  emit("menu", "quit");
  await step();
  expect(windowClose.destroyed).toBe(0);
  expect(dialogButton("Lose them and switch")).toBeTruthy();
  dialogButton("Stay here").click();
  await step();
  expect(dialog()).toBeNull();
  unmount(app);
});
