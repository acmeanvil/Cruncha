// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// Review B (ADR-0032), UI-9: an image paste whose import finishes after a tab switch.
import { beforeEach, expect, test } from "vitest";
import { backend, seed, settle, shown, views } from "./harness";
import { mount, unmount, flushSync } from "svelte";

const { default: App } = await import("../App.svelte");
beforeEach(() => { document.body.innerHTML = ""; seed(); });

test("UI-9: an image pasted into document A lands in document B when the import finishes after a tab switch", async () => {
  const app = mount(App, { target: document.body });
  await settle(); flushSync();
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
  [...document.querySelectorAll<HTMLButtonElement>("nav.tabs button.tname")].find((b) => b.textContent!.trim().startsWith("b"))!.click();
  await settle(); flushSync();
  expect(shown()[0]).toContain("B1:");
  backend.gate = null;
  release();
  await settle(); flushSync();
  await new Promise((r) => setTimeout(r, 1700)); // the idle save
  await settle();
  const b = [...backend.docs.get("DOCB")!.cells.values()].filter((c) => c.source.includes('"type":"image"'));
  const a = [...backend.docs.get("DOCA")!.cells.values()].filter((c) => c.source.includes('"type":"image"'));
  console.log("image blocks stored: in A (where it was pasted):", a.length, "| in B (the tab showing when the import finished):", b.length);
  expect(b.length, "the image pasted into A was inserted into B").toBe(0);
  unmount(app);
}, 20000);
