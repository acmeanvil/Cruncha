// SPDX-License-Identifier: GPL-3.0-or-later
// Image rows (ADR-0031 item 11): two or three images side by side, as one cell. An image joins
// the image (or row) after it, and leaves its row to stand on its own after it; each is one
// edit. In a row, each image's `width` is its share of the row.
import type { Node } from "prosemirror-model";
import { NodeSelection, type EditorState, type Transaction } from "prosemirror-state";
import { schema } from "./schema";

/** Each image's share of a row of `n`, the rest being the gaps between them. */
export const rowWidth = (n: number) => (n === 3 ? 0.32 : 0.49);

/** Where an image is: on its own at the top level, or in a row (the row, its position, and the
 *  image's index in it). */
export function placeOf(state: EditorState, pos: number): { row: Node; rowPos: number; index: number } | null {
  const $p = state.doc.resolve(pos);
  if ($p.parent.type !== schema.nodes.image_row) return null;
  return { row: $p.parent, rowPos: $p.before(), index: $p.index() };
}

/** The top-level block after the one at `pos`, and its position. */
function nextBlock(state: EditorState, pos: number): { node: Node; pos: number } | null {
  const node = state.doc.nodeAt(pos);
  if (!node) return null;
  const at = pos + node.nodeSize;
  const next = state.doc.nodeAt(at);
  return next ? { node: next, pos: at } : null;
}

/** Can the top-level image at `pos` join what follows it? */
export function canJoinNext(state: EditorState, pos: number): boolean {
  if (placeOf(state, pos) || state.doc.nodeAt(pos)?.type !== schema.nodes.image) return false;
  const next = nextBlock(state, pos);
  return !!next && (next.node.type === schema.nodes.image || (next.node.type === schema.nodes.image_row && next.node.childCount < 3));
}

const asItem = (n: Node, width: number) => schema.nodes.image.create({ ...n.attrs, id: null, key: null, width });

/** The top-level image at `pos` and the image or row after it, side by side: one row, which keeps
 *  the first image's cell. The image is selected after. */
export function joinNext(state: EditorState, pos: number): Transaction | null {
  if (!canJoinNext(state, pos)) return null;
  const first = state.doc.nodeAt(pos)!;
  const next = nextBlock(state, pos)!;
  const others: Node[] = next.node.type === schema.nodes.image ? [next.node] : Array.from({ length: next.node.childCount }, (_, i) => next.node.child(i));
  const n = 1 + others.length;
  const row = schema.nodes.image_row.create({ id: first.attrs.id, key: first.attrs.key }, [first, ...others].map((x) => asItem(x, rowWidth(n))));
  const tr = state.tr.replaceWith(pos, next.pos + next.node.nodeSize, row);
  return tr.setSelection(NodeSelection.create(tr.doc, pos + 1));
}

/** The image at `pos` out of its row, on its own after the row (full width); a row left with one
 *  image becomes that image, in the row's cell. */
export function leaveRow(state: EditorState, pos: number): Transaction | null {
  const place = placeOf(state, pos);
  if (!place) return null;
  const { row, rowPos, index } = place;
  const out = schema.nodes.image.create({ ...row.child(index).attrs, id: null, key: null, width: 1 });
  const rest = Array.from({ length: row.childCount }, (_, i) => row.child(i)).filter((_, i) => i !== index);
  const kept =
    rest.length === 1
      ? schema.nodes.image.create({ ...rest[0].attrs, id: row.attrs.id, key: row.attrs.key, width: 1 })
      : schema.nodes.image_row.create(row.attrs, rest.map((x) => asItem(x, rowWidth(rest.length))));
  const tr = state.tr.replaceWith(rowPos, rowPos + row.nodeSize, [kept, out]);
  return tr.setSelection(NodeSelection.create(tr.doc, rowPos + kept.nodeSize));
}
