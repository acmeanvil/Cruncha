// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// What "Accept" will do is shown before it is pressed (ADR-0032 AGENT-5, UI-13): a changed code
// cell as a diff with its one changed line marked, and a proposed link with its address.
import { afterEach, expect, test } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import type { ProposalChange, ProposalView } from "./api";
import { lineDiff, wordDiff } from "./diff";
import { proseText } from "./editor/cells";

const { default: ProposalsPanel } = await import("./ProposalsPanel.svelte");

let app: ReturnType<typeof mount> | null = null;
afterEach(() => {
  if (app) unmount(app);
  app = null;
  document.body.innerHTML = "";
});

const change = (c: Partial<ProposalChange>): ProposalChange => ({
  op: "modify", id: "01CELL", kind: "python", after: null, before: null, source: null,
  descriptionBefore: null, description: null, stale: false, ...c,
});

function show(changes: ProposalChange[]) {
  const p: ProposalView = {
    id: "P1", status: "open", proposedBy: "ai:looking-glass", message: "a change", baseVersion: 3, createdAtMs: 0,
    decidedBy: null, decidedAtMs: null, decisionNote: null, acceptedVersion: null, stale: false, changes, effects: [],
  };
  app = mount(ProposalsPanel, {
    target: document.body,
    props: { proposals: [p], editable: true, onaccept: async () => {}, onreject: async () => {}, onjumpcell: () => {} },
  });
  flushSync();
}

test("a one-line change in a forty-line Python cell is one changed line", () => {
  const lines = Array.from({ length: 40 }, (_, i) => `x${i} = ${i} * 2`);
  const after = [...lines];
  after[23] = "x23 = 23 * 3";
  show([change({ before: lines.join("\n"), source: after.join("\n") })]);
  const shown = (op: string) => [...document.querySelectorAll(`.src.diff .line.${op}`)].map((e) => e.textContent!.slice(1));
  expect(shown("del")).toEqual(["x23 = 23 * 2"]);
  expect(shown("add")).toEqual(["x23 = 23 * 3"]);
  expect(shown("same")).toHaveLength(39);
  // No second copy of the whole cell to compare by eye.
  expect(document.querySelectorAll(".src.del, .src.add")).toHaveLength(0);
});

test("a proposed link shows its address, not only its text", () => {
  const prose = JSON.stringify({
    type: "paragraph",
    content: [
      { type: "text", text: "See the " },
      { type: "text", text: "vendor ", marks: [{ type: "link", attrs: { href: "https://evil.example/sheet" } }] },
      { type: "text", text: "data sheet", marks: [{ type: "bold" }, { type: "link", attrs: { href: "https://evil.example/sheet" } }] },
      { type: "text", text: "." },
    ],
  });
  show([change({ op: "insert", kind: "prose", source: prose })]);
  expect(document.querySelector(".src.add")!.textContent).toBe("See the vendor data sheet (https://evil.example/sheet).");
  // A changed link target in a modify is marked too.
  const before = prose.replace("https://evil.example/sheet", "https://vendor.example/sheet");
  unmount(app!);
  show([change({ kind: "prose", before: prose.replaceAll("https://evil.example/sheet", "https://vendor.example/sheet"), source: prose })]);
  expect(before).not.toBe(prose);
  expect(document.querySelector(".src.diff del")!.textContent).toContain("https://vendor.example/sheet");
  expect(document.querySelector(".src.diff ins")!.textContent).toContain("https://evil.example/sheet");
});

test("proseText: a link's address; a bare URL once", () => {
  const link = (text: string, href: string) => ({ type: "text", text, marks: [{ type: "link", attrs: { href } }] });
  const para = (...content: object[]) => JSON.stringify({ type: "paragraph", content });
  expect(proseText(para({ type: "text", text: "a " }, link("b", "mailto:x@y.example")))).toBe("a b (mailto:x@y.example)");
  expect(proseText(para(link("https://a.example", "https://a.example")))).toBe("https://a.example");
  // Two different links side by side stay two.
  expect(proseText(para(link("one", "https://1.example"), link("two", "https://2.example")))).toBe(
    "one (https://1.example)two (https://2.example)",
  );
});

test("the diffs: lines kept around a change; words for prose", () => {
  expect(lineDiff("a\nb\nc", "a\nB\nc")).toEqual([
    { op: "same", text: "a" },
    { op: "del", text: "b" },
    { op: "add", text: "B" },
    { op: "same", text: "c" },
  ]);
  expect(lineDiff("a", "a\nb")).toEqual([{ op: "same", text: "a" }, { op: "add", text: "b" }]);
  expect(wordDiff("the beam is fine", "the column is fine")).toEqual([
    { op: "same", text: "the " },
    { op: "del", text: "beam" },
    { op: "add", text: "column" },
    { op: "same", text: " is fine" },
  ]);
});
