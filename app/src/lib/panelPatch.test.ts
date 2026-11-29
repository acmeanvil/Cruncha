// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import type { PanelView } from "./api";
import { applyPatch, newer } from "./panelPatch";

const view = (seq: number, texts: string[]): PanelView =>
  ({ agentId: "a", agentName: null, agentVersion: null, running: true, ready: true, busy: true, entries: texts.map((text) => ({ type: "agent", text })), plan: [], permissions: [], options: [], used: 0, size: 0, totals: null, conversationId: null, seq }) as unknown as PanelView;

test("PERF-2: a patch replaces the entries from `from` on, and only applies to the view it was made from", () => {
  const v = view(4, ["a", "b", "c"]);
  const p = { base: 4, head: { ...view(5, []), busy: false }, from: 2, entries: [{ type: "agent", text: "c d" }, { type: "agent", text: "e" }] } as never;
  const next = applyPatch(v, p)!;
  expect(next.entries.map((e: any) => e.text)).toEqual(["a", "b", "c d", "e"]);
  expect([next.seq, next.busy]).toEqual([5, false]);
  expect(applyPatch(view(3, ["a"]), p), "a patch for another view").toBeNull();
  expect(applyPatch(null, p)).toBeNull();
});

test("a whole view older than the shown one is ignored", () => {
  expect(newer(view(5, []), view(4, []))).toBe(false);
  expect(newer(view(5, []), view(6, []))).toBe(true);
  expect(newer(null, view(1, []))).toBe(true);
});
