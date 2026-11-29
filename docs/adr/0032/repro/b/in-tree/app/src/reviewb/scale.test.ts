// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// Review B (ADR-0032), PERF: the editor's own work per keystroke and per save at 1,000 and 5,000
// cells (model only and with the real EditorView in jsdom; jsdom is not WebKit: the numbers show
// how the cost grows, not what a user waits).
import { expect, test, vi } from "vitest";
import { EditorState } from "prosemirror-state";
import { EditorView } from "prosemirror-view";
import type { Cell } from "../lib/api";
import "./harness";

const commit = vi.fn(async (..._a: unknown[]) => ({ info: {}, results: {} }));
vi.mock("../lib/api", () => ({ api: { commit: (...a: unknown[]) => commit(...a), previewCalc: async (s: string) => ({ tex: s, error: null }) } }));
const { docFromCells } = await import("../lib/editor/cells");
const { editorPlugins } = await import("../lib/editor/plugins");
const { DocSync } = await import("../lib/editor/sync");
const { outlineOf } = await import("../lib/editor/outline");
const { variablesOf } = await import("../lib/editor/variables");
const { CalcView } = await import("../lib/editor/calcView");
const { Results } = await import("../lib/editor/results");

function make(n: number): Cell[] {
  const cells: Cell[] = [];
  for (let i = 0; i < n; i++) {
    const key = "a" + String(i).padStart(6, "0");
    const base = { id: `C${i}`, order_key: key, parent_id: null, attrs: {}, defines: [], reads: [], provenance: { state: "human" }, modified_by: "user:x", modified_at_us: 1 };
    if (i % 20 === 0) cells.push({ ...base, kind: "prose", source: JSON.stringify({ type: "heading", attrs: { level: 2 }, content: [{ type: "text", text: `Section ${i / 20}` }] }) } as Cell);
    else if (i % 4 === 1) cells.push({ ...base, kind: "prose", source: JSON.stringify({ type: "paragraph", content: [{ type: "text", text: `The load on member ${i} is taken from the frame analysis.` }] }) } as Cell);
    else cells.push({ ...base, kind: "calc", source: `x_${i} = ${i} kN·m + x_${Math.max(1, i - 1)} = ?? kN·m`, defines: [`x_${i}`] } as Cell);
  }
  return cells;
}
const ms = (f: () => void, reps = 1) => { const t = performance.now(); for (let i = 0; i < reps; i++) f(); return (performance.now() - t) / reps; };

for (const n of [1000, 5000]) {
  test(`PERF: editor model at ${n} cells`, async () => {
    const cells = make(n);
    let doc!: ReturnType<typeof docFromCells>;
    const build = ms(() => (doc = docFromCells(cells)));
    let state = EditorState.create({ doc, plugins: editorPlugins(() => {}) });
    // A keystroke in the middle paragraph: apply + the identity plugin's pass over every block.
    let pos = 0; let mid = 0;
    doc.forEach((node, p, i) => { if (i === Math.floor(n / 2) + 1 - (Math.floor(n / 2) % 4) + 0 && node.isTextblock) mid = p; if (!mid && i > n / 2 && node.type.name === "paragraph") mid = p; pos = p; });
    const key = ms(() => { state = state.apply(state.tr.insertText("x", mid + 1)); }, 50);
    const sync = new DocSync(() => state.doc, () => {}, () => {});
    sync.load(cells);
    sync.changed();
    const t = performance.now();
    await sync.flush();
    const save = performance.now() - t;
    const sent = (commit.mock.calls.at(-1)?.[0] as unknown[]).length;
    const results = new Results();
    const outline = ms(() => { outlineOf(state.doc, () => []); variablesOf(state.doc, (id) => results.committed(id)); }, 5);
    // The real view (jsdom): mount, and one keystroke through it.
    const host = document.createElement("div"); document.body.append(host);
    let view!: EditorView;
    const mount = ms(() => { view = new EditorView(host, { state, nodeViews: { calc: (node, v, getPos) => new CalcView(node, v, getPos, results, () => {}) } }); });
    const typed = ms(() => view.dispatch(view.state.tr.insertText("y", mid + 1)), 20);
    view.destroy();
    console.log(`${n} cells | build doc ${build.toFixed(1)} ms | keystroke (model) ${key.toFixed(2)} ms | save: diff + signatures ${save.toFixed(1)} ms, ${sent} cell(s) sent | outline + variables ${outline.toFixed(1)} ms | mount view (jsdom) ${mount.toFixed(0)} ms | keystroke through the view (jsdom) ${typed.toFixed(2)} ms`);
    expect(sent).toBe(1);
  }, 120000);
}
