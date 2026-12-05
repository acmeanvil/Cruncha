// SPDX-License-Identifier: GPL-3.0-or-later
// Editor plugins: cell identity (ids and order keys), keymaps and input rules.
import { Plugin, TextSelection, NodeSelection, type EditorState, type Transaction, type Command } from "prosemirror-state";
import { keymap } from "prosemirror-keymap";
import { baseKeymap, chainCommands, exitCode, setBlockType, toggleMark } from "prosemirror-commands";
import { history, redo, undo } from "prosemirror-history";
import { inputRules, textblockTypeInputRule, wrappingInputRule, InputRule } from "prosemirror-inputrules";
import { liftListItem, sinkListItem, splitListItem, wrapInList } from "prosemirror-schema-list";
import { dropCursor } from "prosemirror-dropcursor";
import { gapCursor } from "prosemirror-gapcursor";
import type { Mark, MarkType, Node } from "prosemirror-model";
import { keyBetween, ulid } from "./ids";
import { safeHref, schema } from "./schema";
import { symbolPlugin } from "./symbols";

/** The indices of a longest strictly increasing run (not necessarily adjacent) of `keys`,
 *  skipping nulls: the blocks whose keys can stay. O(n log n). */
export function keptKeys(keys: (string | null)[]): Set<number> {
  const tails: number[] = []; // tails[l]: index ending the best run of length l + 1
  const before = new Array<number>(keys.length).fill(-1);
  keys.forEach((k, i) => {
    if (k == null) return;
    let lo = 0;
    let hi = tails.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (keys[tails[mid]]! < k) lo = mid + 1;
      else hi = mid;
    }
    // An equal key (a copy) doesn't displace the earlier block: the original keeps its key.
    if (lo < tails.length && keys[tails[lo]] === k) return;
    before[i] = lo > 0 ? tails[lo - 1] : -1;
    tails[lo] = i;
  });
  const kept = new Set<number>();
  for (let i = tails.length ? tails[tails.length - 1] : -1; i >= 0; i = before[i]) kept.add(i);
  return kept;
}

/**
 * Keeps every top-level block a distinct cell: a fresh id for new blocks and for copies made
 * by splitting or pasting, and order keys that increase down the document. As few blocks as
 * possible are re-keyed (ADR-0032 UI-7): the longest increasing run of keys stays, and only
 * the others (a moved or dropped block, a new one) get keys between their neighbours. Runs
 * after every transaction that changes the document, so other code can create blocks without
 * ids.
 */
export const cellIdentity = new Plugin({
  appendTransaction(trs, _old, state) {
    if (!trs.some((tr) => tr.docChanged)) return null; // ADR-0032 PERF-1
    const doc = state.doc;
    const n = doc.childCount;
    const keys: (string | null)[] = new Array(n);
    let ordered = true;
    for (let i = 0; i < n; i++) {
      keys[i] = doc.child(i).attrs.key as string | null;
      if (keys[i] == null || (i > 0 && keys[i - 1] != null && keys[i]! <= keys[i - 1]!)) ordered = false;
    }
    const kept = ordered ? null : keptKeys(keys);
    // The next kept key after each block bounds a new one.
    const nextKept: (string | null)[] = new Array(n);
    if (kept) {
      let next: string | null = null;
      for (let i = n - 1; i >= 0; i--) {
        nextKept[i] = next;
        if (kept.has(i)) next = keys[i];
      }
    }
    const seen = new Set<string>();
    const fix = new Map<number, { id: string; key: string }>();
    let prev: string | null = null;
    let pos = 0;
    for (let i = 0; i < n; i++) {
      const node = doc.child(i);
      let id = node.attrs.id as string | null;
      let key = keys[i];
      const dupe = id == null || seen.has(id);
      if (dupe) id = ulid();
      seen.add(id!);
      if (kept && !kept.has(i)) key = keyBetween(prev, nextKept[i]);
      if (dupe || key !== node.attrs.key) fix.set(pos, { id: id!, key: key! });
      prev = key;
      pos += node.nodeSize;
    }
    if (fix.size === 0) return null;
    const tr = state.tr;
    for (const [pos, attrs] of fix) {
      const node = tr.doc.nodeAt(pos)!;
      tr.setNodeMarkup(pos, undefined, { ...node.attrs, ...attrs });
    }
    return tr.setMeta("addToHistory", false);
  },
});

