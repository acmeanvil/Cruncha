// SPDX-License-Identifier: GPL-3.0-or-later
// Find and replace (ADR-0045 §1, §2).
//
// Find looks at everything written in the document: prose text, calc sources, descriptions,
// code, image captions and alt text, raw blocks. Most of that isn't editor text (a calc's
// source, a description and a caption are attributes), so matches are computed here from the
// document model, not by the editor's own search.
//
// Replace changes words, never a calculation it isn't inside: with no scope it reaches prose,
// descriptions and captions; scoped to a code cell or a calc (the one the user was editing)
// it reaches that cell only. `canReplace` is the whole rule; `replaceMatches` refuses the rest.
import { Plugin, PluginKey, type EditorState, type Transaction } from "prosemirror-state";
import { Decoration, DecorationSet } from "prosemirror-view";
import type { Node } from "prosemirror-model";
import { descriptionOf, withDescription } from "./cells";

export interface Query {
  text: string;
  matchCase: boolean;
  wholeWord: boolean;
  /** `text` is a regular expression. Its matches come from the backend (a linear-time
   *  engine: a pattern can't hang the window), so they arrive a moment after the search. */
  regex?: boolean;
}

/** Where the matches of a search are in a string: `[start, end)` pairs, in order, not
 *  overlapping, none empty. Plain text is the first matcher; a pattern matcher fits here. */
export type Matcher = (text: string) => [number, number][];

export type MatchKind = "text" | "calc" | "code" | "description" | "caption" | "raw";
export type Field = "source" | "description" | "caption" | "alt";

/** The cell find and replace are limited to: the code cell or calc the user was editing. */
export interface Scope {
  id: string;
  kind: "calc" | "code";
}

export interface Match {
  kind: MatchKind;
  /** The top-level block (cell) it is in: its id and position. */
  cell: string | null;
  blockPos: number;
  /** Editor text (prose, code): its positions in the document. */
  range: { from: number; to: number } | null;
  /** An attribute (a calc's source, a description, a caption): the node that carries it,
   *  the field and the offsets in its string. */
  attr: { pos: number; field: Field; start: number; end: number } | null;
  /** The line the match is on, with the match's offsets in it: what the bar quotes. */
  quote: { text: string; start: number; end: number };
  /** A regular expression's match: what it becomes, the replacement with its groups filled
   *  in. Absent, a replace puts the replacement as typed. */
  replaceWith?: string;
}

/** One string find looks in: a text block, or an attribute. */
export interface Segment {
  text: string;
  kind: MatchKind;
  cell: string | null;
  blockPos: number;
  /** Editor text: the document position of its first character. */
  base: number | null;
  /** An attribute: the node that carries it and the field. */
  attr: { pos: number; field: Field } | null;
}

const WORD = /[\p{L}\p{N}_]/u;

/** Plain text, as typed: every character literal. */
export function plainMatcher(q: Query): Matcher {
  if (!q.text) return () => [];
  const re = new RegExp(q.text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), q.matchCase ? "gu" : "giu");
  return (text) => {
    const out: [number, number][] = [];
    re.lastIndex = 0;
    for (let m = re.exec(text); m; m = re.exec(text)) {
      const start = m.index;
      const end = start + m[0].length;
      if (end === start) {
        re.lastIndex = end + 1;
        continue;
      }
      if (q.wholeWord) {
        // The characters either side aren't part of a word (surrogate pairs included).
        const before = start > 0 ? String.fromCodePoint(text.codePointAt(start - (isLow(text, start - 1) ? 2 : 1))!) : "";
        const after = end < text.length ? String.fromCodePoint(text.codePointAt(end)!) : "";
        if ((before && WORD.test(before)) || (after && WORD.test(after))) continue;
      }
      out.push([start, end]);
    }
    return out;
  };
}

function isLow(text: string, i: number): boolean {
  const c = text.charCodeAt(i);
  return i > 0 && c >= 0xdc00 && c <= 0xdfff;
}

