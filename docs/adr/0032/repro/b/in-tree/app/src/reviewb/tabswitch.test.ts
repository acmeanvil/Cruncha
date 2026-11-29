// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// Review B (ADR-0032), UI-1: a keystroke between a tab switch and the other document appearing.
import { beforeEach, expect, test } from "vitest";
import { backend, seed, settle, shown, type, views } from "./harness";
import { mount, unmount, flushSync } from "svelte";

const { default: App } = await import("../App.svelte");

beforeEach(() => { document.body.innerHTML = ""; seed(); });

async function start() {
  const app = mount(App, { target: document.body });
  await settle();
  flushSync();
  expect(views.length).toBe(1);
  expect(shown()[0]).toContain("A1:Client A");
  return app;
}
const tabButton = (name: string) => [...document.querySelectorAll<HTMLButtonElement>("nav.tabs button.tname")].find((b) => b.textContent!.trim().startsWith(name))!;

test("UI-1: a keystroke after clicking another tab is committed into the other document", async () => {
  const app = await start();
  // The backend takes a moment over the tab switch (any of its round trips will do).
  let release!: () => void;
  backend.gate = (cmd) => (cmd === "history" ? new Promise<void>((r) => (release = r)) : undefined);
  tabButton("b").click();          // switch to document B
  await settle();                  // … the switch is waiting on the backend; A is still on screen
  expect(shown()[0]).toContain("A1:");
  type(" EXTRA");                  // the user is still typing (in what is still A's editor)
  backend.gate = null;
  release();
  await settle();
  flushSync();
  console.log("commits sent:", JSON.stringify(backend.commits.map((c) => ({ doc: c.doc, ids: c.changes.map((x: any) => x.cell?.id ?? x.id), message: c.message }))));
  console.log("document B now holds:", [...backend.docs.get("DOCB")!.cells.values()].map((c) => `${c.id}: ${c.source}`));
  console.log("editor shows:", shown());
  const intoB = backend.commits.filter((c) => c.doc === "DOCB");
  // What should hold: nothing typed in A's editor is ever committed to B.
  expect(intoB, "a commit of document A's cell went to document B").toEqual([]);
  unmount(app);
});

test("UI-2: after a failed save, leaving the tab and coming back shows the edit as Saved though it is not", async () => {
  const app = await start();
  let fail = true;
  backend.gate = (cmd) => { if (cmd === "commit" && fail) throw "disk full"; };
  type(" EDIT");
  tabButton("b").click();          // leaveTab flushes: the commit fails; nothing stops the switch
  await settle();
  flushSync();
  fail = false;
  expect(shown()[0]).toContain("B1:");
  tabButton("a").click();          // back to A: the stashed editor state returns
  await settle();
  flushSync();
  const status = document.querySelector("header.bar .status")?.textContent;
  console.log("A shows:", shown()[0], "| status:", status, "| A stored:", backend.docs.get("DOCA")!.cells.get("A1")!.source);
  console.log("commits:", JSON.stringify(backend.commits.map((c) => ({ doc: c.doc, ids: c.changes.map((x: any) => x.cell?.id ?? x.id) }))));
  const storedHasEdit = backend.docs.get("DOCA")!.cells.get("A1")!.source.includes("EDIT");
  const shownHasEdit = shown()[0].includes("EDIT");
  // What should hold: if the editor shows the edit and says Saved, the store has it.
  if (shownHasEdit && status === "Saved") expect(storedHasEdit, "shown as Saved but not stored").toBe(true);
  expect(backend.commits.filter((c) => c.doc === "DOCB"), "A's edit committed into B on retry").toEqual([]);
  unmount(app);
});
