// SPDX-License-Identifier: GPL-3.0-or-later
// Find and replace (ADR-0045 §1, §2): find looks at everything written in the document;
// replace changes words, and never a calc or code it isn't inside.
import { describe, expect, it } from "vitest";
import { EditorState } from "prosemirror-state";
import type { Node } from "prosemirror-model";
import { schema } from "./schema";
import { canReplace, countsByKind, findKey, findMatches, findMeta, findPlugin, matchesIn, placeAfter, plainMatcher, replaceMatches, segments, type Query, type Scope } from "./find";
import { descriptionOf } from "./cells";

const { paragraph, heading, bullet_list, list_item, blockquote, calc, code_block, image, image_row, raw, hard_break } = schema.nodes;
const q = (text: string, over: Partial<Query> = {}): Query => ({ text, matchCase: false, wholeWord: false, ...over });
const p = (id: string, ...content: (string | Node)[]) =>
  paragraph.create({ id }, content.map((c) => (typeof c === "string" ? schema.text(c) : c)));
const calcOf = (id: string, source: string, description = "") =>
  calc.create({ id, source, cellAttrs: description ? JSON.stringify({ description }) : "{}" });
const codeOf = (id: string, source: string) => code_block.create({ id, lang: "python" }, schema.text(source));
const img = (caption: string, alt = "") => image.create({ asset: "ab", caption, alt });

/** A document with the word "span" in every place a document can hold text. */
function everything(): Node {
  return schema.node("doc", null, [
    heading.create({ id: "h", level: 2 }, schema.text("Span check")),
    p("t", "The span is ", schema.text("L_span", [schema.marks.code.create()]), hard_break.create(), "of the main span."),
    bullet_list.create({ id: "l" }, [list_item.create(null, [paragraph.create(null, schema.text("each span"))])]),
    blockquote.create({ id: "b" }, [paragraph.create(null, schema.text("span, quoted"))]),
    calcOf("c1", "L_span = 24 ft", "Clear span of the beam"),
    calcOf("c2", "M = w × L_span^2 / 8 = ?? kip·ft"),
    codeOf("py", "span = L_span.to('m')\nprint(span)"),
    image.create({ id: "i", asset: "ab", caption: "The span, looking north", alt: "A span" }),
    image_row.create({ id: "r" }, [img("West span"), img("East", "east span")]),
    raw.create({ id: "x", kind: "data", source: "span: 24" }),
  ]);
}
const find = (doc: Node, query: Query, scope: Scope | null = null) => findMatches(doc, plainMatcher(query), scope);

describe("the matcher", () => {
  it("finds plain text, as typed, with or without case and as a whole word", () => {
    const m = (text: string, query: Query) => plainMatcher(query)(text);
    expect(m("a.b a+b a.b", q("a.b"))).toEqual([[0, 3], [8, 11]]);
    expect(m("Span span SPAN", q("span"))).toHaveLength(3);
    expect(m("Span span SPAN", q("span", { matchCase: true }))).toEqual([[5, 9]]);
    // A whole word: not the L in L_1 or in kL, nor the span in spans.
    expect(m("L = L_1 + kL + 2 × L", q("L", { wholeWord: true, matchCase: true }))).toEqual([[0, 1], [19, 20]]);
    expect(m("spans span span's", q("span", { wholeWord: true }))).toEqual([[6, 10], [11, 15]]);
    expect(m("σ_y and σ", q("σ", { wholeWord: true }))).toEqual([[8, 9]]);
    expect(m("anything", q(""))).toEqual([]);
  });
});