/** The line of `text` around `[start, end)`, shortened to about 90 characters. */
function quoteOf(text: string, start: number, end: number): Match["quote"] {
  let a = text.lastIndexOf("\n", start - 1) + 1;
  let b = text.indexOf("\n", end);
  if (b < 0) b = text.length;
  if (end > b) b = end; // a match that runs over a line end
  const room = 90;
  let pre = "";
  let post = "";
  if (b - a > room) {
    const lead = Math.max(a, start - 30);
    if (lead > a) {
      a = lead;
      pre = "…";
    }
    if (b - a > room) {
      b = Math.max(end, a + room);
      post = "…";
    }
  }
  const line = text.slice(a, b).replace(/\n/g, " ");
  return { text: pre + line + post, start: start - a + pre.length, end: end - a + pre.length };
}

/** Every string find looks in, in document order; within `scope`, that cell's only. */
export function segments(doc: Node, scope: Scope | null = null): Segment[] {
  const out: Segment[] = [];
  doc.forEach((block, blockPos) => {
    const cell = (block.attrs.id as string | null) ?? null;
    if (scope && cell !== scope.id) return;
    const inText = (node: Node, pos: number, kind: MatchKind) => {
      // One character per position: text as it is, a line break for a hard break.
      const text = node.textBetween(0, node.content.size, undefined, "\n");
      if (text) out.push({ text, kind, cell, blockPos, base: pos + 1, attr: null });
    };
    const inAttr = (pos: number, field: Field, value: string, kind: MatchKind) => {
      if (value) out.push({ text: value, kind, cell, blockPos, base: null, attr: { pos, field } });
    };
    const image = (node: Node, pos: number) => {
      inAttr(pos, "caption", node.attrs.caption as string, "caption");
      inAttr(pos, "alt", node.attrs.alt as string, "caption");
    };
    switch (block.type.name) {
      case "calc":
        inAttr(blockPos, "source", block.attrs.source as string, "calc");
        inAttr(blockPos, "description", descriptionOf(block.attrs.cellAttrs as string), "description");
        break;
      case "code_block":
        inText(block, blockPos, "code");
        inAttr(blockPos, "description", descriptionOf(block.attrs.cellAttrs as string), "description");
        break;
      case "raw":
        inAttr(blockPos, "source", block.attrs.source as string, "raw");
        break;
      case "image":
        image(block, blockPos);
        break;
      case "image_row":
        block.forEach((child, offset) => image(child, blockPos + 1 + offset));
        break;
      default:
        if (block.isTextblock) inText(block, blockPos, "text");
        else {
          block.descendants((node, rel) => {
            if (!node.isTextblock) return true;
            inText(node, blockPos + 1 + rel, "text");
            return false;
          });
        }
    }
  });
  return out;
}

/** The matches that `spans` (one list per segment: start, end and, for a regular expression,
 *  what the match becomes) are in the document. */
export function matchesIn(segs: Segment[], spans: { start: number; end: number; replacement?: string | null }[][]): Match[] {
  const out: Match[] = [];
  segs.forEach((seg, i) => {
    for (const { start, end, replacement } of spans[i] ?? []) {
      const m: Match = {
        kind: seg.kind,
        cell: seg.cell,
        blockPos: seg.blockPos,
        range: seg.base != null ? { from: seg.base + start, to: seg.base + end } : null,
        attr: seg.attr ? { ...seg.attr, start, end } : null,
        quote: quoteOf(seg.text, start, end),
      };
      if (replacement != null) m.replaceWith = replacement;
      out.push(m);
    }
  });
  return out;
}

/** Every match of `matcher` in `doc`, in document order; within `scope`, that cell's only. */
export function findMatches(doc: Node, matcher: Matcher, scope: Scope | null = null): Match[] {
  const segs = segments(doc, scope);
  return matchesIn(segs, segs.map((seg) => matcher(seg.text).map(([start, end]) => ({ start, end }))));
}

/** Whether Replace may change this match (ADR-0045 §2, §4): with no scope, words only (prose,
 *  descriptions, captions); in a scope, that cell's own text. A raw block is never changed. */
export function canReplace(m: Match, scope: Scope | null): boolean {
  if (!scope) return m.kind === "text" || m.kind === "description" || m.kind === "caption";
  if (m.cell !== scope.id) return false;
  return scope.kind === "calc" ? m.kind === "calc" || m.kind === "description" : m.kind === "code" || m.kind === "description";
}

