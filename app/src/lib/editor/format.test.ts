// SPDX-License-Identifier: GPL-3.0-or-later
// The Format row (format.ts): what it shows for a selection, and what its buttons do.
import { describe, expect, it } from "vitest";
import { EditorState, NodeSelection, TextSelection, type Command } from "prosemirror-state";
import type { Node } from "prosemirror-model";
import { schema } from "./schema";
import { formatState, insertRule, linkHref, linkTarget, setLink, setStyle, toggleFormat, toggleList, toggleQuote } from "./format";

const { paragraph, heading, bullet_list, ordered_list, list_item, blockquote, calc } = schema.nodes;
const p = (text: string, attrs: Record<string, unknown> = {}) => paragraph.create(attrs, text ? schema.text(text) : undefined);
const docOf = (...blocks: Node[]) => schema.node("doc", null, blocks);

/** A state with the text from `from` to `to` selected (positions in the document). */
function at(doc: Node, from: number, to = from) {
  return EditorState.create({ doc, selection: TextSelection.create(doc, from, to) });
}
function run(state: EditorState, cmd: Command): EditorState {
  let next = state;
  expect(cmd(state, (tr) => (next = state.apply(tr)))).toBe(true);
  return next;
}
const json = (s: EditorState) => s.doc.toJSON();

describe("what the Format row shows", () => {
  it("is off outside prose text: a selected calc", () => {
    const doc = docOf(calc.create({}, schema.text("a = 1")), p("text"));
    expect(formatState(EditorState.create({ doc, selection: NodeSelection.create(doc, 0) })).text).toBe(false);
    expect(formatState(at(doc, doc.child(0).nodeSize + 2)).text).toBe(true);
  });

  it("names the style, the marks, the list and the quote around the cursor", () => {
    const bold = schema.text("bold", [schema.marks.strong.create()]);
    const doc = docOf(
      heading.create({ level: 2 }, schema.text("Title")),
      paragraph.create(null, [schema.text("plain "), bold]),
      ordered_list.create(null, [list_item.create(null, [p("one")])]),
      blockquote.create(null, [p("said")]),
    );
    const h = formatState(at(doc, 2));
    expect([h.level, h.canStyle, h.list, h.quote]).toEqual([2, true, null, false]);
    const start = doc.child(0).nodeSize;
    expect(formatState(at(doc, start + 2)).marks.strong).toBe(false);
    expect(formatState(at(doc, start + 9)).marks.strong).toBe(true);
    expect(formatState(at(doc, start + 2, start + 9)).marks.strong).toBe(true);
    const inList = formatState(at(doc, start + doc.child(1).nodeSize + 4));
    expect([inList.level, inList.canStyle, inList.list]).toEqual([0, false, "ordered_list"]);
    const inQuote = formatState(at(doc, doc.content.size - 3));
    expect([inQuote.quote, inQuote.canStyle]).toEqual([true, false]);
  });
});