describe("find (ADR-0045 §1)", () => {
  it("looks at everything written in the document, in document order", () => {
    const all = find(everything(), q("span"));
    expect(all.map((m) => `${m.cell}:${m.kind}`)).toEqual([
      "h:text",
      "t:text", "t:text", "t:text",
      "l:text",
      "b:text",
      "c1:calc", "c1:description",
      "c2:calc",
      "py:code", "py:code", "py:code",
      "i:caption", "i:caption",
      "r:caption", "r:caption",
      "x:raw",
    ]);
    expect(countsByKind(all)).toBe("6 in text, 2 in calcs, 3 in code, 1 in a description, 4 in captions, 1 in a block shown as source");
  });

  it("gives editor text its positions and an attribute its node, field and offsets", () => {
    const doc = everything();
    const all = find(doc, q("span"));
    for (const m of all.filter((x) => x.range)) expect(doc.textBetween(m.range!.from, m.range!.to).toLowerCase()).toBe("span");
    // Across a mark and after a line break in one paragraph.
    const t = all.filter((m) => m.cell === "t");
    expect(t.map((m) => m.quote.text.slice(m.quote.start, m.quote.end))).toEqual(["span", "span", "span"]);
    expect(t[2].quote.text).toBe("of the main span.");
    const c1 = all.find((m) => m.cell === "c1" && m.kind === "calc")!;
    expect(c1.attr).toMatchObject({ field: "source", start: 2, end: 6 });
    expect(doc.nodeAt(c1.attr!.pos)!.attrs.source).toBe("L_span = 24 ft");
    const row = all.filter((m) => m.cell === "r");
    expect(row.map((m) => [m.attr!.field, doc.nodeAt(m.attr!.pos)!.attrs.caption])).toEqual([["caption", "West span"], ["alt", "East"]]);
  });

  it("quotes a long line shortened around the match", () => {
    const long = `${"x".repeat(200)} needle ${"y".repeat(200)}`;
    const [m] = find(schema.node("doc", null, [p("a", long)]), q("needle"));
    expect(m.quote.text.length).toBeLessThan(100);
    expect(m.quote.text.slice(m.quote.start, m.quote.end)).toBe("needle");
    expect(m.quote.text.startsWith("…") && m.quote.text.endsWith("…")).toBe(true);
  });

  it("in a scope, looks at that cell only", () => {
    const doc = everything();
    expect(find(doc, q("span"), { id: "py", kind: "code" }).map((m) => m.kind)).toEqual(["code", "code", "code"]);
    expect(find(doc, q("span"), { id: "c1", kind: "calc" }).map((m) => m.kind)).toEqual(["calc", "description"]);
    expect(find(doc, q("span"), { id: "gone", kind: "calc" })).toEqual([]);
  });
});

describe("replace (ADR-0045 §2, §4)", () => {
  const state = (doc: Node) => EditorState.create({ doc });
  const cellOf = (doc: Node, id: string) => {
    let found: Node | null = null;
    doc.forEach((n) => {
      if (n.attrs.id === id) found = n;
    });
    return found! as Node;
  };

  it("with no scope changes words only: prose, descriptions and captions; never a calc, code or a raw block", () => {
    const doc = everything();
    const all = find(doc, q("span"));
    expect(all.filter((m) => canReplace(m, null)).map((m) => m.kind).filter((k, i, a) => a.indexOf(k) === i)).toEqual(["text", "description", "caption"]);
    const { tr, count } = replaceMatches(state(doc), all, "bay", null);
    expect(count).toBe(11);
    const after = tr.doc;
    expect(cellOf(after, "h").textContent).toBe("bay check");
    expect(cellOf(after, "t").textContent).toBe("The bay is L_bayof the main bay.");
    expect(cellOf(after, "l").textContent).toBe("each bay");
    expect(descriptionOf(cellOf(after, "c1").attrs.cellAttrs)).toBe("Clear bay of the beam");
    expect(cellOf(after, "i").attrs).toMatchObject({ caption: "The bay, looking north", alt: "A bay" });
    expect(cellOf(after, "r").child(0).attrs.caption).toBe("West bay");
    expect(cellOf(after, "r").child(1).attrs.alt).toBe("east bay");
    // What computes is untouched.
    expect(cellOf(after, "c1").attrs.source).toBe("L_span = 24 ft");
    expect(cellOf(after, "c2").attrs.source).toBe("M = w × L_span^2 / 8 = ?? kip·ft");
    expect(cellOf(after, "py").textContent).toBe("span = L_span.to('m')\nprint(span)");
    expect(cellOf(after, "x").attrs.source).toBe("span: 24");
    // Marks stay on the words they were on.
    expect(cellOf(after, "t").child(1).marks.map((m) => m.type.name)).toEqual(["code"]);
  });

  it("in a code cell changes that cell only", () => {
    const doc = everything();
    const scope: Scope = { id: "py", kind: "code" };
    // Even handed every match in the document, it changes the scope's alone.
    const { tr, count } = replaceMatches(state(doc), find(doc, q("span")), "length", scope);
    expect(count).toBe(3);
    expect(cellOf(tr.doc, "py").textContent).toBe("length = L_length.to('m')\nprint(length)");
    expect(cellOf(tr.doc, "t").textContent).toBe(cellOf(doc, "t").textContent);
    expect(cellOf(tr.doc, "c1").attrs.source).toBe("L_span = 24 ft");
  });

  it("in an open calc changes that calc's source and description only", () => {
    const doc = everything();
    const { tr, count } = replaceMatches(state(doc), find(doc, q("span")), "bay", { id: "c1", kind: "calc" });
    expect(count).toBe(2);
    expect(cellOf(tr.doc, "c1").attrs.source).toBe("L_bay = 24 ft");
    expect(descriptionOf(cellOf(tr.doc, "c1").attrs.cellAttrs)).toBe("Clear bay of the beam");
    expect(cellOf(tr.doc, "c2").attrs.source).toContain("L_span");
  });

  it("changes several matches in one attribute, and doesn't empty a calc", () => {
    const doc = schema.node("doc", null, [calcOf("a", "x", "x and x, x"), p("b", "x")]);
    const all = find(doc, q("x"));
    const scoped = replaceMatches(state(doc), all, "", { id: "a", kind: "calc" });
    expect(cellOf(scoped.tr.doc, "a").attrs.source).toBe("x"); // an emptied calc would be a removed calc
    expect(descriptionOf(cellOf(scoped.tr.doc, "a").attrs.cellAttrs)).toBe("and ,");
    expect(scoped.count).toBe(3);
    const words = replaceMatches(state(doc), all, "yy", null);
    expect(descriptionOf(cellOf(words.tr.doc, "a").attrs.cellAttrs)).toBe("yy and yy, yy");
    expect(cellOf(words.tr.doc, "b").textContent).toBe("yy");
  });
});