/** Where a match is, for ordering: document position, then field, then offset. */
function place(m: Match): [number, number, number] {
  if (m.range) return [m.range.from, 0, 0];
  const rank = { source: 1, description: 2, caption: 3, alt: 4 }[m.attr!.field];
  return [m.attr!.pos, rank, m.attr!.start];
}
const cmp = (a: [number, number, number], b: [number, number, number]) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2];

function fieldOf(node: Node, field: Field): string {
  if (field === "description") return descriptionOf(node.attrs.cellAttrs as string);
  return (node.attrs[field] as string) ?? "";
}

function withField(node: Node, field: Field, value: string): Record<string, unknown> {
  if (field === "description") return { ...node.attrs, cellAttrs: withDescription(node.attrs.cellAttrs as string, value) };
  return { ...node.attrs, [field]: value };
}

/**
 * Replace `matches` (found in this very document) with `replacement` (a regular expression's
 * match with what it becomes, `replaceWith`): the ones Replace may
 * change in `scope`, and no others. One transaction: one undo step. A calc whose source the
 * change would empty is left as it is (an empty calc is a removed calc; replacing words
 * doesn't remove cells). Returns the transaction and how many places it changed.
 */
export function replaceMatches(state: EditorState, matches: Match[], replacement: string, scope: Scope | null): { tr: Transaction; count: number } {
  const tr = state.tr;
  let count = 0;
  const todo = matches.filter((m) => canReplace(m, scope)).sort((a, b) => cmp(place(b), place(a))); // last first
  for (let i = 0; i < todo.length; ) {
    const m = todo[i];
    if (m.range) {
      const { from, to } = m.range;
      const text = m.replaceWith ?? replacement;
      if (text) tr.insertText(text, from, to);
      else tr.delete(from, to);
      count++;
      i++;
      continue;
    }
    // Every match in one attribute at once, from its end, so the offsets stay true.
    const { pos, field } = m.attr!;
    let j = i;
    const node = tr.doc.nodeAt(pos);
    let value = node ? fieldOf(node, field) : "";
    let n = 0;
    for (; j < todo.length && todo[j].attr?.pos === pos && todo[j].attr?.field === field; j++) {
      const { start, end } = todo[j].attr!;
      value = value.slice(0, start) + (todo[j].replaceWith ?? replacement) + value.slice(end);
      n++;
    }
    i = j;
    if (!node) continue;
    if (field === "source" && node.type.name === "calc" && value.trim() === "") continue;
    tr.setNodeMarkup(pos, undefined, withField(node, field, value));
    count += n;
  }
  return { tr, count };
}

// --- the editor plugin: the search in force, its matches and which one is current ----------

export interface FindState {
  query: Query | null;
  scope: Scope | null;
  matches: Match[];
  /** The current match's index, or -1. */
  current: number;
  /** A regular expression's matches after an edit: carried along until the backend answers
   *  again. Nothing is replaced from stale matches. */
  stale: boolean;
}

type FindMeta =
  | { type: "search"; query: Query | null; scope: Scope | null; from?: number }
  /** A regular expression's matches, as the backend found them in this very document:
   *  `at` chooses the current one (a position to start from, a place after a replace, or
   *  the index to keep). */
  | { type: "matches"; query: Query; scope: Scope | null; matches: Match[]; at?: { from: number } | { place: [number, number, number] } | { index: number } }
  | { type: "go"; index: number }
  /** After a replace: go to the first match at or after this place. */
  | { type: "after"; place: [number, number, number] };

export const findKey = new PluginKey<FindState>("find");
const EMPTY: FindState = { query: null, scope: null, matches: [], current: -1, stale: false };

/** The place just after `m` once it has been replaced by `replacement`. */
export function placeAfter(m: Match, replacement: string): [number, number, number] {
  const p = place(m);
  const n = (m.replaceWith ?? replacement).length;
  return m.range ? [m.range.from + n, 0, 0] : [p[0], p[1], p[2] + n];
}

function firstAtOrAfter(matches: Match[], at: [number, number, number]): number {
  if (matches.length === 0) return -1;
  const i = matches.findIndex((m) => cmp(place(m), at) >= 0);
  return i < 0 ? 0 : i; // past the last one: back to the top
}

/** Set the search (null: none), go to a match, or move on after a replace. */
export const findMeta = (tr: Transaction, meta: FindMeta) => tr.setMeta(findKey, meta);