describe("the Format row's buttons", () => {
  it("bold, italic, code, sub and superscript apply to the selection and come off again", () => {
    let s = at(docOf(p("H2O and x2")), 2, 3);
    s = run(s, toggleFormat("sub"));
    expect(json(s).content[0].content[1]).toEqual({ type: "text", text: "2", marks: [{ type: "sub" }] });
    expect(formatState(s).marks.sub).toBe(true);
    // Superscript replaces subscript: the schema keeps them apart.
    s = run(s, toggleFormat("sup"));
    expect(json(s).content[0].content[1].marks).toEqual([{ type: "sup" }]);
    s = run(s, toggleFormat("sup"));
    expect(json(s).content[0].content).toEqual([{ type: "text", text: "H2O and x2" }]);
    for (const name of ["strong", "em", "code"] as const) {
      const on = run(at(docOf(p("word")), 1, 5), toggleFormat(name));
      expect(json(on).content[0].content[0].marks).toEqual([{ type: name }]);
    }
  });

  it("with nothing selected, a mark is on for what is typed next", () => {
    const s = run(at(docOf(p("word")), 5), toggleFormat("strong"));
    expect(formatState(s).marks.strong).toBe(true);
    expect(json(s).content[0].content).toEqual([{ type: "text", text: "word" }]);
  });

  it("Text and Heading change the block and keep it the same cell", () => {
    const cell = { id: "01A", key: "a0", cellAttrs: '{"note":"kept"}' };
    let s = at(docOf(p("Loads", cell)), 3);
    s = run(s, setStyle(2));
    expect(s.doc.child(0).type).toBe(heading);
    expect(s.doc.child(0).attrs).toMatchObject({ ...cell, level: 2 });
    s = run(s, setStyle(3));
    expect(s.doc.child(0).attrs).toMatchObject({ ...cell, level: 3 });
    expect(setStyle(3)(s)).toBe(false); // already that style
    s = run(s, setStyle(0));
    expect(s.doc.child(0).type).toBe(paragraph);
    expect(s.doc.child(0).attrs).toMatchObject(cell);
    expect(s.doc.textContent).toBe("Loads");
    // Not inside a list: a list item holds paragraphs.
    const list = docOf(bullet_list.create(null, [list_item.create(null, [p("one")])]));
    expect(setStyle(1)(at(list, 4))).toBe(false);
  });

  it("a list button wraps the paragraph, switches the kind of list, and takes the item out", () => {
    let s = at(docOf(p("first")), 3);
    s = run(s, toggleList("bullet_list"));
    expect(s.doc.child(0).type).toBe(bullet_list);
    expect(formatState(s).list).toBe("bullet_list");
    const cell = s.doc.child(0).attrs;
    s = run(s, toggleList("ordered_list"));
    expect(s.doc.child(0).type).toBe(ordered_list);
    expect(s.doc.child(0).attrs).toMatchObject({ id: cell.id, key: cell.key });
    s = run(s, toggleList("ordered_list"));
    expect(s.doc.child(0).type).toBe(paragraph);
    expect(s.doc.textContent).toBe("first");
  });

  it("the quote button wraps the paragraph and takes it out again", () => {
    let s = run(at(docOf(p("said")), 2), toggleQuote);
    expect(s.doc.child(0).type).toBe(blockquote);
    expect(formatState(s).quote).toBe(true);
    s = run(s, toggleQuote);
    expect(s.doc.child(0).type).toBe(paragraph);
  });

  it("the rule button puts a rule after the block and a paragraph to go on in", () => {
    const s = run(at(docOf(p("above"), p("below")), 3), insertRule);
    expect(json(s).content.map((n: { type: string }) => n.type)).toEqual(["paragraph", "horizontal_rule", "paragraph", "paragraph"]);
    expect(s.selection.$from.parent).toBe(s.doc.child(2));
  });
});

describe("links", () => {
  it("reads what was typed as an address the editor follows, or refuses it", () => {
    expect(linkHref(" https://example.com/a ")).toBe("https://example.com/a");
    expect(linkHref("example.com/path")).toBe("https://example.com/path");
    expect(linkHref("www.nist.gov")).toBe("https://www.nist.gov");
    expect(linkHref("someone@example.com")).toBe("mailto:someone@example.com");
    expect(linkHref("mailto:someone@example.com")).toBe("mailto:someone@example.com");
    for (const bad of ["", "javascript:alert(1)", "file:///etc/passwd", "two words.com", "nodots", "/a/path.txt"]) {
      expect(linkHref(bad), bad).toBeNull();
    }
  });

  it("links the selection, shows it at the cursor, changes it whole and removes it", () => {
    let s = at(docOf(p("see the table here")), 9, 14);
    expect(setLink("javascript:alert(1)")(s)).toBe(false);
    s = run(s, setLink("https://a.example"));
    expect(json(s).content[0].content[1]).toEqual({ type: "text", text: "table", marks: [{ type: "link", attrs: { href: "https://a.example" } }] });
    // The cursor inside the link, nothing selected: the whole link is the target.
    s = at(s.doc, 11);
    expect(formatState(s).link).toBe("https://a.example");
    expect(linkTarget(s)).toEqual({ from: 9, to: 14, href: "https://a.example" });
    s = run(s, setLink("https://b.example"));
    expect(json(s).content[0].content[1].marks).toEqual([{ type: "link", attrs: { href: "https://b.example" } }]);
    s = run(at(s.doc, 11), setLink(null));
    expect(json(s).content[0].content).toEqual([{ type: "text", text: "see the table here" }]);
    expect(formatState(at(s.doc, 11)).link).toBeNull();
  });

  it("with nothing selected and no link there, the address becomes the link's text", () => {
    const s = run(at(docOf(p("see ")), 5), setLink("https://a.example"));
    expect(json(s).content[0].content).toEqual([
      { type: "text", text: "see " },
      { type: "text", text: "https://a.example", marks: [{ type: "link", attrs: { href: "https://a.example" } }] },
    ]);
    expect(setLink(null)(at(docOf(p("plain")), 3))).toBe(false);
  });
});
