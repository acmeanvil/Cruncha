// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// Review B (ADR-0032), UI-4: a calc being typed (its editor open, Enter not yet pressed) when the
// tab is closed from the menu (⌘W) or left by the keyboard (⌘⇧]).
import { beforeEach, expect, test } from "vitest";
import { backend, emit, seed, settle, views } from "./harness";
import { mount, unmount, flushSync } from "svelte";

const { default: App } = await import("../App.svelte");
beforeEach(() => { document.body.innerHTML = ""; seed(); });

async function openCalcAndType(text: string) {
  const v = views[0];
  let pos = -1;
  v.state.doc.forEach((n: any, p: number) => { if (n.attrs.id === "A2") pos = p; });
  (v.nodeDOM(pos) as any).calcView.open();
  const input = document.querySelector<HTMLTextAreaElement>("textarea.calc-input")!;
  input.focus();
  input.value = text;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await settle(5);
  expect(document.activeElement).toBe(input);
}

test("UI-4a: ⌘W (File → Close Tab) with a calc editor open loses what was typed in it", async () => {
  const app = mount(App, { target: document.body });
  await settle(); flushSync();
  await openCalcAndType("M = 50 kN");            // was "M = 5 kN"
  emit("menu", "close-tab");                     // what the backend emits for ⌘W
  await settle(); flushSync();
  const sent = backend.commits.filter((c) => c.doc === "DOCA");
  console.log("document A closed:", !backend.docs.has("DOCA"), "| commits to A:", sent.length);
  expect(sent.some((c) => JSON.stringify(c.changes).includes("M = 50 kN")), "the calc text typed before ⌘W was never committed").toBe(true);
  unmount(app);
});

test("UI-4b: ⌘⇧] (next tab) with a calc editor open loses what was typed in it", async () => {
  const app = mount(App, { target: document.body });
  await settle(); flushSync();
  await openCalcAndType("M = 50 kN");
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "]", metaKey: true, shiftKey: true, bubbles: true }));
  await settle(); flushSync();
  // … and back again.
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "]", metaKey: true, shiftKey: true, bubbles: true }));
  await settle(); flushSync();
  const stored = backend.docs.get("DOCA")!.cells.get("A2")!.source;
  let shownSource = "";
  views[views.length - 1].state.doc.forEach((n: any) => { if (n.attrs.id === "A2") shownSource = n.attrs.source; });
  console.log("stored:", stored, "| shown after coming back:", shownSource, "| editor still open:", !!document.querySelector("textarea.calc-input"));
  expect(stored === "M = 50 kN" || shownSource === "M = 50 kN" || !!document.querySelector("textarea.calc-input"), "the typed calc text is gone").toBe(true);
  unmount(app);
});
