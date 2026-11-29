// SPDX-License-Identifier: GPL-3.0-or-later
// A save writes only the blocks the user changed (ADR-0032 UI-6, UI-7, UI-8; from review B's
// `roundtrip` reproduction): a block this build can't show exactly, a prose cell's attributes
// and a block dragged elsewhere don't make other cells look edited.
import { expect, test, vi } from "vitest";
import { EditorState } from "prosemirror-state";
import type { Cell } from "../api";

const commit = vi.fn(async (..._a: unknown[]) => ({ info: { version: 2 }, results: {} }));
vi.mock("../api", () => ({ api: { commit: (...a: unknown[]) => commit(...a), previewCalc: async (s: string) => ({ tex: s, error: null }) } }));
const { cellToNode, docFromCells, nodeToContent } = await import("./cells");
const { editorPlugins, keptKeys } = await import("./plugins");
const { DocSync } = await import("./sync");
const { NEWER_PROSE } = await import("./schema");

const cell = (id: string, kind: string, key: string, source: string, extra: Partial<Cell> = {}): Cell =>
  ({ id, kind, order_key: key, parent_id: null, source, attrs: {}, defines: [], reads: [], provenance: { state: "human" }, modified_by: "user:x", modified_at_us: 1, ...extra }) as Cell;
const para = (t: string) => JSON.stringify({ type: "paragraph", content: [{ type: "text", text: t }] });
const target = { doc: "DOC", version: 1 };

function start(cells: Cell[]) {
  commit.mockClear();
  const s = { state: EditorState.create({ doc: docFromCells(cells), plugins: editorPlugins(() => {}) }) };
  const sync = new DocSync(() => s.state.doc, () => {}, () => {});
  sync.load(cells, target);
  return { s, sync };
}

async function editFirstAndSave(cells: Cell[]) {
  const { s, sync } = start(cells);
  s.state = s.state.apply(s.state.tr.insertText("!", 1)); // one character typed in the first paragraph
  sync.changed();
  await sync.flush();
  return (commit.mock.calls[0]?.[0] ?? []) as { op: string; cell?: Cell; id?: string }[];
}

// What a newer Cruncha might write: a node type, a mark and an image attribute this build
// doesn't know.
const table = JSON.stringify({ type: "table", content: [{ type: "table_row", content: [{ type: "table_cell", content: [{ type: "text", text: "E = 200 GPa" }] }] }] });
const underline = JSON.stringify({ type: "paragraph", content: [{ type: "text", text: "see note", marks: [{ type: "underline" }] }] });
const image = JSON.stringify({ type: "image", attrs: { asset: "ab".repeat(32), mime: "image/png", px: [10, 10], orient: 0, flip: false, angle: 0, crop: null, width: 1, dpi: null, caption: "", alt: "", origin: "", reduced: null, overlay: [], adjust: null, layer: "front" } });

test("UI-6: a block from a newer Cruncha (an unknown node, mark or attribute) isn't rewritten when anything else is saved", async () => {
  const changes = await editFirstAndSave([cell("P", "prose", "a0", para("Intro")), cell("T", "prose", "a1", table), cell("U", "prose", "a2", underline), cell("I", "prose", "a3", image)]);
  expect(changes.map((c) => c.cell?.id)).toEqual(["P"]);
});

test("UI-6: such a block is shown as stored, read-only, and keeps its source exactly", () => {
  for (const source of [table, underline, image]) {
    const node = cellToNode(cell("X", "prose", "a0", source, { attrs: { note: 1 } }));
    expect(node.type.name).toBe("raw");
    expect(node.attrs.kind).toBe("prose");
    const back = nodeToContent(node);
    expect(back).toMatchObject({ id: "X", kind: "prose", source, attrs: { note: 1 } });
  }
  expect(NEWER_PROSE).toMatch(/newer version of Cruncha/);
});

test("UI-6: blocks this build knows are shown as they are, even when stored in another form", () => {
  // Older or hand-written JSON: attributes left at their defaults, keys in another order.
  const heading = JSON.stringify({ content: [{ text: "Loads", type: "text" }], type: "heading", attrs: { level: 2 } });
  const oldImage = JSON.stringify({ type: "image", attrs: { asset: "cd".repeat(32), mime: "image/png", px: [4, 4] } });
  for (const source of [heading, oldImage, para("x"), JSON.stringify({ type: "paragraph" })]) {
    expect(cellToNode(cell("X", "prose", "a0", source)).type.name).not.toBe("raw");
  }
  // Text that isn't JSON is a plain paragraph, as cruncha_prose reads it.
  const text = cellToNode(cell("X", "prose", "a0", "plain words"));
  expect([text.type.name, text.textContent]).toEqual(["paragraph", "plain words"]);
});