/** Holds the search and keeps its matches true to the document as it changes; marks them. */
export function findPlugin(): Plugin<FindState> {
  return new Plugin<FindState>({
    key: findKey,
    state: {
      init: () => EMPTY,
      apply(tr, prev) {
        const meta = tr.getMeta(findKey) as FindMeta | undefined;
        if (meta?.type === "search") {
          if (!meta.query || !meta.query.text) return { ...EMPTY, scope: meta.scope };
          // A regular expression's matches come with a "matches" meta, once the backend answers.
          if (meta.query.regex) return { ...EMPTY, query: meta.query, scope: meta.scope, stale: true };
          const matches = findMatches(tr.doc, plainMatcher(meta.query), meta.scope);
          return { query: meta.query, scope: meta.scope, matches, current: firstAtOrAfter(matches, [meta.from ?? 0, 0, 0]), stale: false };
        }
        if (meta?.type === "matches") {
          const { matches, at } = meta;
          let current = matches.length ? 0 : -1;
          if (at && "from" in at) current = firstAtOrAfter(matches, [at.from, 0, 0]);
          else if (at && "place" in at) current = firstAtOrAfter(matches, at.place);
          else if (at && "index" in at) current = matches.length ? Math.min(Math.max(at.index, 0), matches.length - 1) : -1;
          return { query: meta.query, scope: meta.scope, matches, current, stale: false };
        }
        let next = prev;
        if (tr.docChanged && prev.query?.regex) {
          // Carried along the edit until the backend answers again: marks stay near their text.
          const matches = prev.matches.flatMap((m): Match[] => {
            if (m.range) {
              const from = tr.mapping.map(m.range.from, 1);
              const to = tr.mapping.map(m.range.to, -1);
              return from < to ? [{ ...m, range: { from, to } }] : [];
            }
            const r = tr.mapping.mapResult(m.attr!.pos, 1);
            return r.deleted ? [] : [{ ...m, attr: { ...m.attr!, pos: r.pos } }];
          });
          next = { ...prev, matches, current: matches.length ? Math.min(Math.max(prev.current, 0), matches.length - 1) : -1, stale: true };
        } else if (tr.docChanged && prev.query) {
          const matches = findMatches(tr.doc, plainMatcher(prev.query), prev.scope);
          next = { ...prev, matches, current: matches.length ? Math.min(Math.max(prev.current, 0), matches.length - 1) : -1 };
        }
        if (meta?.type === "go") {
          const n = next.matches.length;
          next = { ...next, current: n ? ((meta.index % n) + n) % n : -1 };
        } else if (meta?.type === "after") {
          next = { ...next, current: firstAtOrAfter(next.matches, meta.place) };
        }
        return next;
      },
    },
    props: {
      decorations(state) {
        const f = findKey.getState(state);
        if (!f || f.matches.length === 0) return null;
        const decos: Decoration[] = [];
        const blocks = new Map<number, boolean>(); // node position -> holds the current match
        f.matches.forEach((m, i) => {
          const now = i === f.current;
          if (m.range) decos.push(Decoration.inline(m.range.from, m.range.to, { class: now ? "find-hit find-now" : "find-hit" }));
          else blocks.set(m.attr!.pos, (blocks.get(m.attr!.pos) ?? false) || now);
        });
        for (const [pos, now] of blocks) {
          const node = state.doc.nodeAt(pos);
          if (node) decos.push(Decoration.node(pos, pos + node.nodeSize, { class: now ? "find-block find-now" : "find-block" }));
        }
        return DecorationSet.create(state.doc, decos);
      },
    },
  });
}

/** How many matches are of each kind, in words: "9 in text, 5 in calcs, 2 in code". */
export function countsByKind(matches: Match[]): string {
  const names: [MatchKind, string, string][] = [
    ["text", "in text", "in text"],
    ["calc", "in a calc", "in calcs"],
    ["code", "in code", "in code"],
    ["description", "in a description", "in descriptions"],
    ["caption", "in a caption", "in captions"],
    ["raw", "in a block shown as source", "in blocks shown as source"],
  ];
  const parts: string[] = [];
  for (const [kind, one, many] of names) {
    const n = matches.filter((m) => m.kind === kind).length;
    if (n) parts.push(`${n} ${n === 1 ? one : many}`);
  }
  return parts.join(", ");
}
