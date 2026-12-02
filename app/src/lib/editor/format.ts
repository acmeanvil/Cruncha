// SPDX-License-Identifier: GPL-3.0-or-later
// The Format row of the toolbar: what the selection is (so buttons can light up or grey out)
// and the commands the buttons run. Everything here is a format the editor already has by
// Markdown typing or a shortcut (`**bold**`, `# `, `- `, ⌘B): the row makes them findable.
import { TextSelection, type Command, type EditorState } from "prosemirror-state";
import { lift, toggleMark, wrapIn } from "prosemirror-commands";
import { liftListItem, wrapInList } from "prosemirror-schema-list";
import type { MarkType, Node, NodeType, ResolvedPos } from "prosemirror-model";
import { insertBlocks } from "./plugins";
import { safeHref, schema } from "./schema";

export type MarkName = "strong" | "em" | "code" | "sub" | "sup";
export type ListName = "bullet_list" | "ordered_list";

export interface FormatState {
  /** The selection is in prose text (not a calc, a code cell, an image or a rule). */
  text: boolean;
  /** The text block's style: 0 for plain text, 1–6 for a heading; null when `text` is false. */
  level: number | null;
  /** Text ↔ heading is possible here (a top-level paragraph or heading). */
  canStyle: boolean;
  marks: Record<MarkName, boolean>;
  /** The link at the cursor or over the selection. */
  link: string | null;
  /** The list around the selection, innermost. */
  list: ListName | null;
  quote: boolean;
}

const NONE: FormatState = {
  text: false,
  level: null,
  canStyle: false,
  marks: { strong: false, em: false, code: false, sub: false, sup: false },
  link: null,
  list: null,
  quote: false,
};

function hasMark(state: EditorState, type: MarkType): boolean {
  const { from, to, empty, $from } = state.selection;
  if (empty) return !!type.isInSet(state.storedMarks ?? $from.marks());
  return state.doc.rangeHasMark(from, to, type);
}

/** The innermost ancestor of one of `types`, with its depth. */
function ancestor($pos: ResolvedPos, types: NodeType[]): { node: Node; depth: number } | null {
  for (let d = $pos.depth; d > 0; d--) {
    const node = $pos.node(d);
    if (types.includes(node.type)) return { node, depth: d };
  }
  return null;
}

/** The link mark's extent around `$pos` in its text block, and its target. */
function linkAround($pos: ResolvedPos): { from: number; to: number; href: string } | null {
  const type = schema.marks.link;
  const parent = $pos.parent;
  const start = $pos.start();
  // The child the cursor is in or just after: the end of a link still counts as in it.
  let index = $pos.index();
  let mark = index < parent.childCount ? type.isInSet(parent.child(index).marks) : undefined;
  if (!mark && $pos.textOffset === 0 && index > 0) {
    index -= 1;
    mark = type.isInSet(parent.child(index).marks);
  }
  if (!mark) return null;
  let first = index;
  let last = index;
  while (first > 0 && mark.isInSet(parent.child(first - 1).marks)) first--;
  while (last + 1 < parent.childCount && mark.isInSet(parent.child(last + 1).marks)) last++;
  let from = start;
  for (let i = 0; i < first; i++) from += parent.child(i).nodeSize;
  let to = from;
  for (let i = first; i <= last; i++) to += parent.child(i).nodeSize;
  return { from, to, href: mark.attrs.href as string };
}

/** What the Format row shows for a selection. */
export function formatState(state: EditorState): FormatState {
  const { $from, $to } = state.selection;
  const { paragraph, heading, bullet_list, ordered_list, blockquote } = schema.nodes;
  const parent = $from.parent;
  if (!$from.sameParent($to) && $from.depth === 0) return NONE;
  if (parent.type !== paragraph && parent.type !== heading) return NONE;
  const marks = { ...NONE.marks };
  for (const name of Object.keys(marks) as MarkName[]) marks[name] = hasMark(state, schema.marks[name]);
  const list = ancestor($from, [bullet_list, ordered_list]);
  const around = state.selection.empty ? linkAround($from) : null;
  let link = around?.href ?? null;
  if (!state.selection.empty) {
    state.doc.nodesBetween(state.selection.from, state.selection.to, (n) => {
      const m = schema.marks.link.isInSet(n.marks);
      if (m && link == null) link = m.attrs.href as string;
    });
  }
  return {
    text: true,
    level: parent.type === heading ? (parent.attrs.level as number) : 0,
    canStyle: $from.depth === 1 && $from.sameParent($to),
    marks,
    link,
    list: list ? (list.node.type.name as ListName) : null,
    quote: !!ancestor($from, [blockquote]),
  };
}

/** Bold, italic, code, subscript, superscript: on for the selection, or for what is typed next. */
export function toggleFormat(name: MarkName): Command {
  return toggleMark(schema.marks[name]);
}

