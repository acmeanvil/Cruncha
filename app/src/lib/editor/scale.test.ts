// SPDX-License-Identifier: GPL-3.0-or-later
// The editor's own work per keystroke and per save in a large document (ADR-0032 PERF-1; from
// review B's `scale` measurement). Model only: jsdom isn't WebKit, so the view isn't timed.
import { expect, test, vi } from "vitest";
import { EditorState, TextSelection } from "prosemirror-state";
import type { Cell } from "../api";

const commit = vi.fn(async (..._a: unknown[]) => ({ info: { version: 2 }, results: {} }));
vi.mock("../api", () => ({ api: { commit: (...a: unknown[]) => commit(...a), previewCalc: async (s: string) => ({ tex: s, error: null }) } }));
const { docFromCells } = await import("./cells");
const { editorPlugins } = await import("./plugins");
const { DocSync } = await import("./sync");

function make(n: number): Cell[] {
  const cells: Cell[] = [];
  for (let i = 0; i < n; i++) {
    const base = { id: `C${i}`, order_key: "a" + String(i).padStart(6, "0"), parent_id: null, attrs: {}, defines: [], reads: [], provenance: { state: "human" }, modified_by: "user:x", modified_at_us: 1 };
    if (i % 20 === 0) cells.push({ ...base, kind: "prose", source: JSON.stringify({ type: "heading", attrs: { level: 2 }, content: [{ type: "text", text: `Section ${i / 20}` }] }) } as Cell);
    else if (i % 4 === 1) cells.push({ ...base, kind: "prose", source: JSON.stringify({ type: "paragraph", content: [{ type: "text", text: `The load on member ${i} is taken from the frame analysis.` }] }) } as Cell);
    else cells.push({ ...base, kind: "calc", source: `x_${i} = ${i} kN·m`, defines: [`x_${i}`] } as Cell);
  }
  return cells;
}

/** The fastest of `reps` runs of `f`, in ms: the least disturbed by a loaded machine. */
function fastest(f: () => void, reps: number) {
  let best = Infinity;
  for (let i = 0; i < reps; i++) {
    const t = performance.now();
    f();
    best = Math.min(best, performance.now() - t);
  }
  return best;
}

test("PERF-1: at 5,000 cells a keystroke costs the model little, a selection move nothing, and a save serialises only what changed", async () => {
  const n = 5000;
  const cells = make(n);
  let state = EditorState.create({ doc: docFromCells(cells), plugins: editorPlugins(() => {}) });
  let mid = 0;
  state.doc.forEach((node, p, i) => {
    if (!mid && i > n / 2 && node.type.name === "paragraph") mid = p;
  });
  const sync = new DocSync(() => state.doc, () => {}, () => {});
  sync.load(cells, { doc: "DOC", version: 1 });

  // The first save serialises every block once; later ones only the blocks that changed.
  state = state.apply(state.tr.insertText("x", mid + 1));
  sync.changed();
  await sync.flush();
  expect((commit.mock.calls.at(-1)?.[0] as unknown[]).length).toBe(1);

  const key = fastest(() => (state = state.apply(state.tr.insertText("x", mid + 1))), 30);
  const select = fastest(() => (state = state.apply(state.tr.setSelection(TextSelection.create(state.doc, mid + 1)))), 30);
  // The fastest of several saves, each after one more keystroke: one save on a busy machine
  // (the whole suite in parallel) can take a GC pause.
  let saved = Infinity;
  for (let i = 0; i < 8; i++) {
    state = state.apply(state.tr.insertText("x", mid + 1));
    sync.changed();
    const t = performance.now();
    await sync.flush();
    saved = Math.min(saved, performance.now() - t);
    expect((commit.mock.calls.at(-1)?.[0] as unknown[]).length).toBe(1);
  }
  console.log(`${n} cells | keystroke (model) ${key.toFixed(2)} ms | selection move ${select.toFixed(3)} ms | save ${saved.toFixed(1)} ms`);
  // Generous bounds (the review measured 10 ms a keystroke and a save over every block):
  // they fail on the linear passes, not on a busy machine.
  expect(key).toBeLessThan(4);
  expect(select).toBeLessThan(1);
  expect(saved).toBeLessThan(20);
}, 60000);
