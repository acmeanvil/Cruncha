// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// The trust banner (ADR-0038, ADR-0032 UX-4): it says what the sandbox does on this platform,
// lists the code that would run, and offers "Run this time" beside "Always trust this
// document"; a trusted document with new or changed code lists only that code. The real App
// over the fake backend (test/appHarness.ts).
import { beforeEach, expect, test } from "vitest";
import { backend, cell, seed, settle } from "./test/appHarness";
import { mount, unmount, flushSync } from "svelte";

const { default: App } = await import("./App.svelte");

beforeEach(() => {
  document.body.innerHTML = "";
  seed();
  const a = backend.docs.get("DOCA")!;
  a.cells.set("P1", cell("P1", "python", "a2", "import numpy as np\nx = np.ones(3)"));
  a.cells.set("R1", cell("R1", "rust", "a3", "let y = 2.0;"));
});

const step = async () => {
  await settle();
  flushSync();
};
const bar = () => document.querySelector<HTMLElement>(".python-bar");
const button = (label: string) => [...(bar()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent!.trim() === label);
const status = (over: object) => ({ available: true, interpreter: "/py", trusted: false, unvetted: [], sandboxed: true, hasPython: true, rustAvailable: true, hasRust: true, ...over });

test("an untrusted document: the sandbox said truly, its code listed, two choices", async () => {
  backend.python = status({});
  const app = mount(App, { target: document.body });
  await step();
  const text = bar()!.textContent!;
  expect(text).toContain("2 code cells that haven't run on this computer");
  expect(text).toContain("can't read your files, use the network or start other programs");
  expect(text).not.toContain("with your permissions");
  const listed = [...bar()!.querySelectorAll(".code-list button")].map((b) => b.textContent);
  expect(listed).toEqual(["Python: import numpy as np", "Rust: let y = 2.0;"]);
  expect(button("Trust and run")).toBeUndefined();
  button("Run this time")!.click();
  await step();
  expect(backend.invoked.find((c) => c.cmd === "trust_document")?.args.remember).toBe(false);
  button("Always trust this document")!.click();
  await step();
  expect(backend.invoked.filter((c) => c.cmd === "trust_document").map((c) => c.args.remember)).toEqual([false, true]);
  unmount(app);
});

test("without a sandbox (Linux for now) the banner says Python runs with the user's permissions", async () => {
  backend.python = status({ sandboxed: false });
  const app = mount(App, { target: document.body });
  await step();
  expect(bar()!.textContent).toContain("Python cells run with your permissions, like any program.");
  unmount(app);
});

test("a trusted document with new or changed code lists only that code, and Run runs it", async () => {
  backend.python = status({ trusted: true, unvetted: ["R1"] });
  const app = mount(App, { target: document.body });
  await step();
  expect(bar()!.textContent).toContain("1 code cell is new or changed since this document last ran on this computer");
  expect([...bar()!.querySelectorAll(".code-list button")].map((b) => b.textContent)).toEqual(["Rust: let y = 2.0;"]);
  button("Run it")!.click();
  await step();
  expect(backend.invoked.find((c) => c.cmd === "run_python")?.args.ids).toEqual(["R1"]);
  unmount(app);
});

test("new or changed code is asked about before 'Run all here', which would run it unread", async () => {
  backend.python = status({ trusted: true, unvetted: ["R1"] });
  const stored = { by: "user:someone@elsewhere", atUs: 1, env: "py", elsewhere: true, otherEnv: false };
  backend.answer = (cmd) =>
    cmd === "results" ? { P1: { tex: "", error: null, python: { state: "done", note: null, ms: 1, stdout: "", stderr: "", outputs: [], error: null, stored } } } : undefined;
  const app = mount(App, { target: document.body });
  await step();
  expect(bar()!.textContent).toContain("1 code cell is new or changed");
  expect(button("Run all here")).toBeUndefined();
  // Once it's approved, the stored results not computed here are offered.
  backend.python = status({ trusted: true, unvetted: [] });
  button("Run it")!.click();
  await step();
  expect(button("Run all here")).toBeDefined();
  unmount(app);
});

test("a trusted document whose code is all approved shows no banner", async () => {
  backend.python = status({ trusted: true });
  const app = mount(App, { target: document.body });
  await step();
  expect(bar()).toBeNull();
  unmount(app);
});
