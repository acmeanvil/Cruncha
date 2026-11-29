// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// The image block (ADR-0031) in a simulated DOM: its frame and rendition, toolbar edits as
// attribute changes that save and undo like any edit, and copy and paste as a cell.
import { expect, test, vi } from "vitest";
import { EditorState, NodeSelection, TextSelection } from "prosemirror-state";
import { EditorView } from "prosemirror-view";
import { editorView } from "../../test/views";
import { undo } from "prosemirror-history";
import type { Cell } from "../api";

(globalThis as unknown as { ClipboardEvent: unknown }).ClipboardEvent ??= class extends Event {
  clipboardData = null;
};

vi.mock("../api", async (orig) => {
  const real = await orig<typeof import("../api")>();
  return { ...real, api: { commit: vi.fn(), previewCalc: async (s: string) => ({ tex: s, error: null }) } };
});

const { docFromCells, nodeToContent } = await import("./cells");
const { editorPlugins } = await import("./plugins");
const { adaptPasted, plainText, stampOrigin } = await import("./clipboard");
const { ImageView } = await import("./imageView");

const H = "9f2c0123456789abcdef0123456789abcdef0123456789abcdef0123456789ab";
const imageSource = (extra = {}) =>
  JSON.stringify({ type: "image", attrs: { asset: H, mime: "image/png", px: [400, 200], caption: "Von Mises stress", ...extra } });
const cell = (id: string, key: string, source: string): Cell => ({
  id, kind: "prose", order_key: key, parent_id: null, source, attrs: {}, defines: [], reads: [],
  provenance: { state: "human" }, modified_by: "user:x", modified_at_us: 1,
});
const para = (text: string) => JSON.stringify({ type: "paragraph", content: [{ type: "text", text }] });

const host = {
  docId: () => "DOC_A",
  editable: () => true,
  paper: () => "us-letter",
  dpi: () => 200,
  info: async () => ({ bytes: 2048, orient: 0, flip: false, source: "/Users/me/FEA/stress.png" }),
  bytes: (n: number) => `${n} B`,
  copy: vi.fn(),
  replace: vi.fn(),
  reload: vi.fn(async () => "The file hasn't changed."),
  crop: vi.fn(),
  reduce: vi.fn(),
  annotate: vi.fn(),
  adjust: vi.fn(),
  save: vi.fn(),
};

function mount(cells: Cell[], origin = "document:DOC_A@v3") {
  const el = document.createElement("div");
  document.body.append(el);
  const state = EditorState.create({ doc: docFromCells(cells), plugins: editorPlugins(() => {}) });
  return editorView(el, {
    state,
    nodeViews: { image: (n, v, getPos) => new ImageView(n, v, getPos, host) },
    transformCopied: (slice) => stampOrigin(slice, origin),
    transformPasted: (slice, v) => adaptPasted(slice, v),
    clipboardTextSerializer: (slice) => plainText(slice),
  });
}

const figure = (v: EditorView) => v.dom.querySelector("figure.image-block") as HTMLElement;
const attrs = (v: EditorView, i = 0) => v.state.doc.child(i).attrs;
const tool = (v: EditorView, label: string) => figure(v).querySelector(`.image-tools button[aria-label="${label}"]`) as HTMLButtonElement;

test("the frame has the image's shape and asks for a rendition of the shown image", () => {
  const v = mount([cell("I", "a0", imageSource({ orient: 1, crop: [0, 0, 150, 300], width: 0.5 }))]);
  const f = figure(v);
  const frame = f.querySelector(".image-frame") as HTMLElement;
  expect(frame.style.width).toBe("50%");
  expect(frame.style.aspectRatio).toBe("150 / 300");
  const src = (f.querySelector("img") as HTMLImageElement).src;
  // jsdom: no Windows user agent, no layout (a 640 px fallback, capped at the cropped width).
  expect(src).toBe(`cruncha-image://localhost/DOC_A/${H}?o=1&f=0&c=0,0,150,300&w=256`);
  expect((f.querySelector(".image-caption") as HTMLInputElement).value).toBe("Von Mises stress");
});

test("toolbar edits and the caption are attribute changes that undo", () => {
  const v = mount([cell("I", "a0", imageSource())]);
  v.dispatch(v.state.tr.setSelection(NodeSelection.create(v.state.doc, 0)));
  tool(v, "Rotate right").click();
  expect(attrs(v).orient).toBe(1);
  tool(v, "Flip").click();
  expect(attrs(v).flip).toBe(true);
  const caption = figure(v).querySelector(".image-caption") as HTMLInputElement;
  caption.value = "Displacement, mm";
  caption.dispatchEvent(new Event("change"));
  expect(attrs(v).caption).toBe("Displacement, mm");
  // The stored cell is the image with its new attributes.
  const stored = JSON.parse(nodeToContent(v.state.doc.child(0)).source);
  expect(stored.attrs).toMatchObject({ asset: H, orient: 1, flip: true, caption: "Displacement, mm" });
  for (let i = 0; i < 3; i++) undo(v.state, v.dispatch);
  expect([attrs(v).orient, attrs(v).flip, attrs(v).caption]).toEqual([0, false, "Von Mises stress"]);
  tool(v, "Copy the image as shown to the clipboard").click();
  expect(host.copy).toHaveBeenCalledWith(expect.objectContaining({ asset: H }));
  tool(v, "Crop and rotate").click();
  expect(host.crop).toHaveBeenCalledWith(0);
});