describe("the search the editor holds", () => {
  const start = (doc: Node) => EditorState.create({ doc, plugins: [findPlugin()] });
  const get = (s: EditorState) => findKey.getState(s)!;

  it("keeps its matches true as the document changes, and moves on after a replace", () => {
    let s = start(schema.node("doc", null, [p("a", "aa aa"), p("b", "aa")]));
    s = s.apply(findMeta(s.tr, { type: "search", query: q("aa"), scope: null }));
    expect([get(s).matches.length, get(s).current]).toEqual([3, 0]);
    s = s.apply(findMeta(s.tr, { type: "go", index: 1 }));
    // Replace the second with text that holds the search again: the next one is the third.
    const m = get(s).matches[1];
    const { tr } = replaceMatches(s, [m], "aaaa", null);
    s = s.apply(findMeta(tr, { type: "after", place: placeAfter(m, "aaaa") }));
    expect(get(s).matches.length).toBe(4);
    expect(get(s).matches[get(s).current].cell).toBe("b");
    // Going past the last wraps to the first; before the first, to the last.
    s = s.apply(findMeta(s.tr, { type: "go", index: get(s).matches.length }));
    expect(get(s).current).toBe(0);
    s = s.apply(findMeta(s.tr, { type: "go", index: -1 }));
    expect(get(s).current).toBe(3);
    // Typing that removes matches leaves the count right.
    s = s.apply(s.tr.delete(1, 6));
    expect([get(s).matches.length, get(s).current]).toEqual([2, 1]);
    s = s.apply(findMeta(s.tr, { type: "search", query: null, scope: null }));
    expect(get(s).matches).toEqual([]);
  });

  it("starts at the first match at or after the cursor", () => {
    let s = start(schema.node("doc", null, [p("a", "one two"), p("b", "two")]));
    s = s.apply(findMeta(s.tr, { type: "search", query: q("two"), scope: null, from: 9 }));
    expect(get(s).current).toBe(1);
  });
});

