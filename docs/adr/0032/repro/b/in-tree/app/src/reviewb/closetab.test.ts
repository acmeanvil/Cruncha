// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// Review B (ADR-0032), UI-3: closing a tab whose save fails.
import { beforeEach, expect, test } from "vitest";
import { backend, seed, settle, shown, type, views } from "./harness";
import { mount, unmount, flushSync } from "svelte";

const { default: App } = await import("../App.svelte");
beforeEach(() => { document.body.innerHTML = ""; seed(); });

test("UI-3: a tab whose save fails closes without a word, and the edit is gone", async () => {
  const app = mount(App, { target: document.body });
  await settle(); flushSync();
  backend.gate = (cmd) => { if (cmd === "commit") throw "disk full"; };
  type(" EDIT");
  const close = [...document.querySelectorAll<HTMLButtonElement>("nav.tabs .tab")].find((t) => t.textContent!.includes("a"))!.querySelector<HTMLButtonElement>("button.tclose")!;
  close.click();
  await settle(); flushSync();
  const stillOpen = backend.docs.has("DOCA");
  const alert = document.querySelector("[role=alert]")?.textContent ?? null;
  console.log("calls after the edit:", backend.calls.filter((c) => c === "commit" || c === "close_document"), "| A still open:", stillOpen, "| alert:", alert, "| now showing:", shown()[0]);
  // What should hold: a document with an edit that could not be saved is not closed silently.
  expect(stillOpen || alert !== null, "closed with an unsaved edit and no message").toBe(true);
  unmount(app);
});
