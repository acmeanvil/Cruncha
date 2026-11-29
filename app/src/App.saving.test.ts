// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// Saves belong to the document they were made in, and a save that fails is never silent
// (ADR-0032 package 1: UI-1, UI-2, UI-3, UI-9). The real App over a fake backend with two
// open documents (test/appHarness.ts), from review B's reproductions.
import { beforeEach, expect, test } from "vitest";
import { backend, seed, settle, shown, type, views, windowClose } from "./test/appHarness";
import { mount, unmount, flushSync } from "svelte";

const { default: App } = await import("./App.svelte");

beforeEach(() => {
  document.body.innerHTML = "";
  seed();
});

async function start() {
  const app = mount(App, { target: document.body });
  await settle();
  flushSync();
  expect(views.length).toBe(1);
  expect(shown()[0]).toContain("A1:Client A");
  return app;
}
const tabButton = (name: string) =>
  [...document.querySelectorAll<HTMLButtonElement>("nav.tabs button.tname")].find((b) => b.textContent!.trim().startsWith(name))!;
const closeButton = (name: string) =>
  [...document.querySelectorAll<HTMLElement>("nav.tabs .tab")].find((t) => t.querySelector(".tname")!.textContent!.trim().startsWith(name))!.querySelector<HTMLButtonElement>("button.tclose")!;
