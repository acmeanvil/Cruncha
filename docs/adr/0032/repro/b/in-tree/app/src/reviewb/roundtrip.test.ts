// SPDX-License-Identifier: GPL-3.0-or-later
// Review B (ADR-0032), UI-6/UI-8/UI-7: cells the editor can't show exactly are rewritten by the
// next save of anything else; a drag to the top re-keys every block below.
import { expect, test, vi } from "vitest";
import { EditorState } from "prosemirror-state";
import type { Cell } from "../lib/api";

const commit = vi.fn(async (..._a: unknown[]) => ({ info: {}, results: {} }));
vi.mock("../lib/api", () => ({ api: { commit: (...a: unknown[]) => commit(...a), previewCalc: async (s: string) => ({ tex: s, error: null }) } }));
const { docFromCells } = await import("../lib/editor/cells");
const { editorPlugins } = await import("../lib/editor/plugins");
const { DocSync } = await import("../lib/editor/sync");

const cell = (id: string, kind: string, key: string, source: string, extra: Partial<Cell> = {}): Cell =>
  ({ id, kind, order_key: key, parent_id: null, source, attrs: {}, defines: [], reads: [], provenance: { state: "human" }, modified_by: "user:x", modified_at_us: 1, ...extra }) as Cell;
const para = (t: string) => JSON.stringify({ type: "paragraph", content: [{ type: "text", text: t }] });

async function editFirstAndSave(cells: Cell[]) {
  commit.mockClear();
  let state = EditorState.create({ doc: docFromCells(cells), plugins: editorPlugins(() => {}) });
  const sync = new DocSync(() => state.doc, () => {}, () => {});
  sync.load(cells);
  state = state.apply(state.tr.insertText("!", 1)); // one character typed in the first paragraph
  sync.changed();
  await sync.flush();
  const changes = (commit.mock.calls[0]?.[0] ?? []) as { op: string; cell?: Cell; id?: string }[];
  return changes;
}

test("UI-6: a block from a newer Cruncha (an unknown node, mark or attribute) is rewritten when anything else is saved", async () => {
  const table = JSON.stringify({ type: "table", content: [{ type: "table_row", content: [{ type: "table_cell", content: [{ type: "text", text: "E = 200 GPa" }] }] }] });
  const underline = JSON.stringify({ type: "paragraph", content: [{ type: "text", text: "see note", marks: [{ type: "underline" }] }] });
  const image = JSON.stringify({ type: "image", attrs: { asset: "ab".repeat(32), mime: "image/png", px: [10, 10], orient: 0, flip: false, angle: 0, crop: null, width: 1, dpi: null, caption: "", alt: "", origin: "", reduced: null, overlay: [], adjust: null, layer: "front" } });
  const changes = await editFirstAndSave([cell("P", "prose", "a0", para("Intro")), cell("T", "prose", "a1", table), cell("U", "prose", "a2", underline), cell("I", "prose", "a3", image)]);
  for (const c of changes) console.log(c.op, c.cell?.id, c.cell?.source.slice(0, 110));
  // What should hold: typing in P saves P only.
  expect(changes.map((c) => c.cell?.id)).toEqual(["P"]);
});

test("UI-8: a prose cell's attrs (an agent's description on a prose cell) are wiped by the next save of anything else", async () => {
  const changes = await editFirstAndSave([cell("P", "prose", "a0", para("Intro")), cell("Q", "prose", "a1", para("Assumptions"), { attrs: { description: "from the agent" }, provenance: { state: "ai_accepted", session: "s", by: "user:x" } })]);
  for (const c of changes) console.log(c.op, c.cell?.id, JSON.stringify(c.cell?.attrs));
  expect(changes.map((c) => c.cell?.id)).toEqual(["P"]);
});

test("UI-7: dragging the last block to the top re-keys (and re-saves) every block below it", async () => {
  const n = 200;
  const cells = Array.from({ length: n }, (_, i) => cell(`C${i}`, "prose", `a${String(i).padStart(4, "0")}`, para(`p${i}`)));
  commit.mockClear();
  let state = EditorState.create({ doc: docFromCells(cells), plugins: editorPlugins(() => {}) });
  const sync = new DocSync(() => state.doc, () => {}, () => {});
  sync.load(cells);
  // What a drop does (prosemirror-view's drop handler for a move): delete the block, insert it
  // with its attributes (id and key included) at the drop position.
  const last = state.doc.lastChild!;
  const from = state.doc.content.size - last.nodeSize;
  state = state.apply(state.tr.delete(from, from + last.nodeSize).insert(0, last));
  sync.changed();
  await sync.flush();
  const changes = (commit.mock.calls[0]?.[0] ?? []) as { op: string; cell?: Cell }[];
  console.log("blocks moved: 1; cells in the commit:", changes.length, "| message:", commit.mock.calls[0]?.[1]);
  expect(changes.length).toBeLessThanOrEqual(2);
});