// Regular expressions (ADR-0045, added after the first version): the backend matches the
// strings the editor hands it and says what each match becomes; these are the editor's side.
describe("a regular expression's matches", () => {
  /** The backend, stood in for: a JS pattern over each segment, groups filled in. */
  const backend = (texts: string[], pattern: string, replacement?: string) =>
    texts.map((t) => [...t.matchAll(new RegExp(pattern, "g"))].map((m) => ({
      start: m.index, end: m.index + m[0].length, replacement: replacement == null ? null : m[0].replace(new RegExp(pattern), replacement),
    })));

  it("the strings handed over are every place find looks, and the answers land where they were found", () => {
    const doc = everything();
    const segs = segments(doc);
    expect(segs.map((s) => `${s.cell}:${s.kind}`)).toEqual([
      "h:text", "t:text", "l:text", "b:text", "c1:calc", "c1:description", "c2:calc", "py:code", "i:caption", "i:caption", "r:caption", "r:caption", "r:caption", "x:raw",
    ]);
    expect(segs.find((s) => s.cell === "t")!.text).toBe("The span is L_span\nof the main span.");
    const found = matchesIn(segs, backend(segs.map((s) => s.text), "[Ss]pan"));
    // The same matches, in the same places, as the plain search for the word.
    expect(found).toEqual(find(doc, q("span")));
    expect(segments(doc, { id: "py", kind: "code" }).map((s) => s.kind)).toEqual(["code"]);
  });

  it("each match is replaced by what it becomes, within Replace's reach", () => {
    const doc = schema.node("doc", null, [p("a", "Fig. 3 and Fig. 12"), calcOf("c", "x = 1", "see Fig. 4")]);
    const segs = segments(doc);
    const found = matchesIn(segs, backend(segs.map((s) => s.text), "Fig\\. (\\d+)", "Figure $1"));
    expect(found.map((m) => m.replaceWith)).toEqual(["Figure 3", "Figure 12", "Figure 4"]);
    const state = EditorState.create({ doc });
    const { tr, count } = replaceMatches(state, found, "ignored: each match says what it becomes", null);
    expect(count).toBe(3);
    expect(tr.doc.child(0).textContent).toBe("Figure 3 and Figure 12");
    expect(descriptionOf(tr.doc.child(1).attrs.cellAttrs)).toBe("see Figure 4");
    expect(placeAfter(found[0], "x")).toEqual([found[0].range!.from + "Figure 3".length, 0, 0]);
  });

  it("the editor holds them, carries them across an edit as stale, and takes the next answer", () => {
    const doc = schema.node("doc", null, [p("a", "ab ab"), calcOf("c", "ab = 1"), p("b", "ab")]);
    let s = EditorState.create({ doc, plugins: [findPlugin()] });
    const query = q("a(b)", { regex: true });
    // A search for a pattern has no matches until the backend answers.
    s = s.apply(findMeta(s.tr, { type: "search", query, scope: null }));
    expect([findKey.getState(s)!.matches.length, findKey.getState(s)!.stale]).toEqual([0, true]);
    const answer = (state: EditorState) => {
      const segs = segments(state.doc);
      return matchesIn(segs, backend(segs.map((x) => x.text), "a(b)", "<$1>"));
    };
    s = s.apply(findMeta(s.tr, { type: "matches", query, scope: null, matches: answer(s), at: { from: 4 } }));
    let f = findKey.getState(s)!;
    expect([f.matches.length, f.current, f.stale]).toEqual([4, 1, false]);
    // Typing before them: the marks move with their text, and are stale.
    s = s.apply(s.tr.insertText("xx ", 1));
    f = findKey.getState(s)!;
    expect(f.stale).toBe(true);
    expect(f.matches.filter((m) => m.range).map((m) => s.doc.textBetween(m.range!.from, m.range!.to))).toEqual(["ab", "ab", "ab"]);
    expect(s.doc.nodeAt(f.matches.find((m) => m.attr)!.attr!.pos)!.attrs.source).toBe("ab = 1");
    // Deleting one's text drops it.
    s = s.apply(s.tr.delete(4, 6));
    expect(findKey.getState(s)!.matches.length).toBe(3);
    // The next answer replaces them, keeping the place asked for.
    s = s.apply(findMeta(s.tr, { type: "matches", query, scope: null, matches: answer(s), at: { index: 2 } }));
    f = findKey.getState(s)!;
    expect([f.matches.length, f.current, f.stale]).toEqual([3, 2, false]);
    s = s.apply(findMeta(s.tr, { type: "matches", query, scope: null, matches: [], at: { index: 2 } }));
    expect(findKey.getState(s)!.current).toBe(-1);
  });
});