/** The top-level block around the selection: its index and position. */
export function currentBlock(state: EditorState): { index: number; pos: number; node: Node } {
  const sel = state.selection;
  if (sel instanceof NodeSelection && sel.$from.depth === 0) {
    return { index: sel.$from.index(0), pos: sel.from, node: sel.node };
  }
  if (sel.$from.depth === 0) {
    // A gap cursor between blocks or after the last one (after atom cells such as calcs): the
    // block before it, so what goes "after the current block" lands at the cursor.
    const index = Math.max(0, Math.min(sel.$from.index(0), state.doc.childCount) - 1);
    let pos = 0;
    for (let i = 0; i < index; i++) pos += state.doc.child(i).nodeSize;
    return { index, pos, node: state.doc.child(index) };
  }
  const index = sel.$from.index(0);
  const pos = sel.$from.before(1);
  return { index, pos, node: state.doc.child(index) };
}

function isEmptyParagraph(n: Node) {
  return n.type === schema.nodes.paragraph && n.content.size === 0;
}

/** Insert `node` after the current block (or in place of an empty paragraph) and focus it. */
export function insertBlock(node: Node): Command {
  return (state, dispatch) => {
    if (!dispatch) return true;
    const { pos, node: cur } = currentBlock(state);
    let tr: Transaction;
    let at: number;
    if (isEmptyParagraph(cur)) {
      tr = state.tr.replaceWith(pos, pos + cur.nodeSize, node);
      at = pos;
    } else {
      at = pos + cur.nodeSize;
      tr = state.tr.insert(at, node);
    }
    if (node.isAtom) tr.setSelection(NodeSelection.create(tr.doc, at));
    else tr.setSelection(TextSelection.create(tr.doc, at + 1));
    dispatch(tr.scrollIntoView());
    return true;
  };
}

/** Insert `nodes` after the current block (or in place of an empty paragraph) as one step, so
 *  one undo takes them all out; the last is selected. */
export function insertBlocks(nodes: Node[]): Command {
  return (state, dispatch) => {
    if (nodes.length === 0) return false;
    if (!dispatch) return true;
    const { pos, node: cur } = currentBlock(state);
    const empty = isEmptyParagraph(cur);
    const at = empty ? pos : pos + cur.nodeSize;
    const tr = empty ? state.tr.replaceWith(pos, pos + cur.nodeSize, nodes) : state.tr.insert(at, nodes);
    const last = at + nodes.slice(0, -1).reduce((n, x) => n + x.nodeSize, 0);
    const node = nodes[nodes.length - 1];
    tr.setSelection(node.isAtom ? NodeSelection.create(tr.doc, last) : TextSelection.create(tr.doc, last + 1));
    dispatch(tr.scrollIntoView());
    return true;
  };
}

/** An image block (ADR-0031) for an image just stored. */
export function newImage(img: { asset: string; mime: string; px: [number, number]; orient: number; flip: boolean; reduced: [number, number] | null; origin: string }): Node {
  return schema.nodes.image.create({ asset: img.asset, mime: img.mime, px: img.px, orient: img.orient, flip: img.flip, reduced: img.reduced, origin: img.origin });
}

/** A page break (ADR-0028) after the current block, then a paragraph to go on typing in. */
export const insertPageBreak: Command = (state, dispatch) => {
  if (!dispatch) return true;
  const { pos, node: cur } = currentBlock(state);
  const nodes = [schema.nodes.page_break.create(), schema.nodes.paragraph.create()];
  const empty = isEmptyParagraph(cur);
  const at = empty ? pos : pos + cur.nodeSize;
  const tr = empty ? state.tr.replaceWith(pos, pos + cur.nodeSize, nodes) : state.tr.insert(at, nodes);
  dispatch(tr.setSelection(TextSelection.create(tr.doc, at + nodes[0].nodeSize + 1)).scrollIntoView());
  return true;
};

export const newCalc = () => schema.nodes.calc.create({ editing: true });
export const newCode = (lang = "python") => schema.nodes.code_block.create({ lang });
export const newParagraph = () => schema.nodes.paragraph.create();
export const newHeading = (level: number) => schema.nodes.heading.create({ level });

