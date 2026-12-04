// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// Find and replace in the real editor component (ADR-0045 §1, §2) over a fake backend: ⌘F
// finds in every kind of cell, Replace all changes words in one version with its own message
// and leaves calcs and code alone, and a search opened inside a code cell stays in it.
import { expect, test, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import type { Cell } from "../api";

let version = 1;
const commits: { changes: { op: string; cell?: Cell }[]; message: string }[] = [];
vi.mock("../api", () => ({
  api: {
    pasteClashes: async () => [],
    renameCells: async (cells: { source: string }[]) => cells.map((c) => c.source),
    // The backend's pattern matcher, stood in for with the page's own.
    findRegex: async (pattern: string, matchCase: boolean, _wholeWord: boolean, texts: string[], replacement: string | null) => {
      let re: RegExp;
      try {
        re = new RegExp(pattern, matchCase ? "g" : "gi");
      } catch {
        throw "The pattern doesn't read: unclosed group";
      }
      const one = new RegExp(pattern, matchCase ? "" : "i");
      return {
        matches: texts.map((t) => [...t.matchAll(re)].map((m) => ({
          start: m.index, end: m.index + m[0].length, replacement: replacement == null ? null : m[0].replace(one, replacement),
        }))),
        truncated: false,
      };
    },
    // The backend's rename, stood in for: whole words, with its counts.
    renameVariable: async (cells: { kind: string; source: string }[], old: string, to: string) => {
      if (to === "taken") throw "the document already uses taken, and a rename never merges two names. A free name: taken2";
      const re = new RegExp(`(?<![\\w])${old}(?![\\w])`, "g");
      const sources = cells.map((c) => c.source.replace(re, to));
      const changed = cells.flatMap((c, i) => (sources[i] !== c.source ? [i] : []));
      return { old, new: to, sources, changed, definitions: 1, uses: changed.length - 1, codeCells: changed.filter((i) => cells[i].kind !== "calc").length, warnings: [] };
    },
    suffixNames: async () => ({}),
    markdownCells: async () => [],
    openUrl: async () => {},
    runPython: async () => ({}),
    stopPython: async () => {},
    previewCalc: async (s: string) => ({ tex: s, error: null }),
    commit: async (changes: { op: string; cell?: Cell }[], message: string) => {
      commits.push({ changes, message });
      version += 1;
      return { info: { id: "D", version, name: "t.cruncha" }, results: {}, cells: [] };
    },
  },
}));
vi.mock("../log", () => ({ logAction: () => {}, logWarn: () => {}, logError: () => {} }));
Element.prototype.scrollIntoView = () => {};
const { default: Editor } = await import("../Editor.svelte");

const cell = (id: string, kind: string, key: string, source: string, attrs: Record<string, unknown> = {}): Cell => ({
  id, kind, order_key: key, parent_id: null, source, attrs, defines: [], reads: [],
  provenance: { state: "human" }, modified_by: "", modified_at_us: 0,
});
const para = (text: string) => JSON.stringify({ type: "paragraph", content: [{ type: "text", text }] });

const settle = async () => {
  for (let i = 0; i < 12; i++) {
    await tick();
    await new Promise((r) => setTimeout(r, 5));
  }
  flushSync();
};
const press = (init: KeyboardEventInit) => window.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
function type(input: HTMLInputElement, text: string) {
  input.value = text;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}
const button = (root: Element, label: RegExp) => [...root.querySelectorAll("button")].find((b) => label.test(b.textContent ?? ""))!;

test("⌘F finds everywhere; Replace all changes words in one version and leaves calcs and code alone", async () => {
  const cells = [
    cell("P1", "prose", "a0", para("The span is short; the span governs.")),
    cell("C1", "calc", "a1", "L_span = 24 ft", { description: "Clear span" }),
    cell("C2", "calc", "a2", "M = w × L_span^2 / 8 = ?? kip·ft"),
    cell("Y1", "python", "a3", "span = 3\nprint(span)"),
  ];
  const host = document.createElement("div");
  document.body.append(host);
  const ed = mount(Editor, {
    target: host,
    props: {
      cells, results: {}, editable: true, loadKey: "1", docId: "D", version: 1,
      oncommitted: () => {}, onsavestate: () => {}, onoutline: () => {}, onvariables: () => {},
    },
  });
  flushSync();
  expect(host.querySelector('[role="search"]')).toBeNull();

  press({ key: "f", code: "KeyF", metaKey: true });
  await settle();
  const bar = host.querySelector('[role="search"]')!;
  expect(bar).not.toBeNull();
  type(bar.querySelector<HTMLInputElement>('input[aria-label="Find"]')!, "span");
  await settle();
  expect(bar.textContent).toContain("1 of 7");
  expect(bar.textContent).toContain("2 in text, 2 in calcs, 2 in code, 1 in a description");
  // Prose and code are highlighted in place; the calcs are marked.
  expect(host.querySelectorAll(".editor .find-hit").length).toBe(4);
  expect(host.querySelectorAll(".editor .find-block").length).toBe(2);

  // ⌘G goes on; in a calc the bar quotes the line.
  press({ key: "g", code: "KeyG", metaKey: true });
  press({ key: "g", code: "KeyG", metaKey: true });
  await settle();
  expect(bar.textContent).toContain("3 of 7");
  expect(bar.querySelector(".quote")!.textContent).toContain("L_span = 24 ft");

  // Replace: the bar says what it leaves alone, and Replace all is one version of its own.
  button(bar, /^▸$/).click();
  await settle();
  expect(bar.textContent).toContain("2 in calcs, 2 in code are not replaced from here");
  type(bar.querySelector<HTMLInputElement>('input[aria-label="Replace with"]')!, "bay");
  const before = commits.length;
  button(bar, /^All 3$/).click();
  await settle();
  const made = commits.slice(before);
  expect(made.map((c) => c.message)).toContain("Replace “span” with “bay”: 3 places");
  const mine = made.find((c) => c.message.startsWith("Replace"))!;
  const changed = Object.fromEntries(mine.changes.map((c) => [c.cell!.id, c.cell!]));
  expect(Object.keys(changed).sort()).toEqual(["C1", "P1"]);
  expect(changed.P1.source).toContain("The bay is short; the bay governs.");
  expect(changed.C1.source).toBe("L_span = 24 ft");
  expect(changed.C1.attrs).toMatchObject({ description: "Clear bay" });
  // What is left is what Replace doesn't reach.
  expect(bar.textContent).toContain("of 4");
  expect(bar.textContent).toContain("2 in calcs, 2 in code");

  // Esc closes the bar and clears the marks.
  bar.querySelector<HTMLInputElement>('input[aria-label="Find"]')!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  await settle();
  expect(host.querySelector('[role="search"]')).toBeNull();
  expect(host.querySelectorAll(".editor .find-hit, .editor .find-block").length).toBe(0);
  // Its window listeners go with it, so the next test's ⌘F reaches one editor only.
  await unmount(ed as never);
  host.remove();
}, 20000);

test("a rename changes every cell that uses the name in one version, and leaves words for Replace", async () => {
  const cells = [
    cell("P1", "prose", "a0", para("Here L_span is the clear span.")),
    cell("C1", "calc", "a1", "L_span = 24 ft", { description: "L_span, face to face" }),
    cell("C2", "calc", "a2", "M = w × L_span^2 / 8 = ?? kip·ft"),
    cell("Y1", "python", "a3", "half = L_span / 2"),
  ];
  const host = document.createElement("div");
  document.body.append(host);
  const ed = mount(Editor, {
    target: host,
    props: {
      cells, results: {}, editable: true, loadKey: "2", docId: "D", version: 1,
      oncommitted: () => {}, onsavestate: () => {}, onoutline: () => {}, onvariables: () => {},
    },
  }) as unknown as {
    planRename: (old: string, to: string) => Promise<{ changed: number[]; codeCells: number }>;
    renameVariable: (old: string, to: string) => Promise<{ plan: { changed: number[] }; inText: number }>;
    openReplace: (find: string, replacement: string) => Promise<void>;
  };
  flushSync();

  // The plan changes nothing; a refusal comes through as it is.
  const before = commits.length;
  const plan = await ed.planRename("L_span", "L_clear");
  expect([plan.changed, plan.codeCells]).toEqual([[0, 1, 2], 1]);
  await expect(ed.planRename("L_span", "taken")).rejects.toContain("A free name: taken2");
  expect(commits.length).toBe(before);

  const done = await ed.renameVariable("L_span", "L_clear");
  await settle();
  const mine = commits.slice(before).find((c) => c.message.startsWith("Rename"))!;
  expect(mine.message).toBe("Rename L_span to L_clear: 1 definition, 2 uses");
  const changed = Object.fromEntries(mine.changes.map((c) => [c.cell!.id, c.cell!]));
  expect(Object.keys(changed).sort()).toEqual(["C1", "C2", "Y1"]);
  expect(changed.C1.source).toBe("L_clear = 24 ft");
  expect(changed.C2.source).toBe("M = w × L_clear^2 / 8 = ?? kip·ft");
  expect(changed.Y1.source).toBe("half = L_clear / 2");
  // Words are not names: the prose and the description still say L_span, and are counted.
  expect(changed.C1.attrs).toMatchObject({ description: "L_span, face to face" });
  expect(done.inText).toBe(2);

  // "Review in text" opens Replace on the old name, whole word, with the new one ready.
  await ed.openReplace("L_span", "L_clear");
  await settle();
  const bar = host.querySelector('[role="search"]')!;
  expect(bar.querySelector<HTMLInputElement>('input[aria-label="Find"]')!.value).toBe("L_span");
  expect(bar.querySelector<HTMLInputElement>('input[aria-label="Replace with"]')!.value).toBe("L_clear");
  expect(bar.textContent).toContain("1 of 2");
  expect(bar.textContent).toContain("1 in text, 1 in a description");
  // Its window listeners go with it, so the next test's ⌘F reaches one editor only.
  await unmount(ed as never);
  host.remove();
}, 20000);

test("a regular expression finds by pattern, says when it doesn't read, and replaces with its groups", async () => {
  const cells = [
    cell("P1", "prose", "a0", para("See Fig. 3 and Fig. 12 for the loads.")),
    cell("C1", "calc", "a1", "n = 12", { description: "Bolts, Fig. 7" }),
    cell("Y1", "python", "a2", "# Fig. 9\nx = 1"),
  ];
  const host = document.createElement("div");
  document.body.append(host);
  const ed = mount(Editor, {
    target: host,
    props: {
      cells, results: {}, editable: true, loadKey: "3", docId: "D", version: 1,
      oncommitted: () => {}, onsavestate: () => {}, onoutline: () => {}, onvariables: () => {},
    },
  });
  flushSync();
  press({ key: "f", code: "KeyF", metaKey: true });
  await settle();
  const bar = host.querySelector('[role="search"]')!;
  const findInput = bar.querySelector<HTMLInputElement>('input[aria-label="Find"]')!;
  button(bar, /^▸$/).click();
  await settle();
  bar.querySelector<HTMLButtonElement>('button[aria-label="Regular expression"]')!.click();
  await settle();

  // A pattern that doesn't read says so, and nothing can be replaced.
  type(findInput, "Fig\\. (\\d+");
  await settle();
  expect(bar.querySelector('[role="alert"]')!.textContent).toContain("The pattern doesn't read");
  expect(button(bar, /^All/).disabled).toBe(true);

  type(findInput, "Fig\\. (\\d+)");
  await settle();
  expect(bar.querySelector('[role="alert"]')).toBeNull();
  expect(bar.textContent).toContain("1 of 4");
  expect(bar.textContent).toContain("2 in text, 1 in code, 1 in a description");
  expect(host.querySelectorAll(".editor .find-hit").length).toBe(3);

  // The replacement's groups are filled in per match, and shown before anything changes.
  type(bar.querySelector<HTMLInputElement>('input[aria-label="Replace with"]')!, "Figure $1");
  await settle();
  await settle();
  expect(bar.textContent).toContain("Figure 3");
  const before = commits.length;
  button(bar, /^All 3$/).click();
  await settle();
  await settle();
  const mine = commits.slice(before).find((c) => c.message.startsWith("Replace"))!;
  expect(mine.message).toBe("Replace /Fig\\. (\\d+)/ with “Figure $1”: 3 places");
  const changed = Object.fromEntries(mine.changes.map((c) => [c.cell!.id, c.cell!]));
  expect(Object.keys(changed).sort()).toEqual(["C1", "P1"]);
  expect(changed.P1.source).toContain("See Figure 3 and Figure 12 for the loads.");
  expect(changed.C1.attrs).toMatchObject({ description: "Bolts, Figure 7" });
  // The code cell is found and left alone, as with plain text.
  await settle();
  expect(bar.textContent).toContain("1 of 1");
  expect(bar.textContent).toContain("1 in code");
  // Its window listeners go with it, so the next test's ⌘F reaches one editor only.
  await unmount(ed as never);
  host.remove();
}, 20000);
