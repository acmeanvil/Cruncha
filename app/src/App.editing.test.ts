// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// ADR-0032 package 15's leftovers from packages 1, 2 and 6: an image import that finishes while
// the "unsaved" dialog is open, ⌘S in an image caption, the quit acknowledgement and "Run all
// here". The real App over a fake backend (test/appHarness.ts).
import { beforeEach, expect, test } from "vitest";
import { backend, cell, emit, seed, settle, shown, type, views, windowClose } from "./test/appHarness";
import { mount, unmount, flushSync } from "svelte";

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
const tabButton = (name: string) =>
  [...document.querySelectorAll<HTMLButtonElement>("nav.tabs button.tname")].find((b) => b.textContent!.trim().startsWith(name))!;
const dialog = () => document.querySelector<HTMLElement>("[role=dialog]");
const dialogButton = (label: string) => [...(dialog()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent!.trim() === label)!;
const alertText = () => [...document.querySelectorAll<HTMLElement>("[role=alert]")].map((e) => e.textContent).join(" | ");
const images = (doc: string) => [...backend.docs.get(doc)!.cells.values()].filter((c) => c.source.includes('"type":"image"'));
const committed = (doc: string, text: string) => backend.commits.some((c) => c.doc === doc && JSON.stringify(c.changes).includes(text));

/** Paste a screenshot into the shown editor; its import waits until the returned release. */
async function pasteHeldImage(): Promise<() => void> {
  let release!: () => void;
  const held = new Promise<void>((r) => (release = r));
  const before = backend.gate;
  backend.gate = (cmd, args) => (cmd === "import_image_bytes" ? held : before?.(cmd, args));
  const file = new File([new Uint8Array([137, 80, 78, 71])], "shot.png", { type: "image/png" });
  const ev = new Event("paste", { bubbles: true, cancelable: true }) as Event & { clipboardData: unknown };
  ev.clipboardData = { files: [file], types: ["Files"], getData: () => "" };
  views[views.length - 1].dom.dispatchEvent(ev);
  await settle();
  expect(backend.calls).toContain("import_image_bytes");
  return release;
}
const imageBlocks = () => {
  let n = 0;
  views[views.length - 1].state.doc.forEach((b: any) => (n += b.type.name === "image" ? 1 : 0));
  return n;
};

test("an image import that finishes while the 'unsaved' dialog is open is inserted when the user stays", async () => {
  const app = await start();
  let fail = true;
  type(" EDIT");
  const release = await pasteHeldImage();
  backend.gate = (cmd) => {
    if (cmd === "import_image_bytes") return undefined;
    if (cmd === "commit" && fail) throw "disk full";
  };
  tabButton("b").click(); // the save fails: asked, with the editor frozen
  await step();
  expect(dialog()?.textContent).toContain("disk full");
  release(); // the import finishes behind the dialog
  await step();
  expect(imageBlocks(), "nothing may change while the editor is frozen").toBe(0);
  dialogButton("Stay here").click();
  await step();
  expect(imageBlocks(), "the finished import was dropped").toBe(1);
  fail = false;
  tabButton("b").click();
  await step();
  expect(shown()).toEqual(["B1:Client B report"]);
  expect(images("DOCA")).toHaveLength(1);
  expect(images("DOCB")).toEqual([]);
  unmount(app);
}, 20000);

test("an image import that finishes while the 'unsaved' dialog is open says so when the user leaves", async () => {
  const app = await start();
  type(" EDIT");
  const release = await pasteHeldImage();
  backend.gate = (cmd) => {
    if (cmd === "commit") throw "disk full";
  };
  tabButton("b").click();
  await step();
  release();
  await step();
  dialogButton("Lose them and switch").click();
  await step();
  expect(shown()).toEqual(["B1:Client B report"]);
  expect(alertText()).toMatch(/pasted image wasn't inserted/);
  expect(images("DOCA")).toEqual([]);
  expect(images("DOCB")).toEqual([]);
  unmount(app);
}, 20000);

test("⌘S in an image caption saves what is typed; the caption stays focused", async () => {
  const img = JSON.stringify({ type: "image", attrs: { asset: "ab".repeat(32), mime: "image/png", px: [40, 20], caption: "" } });
  backend.docs.get("DOCA")!.cells.set("A3", cell("A3", "prose", "a2", img));
  const app = await start();
  for (const field of ["input.image-caption", "input.image-alt"]) {
    const input = document.querySelector<HTMLInputElement>(field)!;
    input.focus();
    input.value = `typed in ${field}`;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "s", metaKey: true, bubbles: true, cancelable: true }));
    await step();
    expect(committed("DOCA", `typed in ${field}`), `⌘S in ${field} didn't save`).toBe(true);
    expect(document.activeElement).toBe(input);
  }
  unmount(app);
});

test("a quit request is acknowledged at once, before anything is saved or asked", async () => {
  const app = await start();
  backend.gate = (cmd) => {
    if (cmd === "commit") throw "disk full";
  };
  type(" EDIT");
  emit("menu", "quit");
  await step();
  expect(backend.calls).toContain("quit_ack");
  expect(backend.calls.indexOf("quit_ack")).toBeLessThan(backend.calls.indexOf("commit"));
  // The page answered, so the question stays as long as the user likes.
  expect(dialog()?.textContent).toContain("disk full");
  expect(windowClose.destroyed).toBe(0);
  unmount(app);
});

test("AGENT-3: stored results not computed here offer 'Run all here', which runs every code cell", async () => {
  backend.docs.get("DOCA")!.cells.set("A3", cell("A3", "python", "a2", "y = 2"));
  const stored = { by: "user:someone@elsewhere", atUs: 1, env: "py", elsewhere: true, otherEnv: false };
  backend.answer = (cmd) => {
    if (cmd === "python_status") return { available: true, interpreter: "python", trusted: true, unvetted: [], sandboxed: true, sandboxError: null, hasPython: true, rustAvailable: false, hasRust: false };
    if (cmd === "results") return { A3: { tex: "", error: null, python: { state: "done", note: null, ms: 1, stdout: "", stderr: "", outputs: [], error: null, stored } } };
    if (cmd === "run_python") return {};
    return undefined;
  };
  const app = await start();
  const bar = () => document.querySelector<HTMLElement>(".python-bar");
  expect(bar()?.textContent).toContain("One code cell shows a result not computed on this computer");
  const run = [...bar()!.querySelectorAll("button")].find((b) => b.textContent === "Run all here")!;
  backend.calls.length = 0;
  run.click();
  await step();
  expect(backend.calls).toContain("run_python");
  // Every cell ran here now: nothing is left to offer.
  expect(bar()).toBeNull();
  unmount(app);
});

test("AGENT-3: no 'Run all here' when every stored result was computed here", async () => {
  backend.docs.get("DOCA")!.cells.set("A3", cell("A3", "python", "a2", "y = 2"));
  const stored = { by: "user:me@here", atUs: 1, env: "py", elsewhere: false, otherEnv: false };
  backend.answer = (cmd) => {
    if (cmd === "python_status") return { available: true, interpreter: "python", trusted: true, unvetted: [], sandboxed: true, sandboxError: null, hasPython: true, rustAvailable: false, hasRust: false };
    if (cmd === "results") return { A3: { tex: "", error: null, python: { state: "done", note: null, ms: 1, stdout: "", stderr: "", outputs: [], error: null, stored } } };
    return undefined;
  };
  const app = await start();
  expect(document.querySelector(".python-bar")).toBeNull();
  unmount(app);
});