/** Move the current block up (-1) or down (+1). */
export function moveBlock(dir: -1 | 1): Command {
  return (state, dispatch) => {
    const { index, pos, node } = currentBlock(state);
    const target = index + dir;
    if (target < 0 || target >= state.doc.childCount) return false;
    if (!dispatch) return true;
    const offsetInNode = state.selection.from - pos;
    const tr = state.tr.delete(pos, pos + node.nodeSize);
    let insertAt = 0;
    for (let i = 0; i < target; i++) insertAt += tr.doc.child(i).nodeSize;
    // A moved block keeps its id; its key no longer fits, so cellIdentity re-keys it.
    tr.insert(insertAt, node.type.create({ ...node.attrs, key: null }, node.content, node.marks));
    if (node.isAtom) tr.setSelection(NodeSelection.create(tr.doc, insertAt));
    else tr.setSelection(TextSelection.create(tr.doc, Math.min(insertAt + offsetInNode, insertAt + node.nodeSize - 1)));
    dispatch(tr.scrollIntoView());
    return true;
  };
}

/** In a code block, Tab inserts spaces instead of leaving the editor. */
const codeTab: Command = (state, dispatch) => {
  if (state.selection.$from.parent.type !== schema.nodes.code_block) return false;
  dispatch?.(state.tr.insertText("    "));
  return true;
};

/** `**bold**`-style typing: when the closing delimiter is typed, the delimited text gets the
 *  mark and the delimiters go. `m[1]` is the character before the opening delimiter (kept),
 *  `m[2]` the text. */
function markRule(re: RegExp, type: MarkType, attrs?: (m: RegExpMatchArray) => Record<string, unknown> | null): InputRule {
  return new InputRule(re, (state, m, start, end) => {
    const lead = m[1] ?? "";
    const text = m[2];
    if (!text) return null;
    const a = attrs ? attrs(m) : {};
    if (a === null) return null;
    const from = start + lead.length;
    const $from = state.doc.resolve(from);
    if (!$from.parent.type.allowsMarkType(type)) return null;
    const marks: readonly Mark[] = type.create(a).addToSet($from.marks());
    const tr = state.tr.replaceWith(from, end, schema.text(text, marks));
    return tr.removeStoredMark(type);
  });
}

/** Markdown as you type. Blocks: `# ` heading, `- ` / `* ` list, `1. ` numbered list,
 *  `> ` quote, `---` rule, `` ``` `` code, `= ` calc. Marks: `**bold**`, `*italic*`,
 *  `_italic_` (not inside a word, so `f_c_` stays), `` `code` ``, `[text](https://…)`. */