test("UI-6: a block stored in another form is saved only when the user changes it", async () => {
  const heading = JSON.stringify({ content: [{ text: "Loads", type: "text" }], type: "heading", attrs: { level: 2 } });
  const changes = await editFirstAndSave([cell("P", "prose", "a0", para("Intro")), cell("H", "prose", "a1", heading)]);
  expect(changes.map((c) => c.cell?.id)).toEqual(["P"]);
});

test("UI-8: a prose cell's attrs (an agent's description on a prose cell) survive the next save of anything else", async () => {
  const changes = await editFirstAndSave([cell("P", "prose", "a0", para("Intro")), cell("Q", "prose", "a1", para("Assumptions"), { attrs: { description: "from the agent" }, provenance: { state: "ai_accepted", session: "s", by: "user:x" } as Cell["provenance"] })]);
  expect(changes.map((c) => c.cell?.id)).toEqual(["P"]);
});

test("UI-8: and survive an edit of that cell; they are not part of its source", async () => {
  const changes = await editFirstAndSave([cell("Q", "prose", "a0", para("Assumptions"), { attrs: { description: "from the agent" } })]);
  expect(changes).toHaveLength(1);
  expect(changes[0].cell!.attrs).toEqual({ description: "from the agent" });
  expect(changes[0].cell!.source).toBe(para("!Assumptions"));
});

test("UI-7: dragging the last block to the top re-keys (and re-saves) only that block", async () => {
  const n = 200;
  const cells = Array.from({ length: n }, (_, i) => cell(`C${i}`, "prose", `a${String(i).padStart(4, "0")}`, para(`p${i}`)));
  const { s, sync } = start(cells);
  // What a drop does (prosemirror-view's drop handler for a move): delete the block, insert it
  // with its attributes (id and key included) at the drop position.
  const last = s.state.doc.lastChild!;
  const from = s.state.doc.content.size - last.nodeSize;
  s.state = s.state.apply(s.state.tr.delete(from, from + last.nodeSize).insert(0, last));
  sync.changed();
  await sync.flush();
  const changes = (commit.mock.calls[0]?.[0] ?? []) as { op: string; cell?: Cell }[];
  expect(changes.map((c) => c.cell?.id)).toEqual([`C${n - 1}`]);
  expect(changes[0].cell!.order_key < "a0000").toBe(true);
});

test("UI-7: a block dragged down, and one dragged into the middle, re-key only themselves", async () => {
  for (const [take, to] of [[0, 9], [8, 3]]) {
    const cells = Array.from({ length: 10 }, (_, i) => cell(`C${i}`, "prose", `a${i}`, para(`p${i}`)));
    const { s, sync } = start(cells);
    const node = s.state.doc.child(take);
    let pos = 0;
    for (let i = 0; i < take; i++) pos += s.state.doc.child(i).nodeSize;
    let tr = s.state.tr.delete(pos, pos + node.nodeSize);
    let at = 0;
    for (let i = 0; i < to; i++) at += tr.doc.child(i).nodeSize;
    tr = tr.insert(at, node);
    s.state = s.state.apply(tr);
    sync.changed();
    await sync.flush();
    const changes = (commit.mock.calls[0]?.[0] ?? []) as { op: string; cell?: Cell }[];
    expect(changes.map((c) => c.cell?.id)).toEqual([`C${take}`]);
    const keys: string[] = [];
    s.state.doc.forEach((b) => keys.push(b.attrs.key));
    expect([...keys].sort()).toEqual(keys); // still in order
  }
});

test("keptKeys: a longest strictly increasing run, nulls never kept", () => {
  expect([...keptKeys(["b", "c", "d", "a"])].sort()).toEqual([0, 1, 2]);
  expect([...keptKeys(["z", "a", "b", "c"])].sort()).toEqual([1, 2, 3]);
  expect([...keptKeys(["a", null, "b", "b", "c"])].sort()).toEqual([0, 2, 4]);
  expect(keptKeys([]).size).toBe(0);
  expect(keptKeys([null, null]).size).toBe(0);
});