test("Reload from file names the file this computer knows, and says when it hasn't changed", async () => {
  const v = mount([cell("I", "a0", imageSource())]);
  v.dispatch(v.state.tr.setSelection(NodeSelection.create(v.state.doc, 0)));
  await new Promise((r) => setTimeout(r, 0));
  const reload = tool(v, "Reload from file");
  expect(reload.disabled).toBe(false);
  expect(reload.title).toBe("Reload from file: /Users/me/FEA/stress.png");
  reload.click();
  await new Promise((r) => setTimeout(r, 0));
  expect(host.reload).toHaveBeenCalledWith(0);
  expect((figure(v).querySelector(".image-info") as HTMLElement).textContent).toBe("The file hasn't changed.");
});

test("Reset edits goes back to the stored image's own orientation, uncropped, in one undo", async () => {
  const v = mount([cell("I", "a0", imageSource({ orient: 3, flip: true, crop: [0, 0, 100, 100], width: 0.5 }))]);
  v.dispatch(v.state.tr.setSelection(NodeSelection.create(v.state.doc, 0)));
  await new Promise((r) => setTimeout(r, 0));
  expect(tool(v, "Reset edits: undo the crop, turns, mirror, straightening and adjustments").disabled).toBe(false);
  tool(v, "Reset edits: undo the crop, turns, mirror, straightening and adjustments").click();
  await new Promise((r) => setTimeout(r, 0));
  expect([attrs(v).orient, attrs(v).flip, attrs(v).crop, attrs(v).width]).toEqual([0, false, null, 0.5]);
  await new Promise((r) => setTimeout(r, 0));
  expect(tool(v, "Reset edits: undo the crop, turns, mirror, straightening and adjustments").disabled).toBe(true);
  undo(v.state, v.dispatch);
  expect([attrs(v).orient, attrs(v).flip, attrs(v).crop]).toEqual([3, true, [0, 0, 100, 100]]);
});

test("an image cell copies and pastes as a new cell with its attributes and origin", () => {
  const a = mount([cell("P", "a0", para("before")), cell("I", "a1", imageSource({ width: 0.75 }))]);
  const b = mount([cell("Q", "b0", para("target"))], "document:DOC_B@v1");
  const from = a.state.doc.child(0).nodeSize;
  const { dom } = a.serializeForClipboard(TextSelection.create(a.state.doc, from, a.state.doc.content.size).content());
  b.dispatch(b.state.tr.setSelection(TextSelection.create(b.state.doc, b.state.doc.content.size - 1)));
  b.pasteHTML(dom.innerHTML);
  const got: ReturnType<typeof nodeToContent>[] = [];
  b.state.doc.forEach((n) => got.push(nodeToContent(n)));
  const img = got.find((c) => c.source.includes('"type":"image"'))!;
  expect(img).toBeTruthy();
  expect(img.id).not.toBe("I");
  expect(JSON.parse(img.source).attrs).toMatchObject({ asset: H, width: 0.75, caption: "Von Mises stress" });
});

test("annotations are drawn over the frame and move with a turn, in the same undo step", () => {
  const overlay = [{ id: "a", type: "arrow", x1: 0.1, y1: 0.2, x2: 0.5, y2: 0.5, color: "#d62728", width: 0.004, text: "", size: 0.032 }];
  const v = mount([cell("I", "a0", imageSource({ overlay }))]);
  const svg = () => figure(v).querySelector(".image-overlay svg") as SVGElement;
  expect(svg().getAttribute("viewBox")).toBe("0 0 400 200");
  expect(svg().querySelector("polygon")).toBeTruthy();
  v.dispatch(v.state.tr.setSelection(NodeSelection.create(v.state.doc, 0)));
  tool(v, "Rotate right").click();
  // Turned clockwise: (0.1, 0.2) of a 400 × 200 frame is now (0.8, 0.1) of a 200 × 400 one.
  expect(attrs(v).overlay[0]).toMatchObject({ x1: 0.8, y1: 0.1 });
  expect(svg().getAttribute("viewBox")).toBe("0 0 200 400");
  undo(v.state, v.dispatch);
  expect([attrs(v).orient, attrs(v).overlay[0].x1]).toEqual([0, 0.1]);
  tool(v, "Annotate: arrows, boxes and labels drawn over the image").click();
  expect(host.annotate).toHaveBeenCalledWith(0);
});