export function markdownRules(): InputRule[] {
  const { nodes, marks } = schema;
  return [
    textblockTypeInputRule(/^(#{1,6})\s$/, nodes.heading, (m) => ({ level: m[1].length })),
    wrappingInputRule(/^\s*([-+*])\s$/, nodes.bullet_list),
    wrappingInputRule(
      /^(\d+)\.\s$/,
      nodes.ordered_list,
      (m) => ({ order: Number(m[1]) }),
      (m, n) => n.childCount + n.attrs.order === Number(m[1]),
    ),
    wrappingInputRule(/^\s*>\s$/, nodes.blockquote),
    // "\pagebreak" alone in a top-level paragraph: a page break, then a new paragraph (ADR-0028).
    new InputRule(/^\\pagebreak$/, (state, _m, start, end) => {
      const $s = state.doc.resolve(start);
      if ($s.depth !== 1 || $s.parent.type !== nodes.paragraph || $s.parent.content.size !== end - start) return null;
      const pos = $s.before(1);
      const tr = state.tr.replaceWith(pos, pos + $s.parent.nodeSize, [nodes.page_break.create(), nodes.paragraph.create()]);
      return tr.setSelection(TextSelection.create(tr.doc, pos + 2));
    }),
    // "---" in an empty top-level paragraph: a rule, then a new paragraph.
    new InputRule(/^--(-)$/, (state, _m, start, end) => {
      const $s = state.doc.resolve(start);
      if ($s.depth !== 1 || $s.parent.type !== nodes.paragraph || $s.parent.content.size !== end - start) return null;
      const pos = $s.before(1);
      const tr = state.tr.replaceWith(pos, pos + $s.parent.nodeSize, [nodes.horizontal_rule.create(), nodes.paragraph.create()]);
      return tr.setSelection(TextSelection.create(tr.doc, pos + 2));
    }),
    markRule(/(^|[^*])\*\*([^*\s](?:[^*]*[^*\s])?)\*\*$/, marks.strong),
    markRule(/(^|[^*\w])\*([^*\s](?:[^*]*[^*\s])?)\*$/, marks.em),
    markRule(/(^|[^_\w])_([^_\s](?:[^_]*[^_\s])?)_$/, marks.em),
    markRule(/(^|[^`])`([^`]+)`$/, marks.code),
    markRule(/(^|[^!])\[([^\]]+)\]\(([^)\s]+)\)$/, marks.link, (m) => {
      const href = safeHref(m[3]);
      return href ? { href } : null;
    }),
  ];
}

export function editorPlugins(onSubmit: () => void, onRunCode?: (id: string) => void) {
  const submit: Command = () => {
    onSubmit();
    return true;
  };
  /** Shift+Enter in a Python cell: save it and run it. */
  const runCode: Command = (state) => {
    const parent = state.selection.$from.parent;
    if (parent.type !== schema.nodes.code_block || parent.attrs.lang !== "python" || !onRunCode) return false;
    const id = parent.attrs.id as string | null;
    if (id) onRunCode(id);
    return true;
  };
  return [
    cellIdentity,
    // Before the keymaps: Tab after a backslash name completes it (ADR-0052).
    symbolPlugin(),
    inputRules({
      rules: [
        ...markdownRules(),
        textblockTypeInputRule(/^```(python|rust|tex)?\s$/, schema.nodes.code_block, (m) => ({ lang: m[1] ?? "python" })),
        // "= " at the start of an empty paragraph starts a calc.
        new InputRule(/^=\s$/, (state, _m, start, end) => {
          const $s = state.doc.resolve(start);
          if ($s.depth !== 1 || $s.parent.type !== schema.nodes.paragraph || $s.parent.content.size !== end - start) return null;
          const pos = $s.before(1);
          const tr = state.tr.replaceWith(pos, pos + $s.parent.nodeSize, newCalc());
          return tr.setSelection(NodeSelection.create(tr.doc, pos));
        }),
      ],
    }),
    history(),
    keymap({
      "Mod-z": undo,
      "Mod-Shift-z": redo,
      "Mod-y": redo,
      "Mod-b": toggleMark(schema.marks.strong),
      "Mod-i": toggleMark(schema.marks.em),
      "Mod-`": toggleMark(schema.marks.code),
      "Mod-e": insertBlock(newCalc()),
      "Mod-Alt-p": insertBlock(newCode("python")),
      "Mod-Alt-0": setBlockType(schema.nodes.paragraph),
      "Mod-Alt-1": setBlockType(schema.nodes.heading, { level: 1 }),
      "Mod-Alt-2": setBlockType(schema.nodes.heading, { level: 2 }),
      "Mod-Alt-3": setBlockType(schema.nodes.heading, { level: 3 }),
      "Mod-Alt-4": setBlockType(schema.nodes.heading, { level: 4 }),
      "Mod-Alt-5": setBlockType(schema.nodes.heading, { level: 5 }),
      "Mod-Alt-6": setBlockType(schema.nodes.heading, { level: 6 }),
      "Alt-ArrowUp": moveBlock(-1),
      "Alt-ArrowDown": moveBlock(1),
      "Mod-s": submit,
      // Save now; in a code block also leave it for a new paragraph below.
      "Mod-Enter": (state, dispatch) => {
        exitCode(state, dispatch);
        onSubmit();
        return true;
      },
      "Shift-Enter": runCode,
      "Mod-Shift-Enter": insertPageBreak,
      Enter: splitListItem(schema.nodes.list_item),
      Tab: chainCommands(codeTab, sinkListItem(schema.nodes.list_item)),
      "Shift-Tab": liftListItem(schema.nodes.list_item),
      "Mod-Shift-8": wrapInList(schema.nodes.bullet_list),
      "Mod-Shift-7": wrapInList(schema.nodes.ordered_list),
    }),
    keymap(baseKeymap),
    dropCursor(),
    gapCursor(),
  ];
}