const dialog = () => document.querySelector<HTMLElement>("[role=dialog]");
const dialogButton = (label: string) => [...(dialog()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent!.trim() === label)!;
const status = () => document.querySelector("header.bar .status")?.textContent;
const stored = (doc: string, id: string) => backend.docs.get(doc)!.cells.get(id)?.source ?? null;
const step = async () => {
  await settle();
  flushSync();
};

test("UI-1: a keystroke while a tab switch waits on the backend never reaches the other document", async () => {
  const app = await start();
  // The backend takes a moment over the switch (any of its round trips will do).
  let release!: () => void;
  backend.gate = (cmd) => (cmd === "history" ? new Promise<void>((r) => (release = r)) : undefined);
  tabButton("b").click();
  await settle();
  expect(shown()[0]).toContain("A1:"); // A is still on screen…
  type(" EXTRA"); // …and the user is still typing in it
  backend.gate = null;
  release();
  await step();
  expect(backend.attempts.filter((c) => c.doc === "DOCB"), "a save of A's editor was sent to B").toEqual([]);
  expect([...backend.docs.get("DOCB")!.cells.keys()]).toEqual(["B1"]);
  expect(shown()).toEqual(["B1:Client B report"]);
  // A holds only what it stored, and shows exactly that when it comes back.
  tabButton("a").click();
  await step();
  expect(shown()[0]).toBe(`A1:${JSON.parse(stored("DOCA", "A1")!).content[0].text}`);
  expect(status()).toBe("Saved");
  unmount(app);
});

test("UI-1: an edit made before the switch is saved into its own document, even while the save is slow", async () => {
  const app = await start();
  type(" EDIT");
  let release!: () => void;
  backend.gate = (cmd) => (cmd === "commit" ? new Promise<void>((r) => (release = r)) : undefined);
  tabButton("b").click();
  await settle();
  type(" LATE"); // during the leaving tab's own save: not taken
  backend.gate = null;
  release();
  await step();
  expect(backend.attempts.map((c) => c.doc)).toEqual(["DOCA"]);
  expect(backend.attempts[0].base).toBe(3);
  expect(stored("DOCA", "A1")).toContain("load case EDIT");
  expect(stored("DOCA", "A1")).not.toContain("LATE");
  expect(shown()).toEqual(["B1:Client B report"]);
  tabButton("a").click();
  await step();
  expect(shown()[0]).toBe("A1:Client A: confidential load case EDIT");
  expect(status()).toBe("Saved");
  unmount(app);
});

test("UI-2: a failed save stops the switch and asks; staying keeps the edit, which is saved once saving works", async () => {
  const app = await start();
  let fail = true;
  backend.gate = (cmd) => {
    if (cmd === "commit" && fail) throw "disk full";
  };
  type(" EDIT");
  tabButton("b").click();
  await step();
  expect(dialog()?.textContent).toContain("disk full");
  expect(shown()[0]).toContain("A1:");
  dialogButton("Stay here").click();
  await step();
  expect(dialog()).toBeNull();
  expect(shown()[0]).toBe("A1:Client A: confidential load case EDIT");
  expect(status()).toBe("Not saved");
  // The editor takes edits again.
  type("!");
  expect(shown()[0]).toBe("A1:Client A: confidential load case EDIT!");
  fail = false;
  tabButton("b").click();
  await step();
  expect(shown()).toEqual(["B1:Client B report"]);
  expect(stored("DOCA", "A1")).toContain("load case EDIT!");
  expect(backend.commits.map((c) => c.doc)).toEqual(["DOCA"]);
  unmount(app);
});

test("UI-2: losing the edits on a failed save leaves nothing on screen that isn't stored", async () => {
  const app = await start();
  let fail = true;
  backend.gate = (cmd) => {
    if (cmd === "commit" && fail) throw "disk full";
  };
  type(" EDIT");
  tabButton("b").click();
  await step();
  dialogButton("Lose them and switch").click();
  await step();
  fail = false;
  expect(shown()).toEqual(["B1:Client B report"]);
  tabButton("a").click();
  await step();
  // Not the kept editor state with the lost edit, marked Saved: what A stored.
  expect(shown()[0]).toBe("A1:Client A: confidential load case");
  expect(status()).toBe("Saved");
  expect(backend.commits).toEqual([]);
  unmount(app);
});

test("UI-3: a tab whose save fails isn't closed without asking; closing anyway sends nothing after it", async () => {
  const app = await start();
  backend.gate = (cmd) => {
    if (cmd === "commit") throw "disk full";
  };
  type(" EDIT");
  closeButton("a").click();
  await step();
  expect(backend.docs.has("DOCA")).toBe(true);
  expect(dialog()?.textContent).toContain("disk full");
  dialogButton("Stay here").click();
  await step();
  expect(backend.docs.has("DOCA")).toBe(true);
  expect(shown()[0]).toContain("EDIT");
  // Closing again, and this time choosing to lose the edit.
  closeButton("a").click();
  await step();
  dialogButton("Close and lose them").click();
  await step();
  expect(backend.docs.has("DOCA")).toBe(false);
  expect(shown()).toEqual(["B1:Client B report"]);
  const after = backend.calls.slice(backend.calls.indexOf("close_document"));
  await new Promise((r) => setTimeout(r, 1700)); // an idle save would have gone out by now
  await settle();
  expect(backend.calls.slice(backend.calls.indexOf("close_document")).filter((c) => c === "commit")).toEqual(after.filter((c) => c === "commit"));
  expect(backend.attempts.filter((c) => c.doc === "DOCB")).toEqual([]);
  unmount(app);
}, 20000);

test("UI-3: the window doesn't close over a failed save unless the user chooses to lose it", async () => {
  const app = await start();
  backend.gate = (cmd) => {
    if (cmd === "commit") throw "disk full";
  };
  type(" EDIT");
  let prevented = false;
  const closing = windowClose.handler!({ preventDefault: () => (prevented = true) });
  await step();
  dialogButton("Stay here").click();
  await closing;
  expect(prevented).toBe(true);
  prevented = false;
  const again = windowClose.handler!({ preventDefault: () => (prevented = true) });
  await step();
  dialogButton("Close and lose them").click();
  await again;
  expect(prevented).toBe(false);
  // With nothing unsaved the window just closes.
  unmount(app);
});

test("UI-9: an image pasted into A whose import finishes after a switch to B is put in neither", async () => {
  const app = await start();
  let release!: () => void;
  backend.gate = (cmd) => (cmd === "import_image_bytes" ? new Promise<void>((r) => (release = r)) : undefined);
  // A screenshot pasted into A's editor.
  const file = new File([new Uint8Array([137, 80, 78, 71])], "shot.png", { type: "image/png" });
  const ev = new Event("paste", { bubbles: true, cancelable: true }) as Event & { clipboardData: unknown };
  ev.clipboardData = { files: [file], types: ["Files"], getData: () => "" };
  views[0].dom.dispatchEvent(ev);
  await settle();
  expect(backend.calls).toContain("import_image_bytes");
  // … the import is still running (a large image); the user switches to B.
  tabButton("b").click();
  await step();
  expect(shown()[0]).toContain("B1:");
  backend.gate = null;
  release();
  await step();
  await new Promise((r) => setTimeout(r, 1700)); // the idle save
  await settle();
  const images = (doc: string) => [...backend.docs.get(doc)!.cells.values()].filter((c) => c.source.includes('"type":"image"'));
  expect(images("DOCB"), "the image pasted into A was inserted into B").toEqual([]);
  expect(shown()).toEqual(["B1:Client B report"]);
  expect(backend.attempts.filter((c) => c.doc === "DOCB")).toEqual([]);
  unmount(app);
}, 20000);