/** Plain text (0) or a heading (1–6) for the top-level text block at the cursor. The block
 *  stays the same cell: its id, order key and attributes are kept. */
export function setStyle(level: number): Command {
  return (state, dispatch) => {
    const { $from, $to } = state.selection;
    const { paragraph, heading } = schema.nodes;
    const node = $from.parent;
    if ($from.depth !== 1 || !$from.sameParent($to) || (node.type !== paragraph && node.type !== heading)) return false;
    const now = node.type === heading ? (node.attrs.level as number) : 0;
    if (now === level) return false;
    if (dispatch) {
      const keep = { id: node.attrs.id, key: node.attrs.key, cellAttrs: node.attrs.cellAttrs, from: node.attrs.from };
      const pos = $from.before(1);
      dispatch(state.tr.setNodeMarkup(pos, level === 0 ? paragraph : heading, level === 0 ? keep : { ...keep, level }).scrollIntoView());
    }
    return true;
  };
}

/** A bulleted or numbered list: wraps the paragraph; in a list of that kind, takes the item
 *  out; in a list of the other kind, changes the list. */
export function toggleList(name: ListName): Command {
  return (state, dispatch) => {
    const { bullet_list, ordered_list, list_item } = schema.nodes;
    const type = schema.nodes[name];
    const around = ancestor(state.selection.$from, [bullet_list, ordered_list]);
    if (!around) return wrapInList(type)(state, dispatch);
    if (around.node.type === type) return liftListItem(list_item)(state, dispatch);
    if (dispatch) {
      const pos = state.selection.$from.before(around.depth);
      const a = around.node.attrs;
      const keep = { id: a.id, key: a.key, cellAttrs: a.cellAttrs, from: a.from };
      dispatch(state.tr.setNodeMarkup(pos, type, keep).scrollIntoView());
    }
    return true;
  };
}

/** A block quote around the selection, or out of the one it is in. */
export const toggleQuote: Command = (state, dispatch) => {
  const { blockquote } = schema.nodes;
  if (ancestor(state.selection.$from, [blockquote])) return lift(state, dispatch);
  return wrapIn(blockquote)(state, dispatch);
};

/** A horizontal rule after the current block, then a paragraph to go on typing in. */
export const insertRule: Command = (state, dispatch) =>
  insertBlocks([schema.nodes.horizontal_rule.create(), schema.nodes.paragraph.create()])(state, dispatch);

/** What the user typed as a link target, as a target the editor follows: `https://…`,
 *  `http://…` or `mailto:…`. A bare address gets `https://`, an email address `mailto:`.
 *  Null for anything else (`javascript:`, a file path, text with spaces). */
export function linkHref(typed: string): string | null {
  const t = typed.trim();
  if (!t || /\s/.test(t)) return null;
  const safe = safeHref(t);
  if (safe) return safe;
  if (/^[a-z][a-z0-9+.-]*:/i.test(t)) return null; // another scheme
  if (/^[^@/]+@[^@/]+\.[^@/]+$/.test(t)) return `mailto:${t}`;
  if (/^[^/]+\.[^/.]{2,}(\/.*)?$/.test(t)) return `https://${t}`;
  return null;
}

/** The text a link command acts on: the selection, or the whole link the cursor is in. */
export function linkTarget(state: EditorState): { from: number; to: number; href: string | null } {
  const { from, to, empty, $from } = state.selection;
  if (empty) {
    const around = linkAround($from);
    return around ?? { from, to, href: null };
  }
  return { from, to, href: formatState(state).link };
}

/** Link the selection (or the link at the cursor) to `href`; with nothing selected and no
 *  link there, the address itself is inserted as the link's text. `null` removes the link.
 *  `href` is checked: an address the editor wouldn't follow is refused. */
export function setLink(href: string | null): Command {
  return (state, dispatch) => {
    const type = schema.marks.link;
    const { $from } = state.selection;
    if (!$from.parent.inlineContent || !$from.parent.type.allowsMarkType(type)) return false;
    const { from, to } = linkTarget(state);
    if (href == null) {
      if (from === to) return false;
      dispatch?.(state.tr.removeMark(from, to, type).scrollIntoView());
      return true;
    }
    const safe = safeHref(href);
    if (!safe) return false;
    if (dispatch) {
      const mark = type.create({ href: safe });
      const tr = state.tr;
      if (from === to) {
        tr.insert(from, schema.text(safe, mark.addToSet($from.marks())));
        tr.setSelection(TextSelection.create(tr.doc, from + safe.length));
      } else {
        tr.removeMark(from, to, type).addMark(from, to, mark);
      }
      dispatch(tr.scrollIntoView());
    }
    return true;
  };
}
