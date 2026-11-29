// SPDX-License-Identifier: GPL-3.0-or-later
// Image rows (ADR-0031 item 11): joining and leaving, and the cells they make.
import { expect, test, vi } from "vitest";
import { EditorState } from "prosemirror-state";
import type { Cell } from "../api";

vi.mock("../api", async (orig) => ({ ...(await orig<typeof import("../api")>()), api: {} }));

const { docFromCells, nodeToContent } = await import("./cells");
const { editorPlugins } = await import("./plugins");
const { canJoinNext, joinNext, leaveRow } = await import("./imageRow");

const H = (c: string) => c.repeat(64);
const img = (asset: string, caption: string) => JSON.stringify({ type: "image", attrs: { asset, mime: "image/png", px: [400, 200], caption } });
const cell = (id: string, key: string, source: string): Cell => ({
  id, kind: "prose", order_key: key, parent_id: null, source, attrs: {}, defines: [], reads: [],
  provenance: { state: "human" }, modified_by: "", modified_at_us: 1,
});
const para = JSON.stringify({ type: "paragraph", content: [{ type: "text", text: "after" }] });

function state() {
  return EditorState.create({
    doc: docFromCells([cell("A", "a0", img(H("a"), "Before")), cell("B", "a1", img(H("b"), "After")), cell("C", "a2", img(H("c"), "Third")), cell("P", "a3", para)]),
    plugins: editorPlugins(() => {}),
  });
}
const cells = (s: EditorState) => {
  const out: ReturnType<typeof nodeToContent>[] = [];
  s.doc.forEach((n) => out.push(nodeToContent(n)));
  return out;
};
const posOf = (s: EditorState, i: number) => {
  let p = 0;
  for (let k = 0; k < i; k++) p += s.doc.child(k).nodeSize;
  return p;
};

test("images join into a row of up to three, one cell that keeps the first image's", () => {
  let s = state();
  expect(canJoinNext(s, 0)).toBe(true);
  s = s.apply(joinNext(s, 0)!);
  let c = cells(s);
  expect(c.map((x) => x.id)).toEqual(["A", "C", "P"]);
  const row = JSON.parse(c[0].source);
  expect(row.type).toBe("image_row");
  expect(row.content.map((i: { attrs: { caption: string; width: number } }) => [i.attrs.caption, i.attrs.width])).toEqual([["Before", 0.49], ["After", 0.49]]);
  // No cell attributes inside, as cruncha-prose writes it.
  expect(c[0].source).not.toContain('"id"');
  // A row doesn't join what follows it; an image joins the row after it (a row of three).
  expect(canJoinNext(s, 0)).toBe(false);
  expect(canJoinNext(s, posOf(s, 1))).toBe(false); // C: a paragraph follows
  let t = state();
  t = t.apply(joinNext(t, posOf(t, 1))!); // B + C
  t = t.apply(joinNext(t, 0)!); // A joins the row B C
  c = cells(t);
  expect(c.map((x) => x.id)).toEqual(["A", "P"]);
  expect(JSON.parse(c[0].source).content.map((i: { attrs: { caption: string; width: number } }) => [i.attrs.caption, i.attrs.width])).toEqual([
    ["Before", 0.32],
    ["After", 0.32],
    ["Third", 0.32],
  ]);
});

test("an image leaves its row; a row of one becomes that image in the row's cell", () => {
  let s = state();
  s = s.apply(joinNext(s, 0)!);
  // The second image (in the row at 0: its children start at 1).
  const second = 1 + s.doc.child(0).child(0).nodeSize;
  s = s.apply(leaveRow(s, second)!);
  const c = cells(s);
  expect(c[0].id).toBe("A");
  expect(JSON.parse(c[0].source)).toMatchObject({ type: "image", attrs: { caption: "Before", width: 1 } });
  expect(JSON.parse(c[1].source)).toMatchObject({ type: "image", attrs: { caption: "After", width: 1 } });
  expect(c[1].id).not.toBe("A");
  expect(c.map((x) => x.id)).toContain("C");
});
