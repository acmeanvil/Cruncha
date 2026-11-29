// SPDX-License-Identifier: GPL-3.0-or-later
// The image block (ADR-0031 §4, §5): a rendition sized to the frame (never the original),
// loaded lazily in a box whose shape is known before it loads; a caption; when selected, a
// toolbar, an info strip and alt text; a handle on the right edge that sets the printed width.
// Every edit is an attribute change through the editor, so it saves and undoes like any other.
import type { Node } from "prosemirror-model";
import { NodeSelection } from "prosemirror-state";
import type { EditorView, NodeView } from "prosemirror-view";
import { imageUrl, type ImageFacts } from "../api";
import { keys } from "../keys";
import { DPI_CHOICES, describe, flip, hasEdits, resetEdits, rotate, shownSize, snapWidth, type ImageAttrs } from "./imageEdit";
import { overlaySvg, shapesOf, unknownShapes, withOverlay } from "./overlay";
import { canJoinNext, joinNext, leaveRow, placeOf } from "./imageRow";

/** What the view needs from the editor around it. */
export interface ImageHost {
  /** The document the image belongs to (renditions are served per document). */
  docId(): string | null;
  editable(): boolean;
  /** The report's paper, for the printed size in the info strip. */
  paper(): string;
  /** The document's print resolution for images that don't set their own. */
  dpi(): number;
  /** An asset's stored size and own orientation (cached by the host). */
  info(asset: string): Promise<ImageFacts | null>;
  /** "1.4 MB". */
  bytes(n: number): string;
  copy(a: ImageAttrs): void;
  replace(pos: number): void;
  /** Reload from file (ADR-0031 §8); resolves to a note to show ("hasn't changed"), if any. */
  reload(pos: number): Promise<string | null>;
  /** Open the crop and rotate dialog for the image at `pos`. */
  crop(pos: number): void;
  /** Open "Reduce stored size…" for the image at `pos`. */
  reduce(pos: number): void;
  /** Open the annotation editor for the image at `pos` (ADR-0031 §11). */
  annotate(pos: number): void;
  /** Open brightness and contrast for the image at `pos` (ADR-0031 item 12). */
  adjust(pos: number): void;
  /** Save now (⌘S in the caption or alt text: the editor's keymap never sees keys there). */
  save(): void;
}

const attrsOf = (n: Node) => n.attrs as unknown as ImageAttrs;

function button(label: string, title: string, onclick: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.textContent = label;
  b.title = title;
  b.setAttribute("aria-label", title);
  // Keep the editor's selection: a mousedown here would otherwise move it.
  b.addEventListener("mousedown", (e) => e.preventDefault());
  b.addEventListener("click", (e) => {
    e.preventDefault();
    onclick();
  });
  return b;
}

export class ImageView implements NodeView {
  dom: HTMLElement;
  private frame: HTMLElement;
  private img: HTMLImageElement;
  private missing: HTMLElement;
  /** The annotations, drawn over the rendition. */
  private overlay: HTMLElement;
  private overlayKey = "";
  private caption: HTMLInputElement;
  private tools: HTMLElement;
  private resetButton: HTMLButtonElement;
  private reloadButton: HTMLButtonElement;
  private joinButton: HTMLButtonElement;
  private leaveButton: HTMLButtonElement;
  private note: string | null = null;
  private noteTimer: ReturnType<typeof setTimeout> | undefined;
  private dpiSelect: HTMLSelectElement;
  private info: HTMLElement;
  private alt: HTMLInputElement;
  private handle: HTMLElement;
  private observer: ResizeObserver | null = null;
  /** The widest rendition requested so far: a narrower frame keeps it rather than reloading. */
  private requested = 0;
  private srcKey = "";

  constructor(
    private node: Node,
    private view: EditorView,
    private getPos: () => number | undefined,
    private host: ImageHost,
  ) {
    this.dom = document.createElement("figure");
    this.dom.className = "image-block";
    this.dom.contentEditable = "false";
    (this.dom as HTMLElement & { imageView?: ImageView }).imageView = this;

    this.frame = document.createElement("div");
    this.frame.className = "image-frame";
    this.img = document.createElement("img");
    this.img.loading = "lazy";
    this.img.decoding = "async";
    this.img.draggable = false;
    this.img.addEventListener("error", () => this.dom.classList.add("is-missing"));
    this.img.addEventListener("load", () => this.dom.classList.remove("is-missing"));
    this.missing = document.createElement("div");
    this.missing.className = "image-missing";
    this.missing.textContent = "Image not in this document";
    this.handle = document.createElement("div");
    this.handle.className = "image-resize";
    this.handle.title = keys("Drag to set the printed width (⌥ to drag freely)");
    this.handle.addEventListener("pointerdown", (e) => this.startResize(e));
    this.overlay = document.createElement("div");
    this.overlay.className = "image-overlay";
    this.frame.append(this.img, this.overlay, this.missing, this.handle);

    this.tools = document.createElement("div");
    this.tools.className = "image-tools";
    const at = (f: (pos: number) => void) => () => {
      const pos = this.getPos();
      if (pos != null && this.host.editable()) f(pos);
    };
    this.resetButton = button("Reset", "Reset edits: undo the crop, turns, mirror, straightening and adjustments", () => void this.reset());
    this.reloadButton = button("Reload", "Reload from file", at((p) => void this.reload(p)));
    // Image rows (ADR-0031 item 11): beside the next image, or out of the row.
    this.joinButton = button("Side by side", "Side by side with the image below (a row of up to three)", at((p) => {
      const tr = joinNext(this.view.state, p);
      if (tr) this.view.dispatch(tr);
    }));
    this.leaveButton = button("Out of row", "Take this image out of its row", at((p) => {
      const tr = leaveRow(this.view.state, p);
      if (tr) this.view.dispatch(tr);
    }));
    this.dpiSelect = document.createElement("select");
    this.dpiSelect.title = "Print resolution: the report draws the image at this many dots per inch (never more than it has)";
    this.dpiSelect.setAttribute("aria-label", "Print resolution");
    this.dpiSelect.addEventListener("change", () => {
      const v = this.dpiSelect.value;
      this.edit(() => ({ dpi: v === "" ? null : Number(v) }));
    });
    this.tools.append(
      button("Crop…", "Crop and rotate", at((p) => this.host.crop(p))),
      button("Annotate…", "Annotate: arrows, boxes and labels drawn over the image", at((p) => this.host.annotate(p))),
      button("Adjust…", "Brightness and contrast", at((p) => this.host.adjust(p))),
      button("⟲", "Rotate left", () => this.edit((a) => rotate(a, -1))),
      button("⟳", "Rotate right", () => this.edit((a) => rotate(a, 1))),
      button("⇋", "Flip", () => this.edit(flip)),
      this.resetButton,
      button("Reduce size…", "Reduce stored size: store the image as shown, smaller", at((p) => this.host.reduce(p))),
      button("Copy image", "Copy the image as shown to the clipboard", () => this.host.copy(attrsOf(this.node))),
      button("Replace…", "Replace with another file, keeping the caption and size", at((p) => this.host.replace(p))),
      this.reloadButton,
      this.joinButton,
      this.leaveButton,
      this.dpiSelect,
    );

    this.info = document.createElement("div");
    this.info.className = "image-info";
    this.alt = document.createElement("input");
    this.alt.className = "image-alt";
    this.alt.placeholder = "Alt text (what the image shows, for screen readers)";
    this.alt.addEventListener("change", () => this.setAttr("alt", this.alt.value));
    this.alt.addEventListener("keydown", (e) => this.saveKey(e));

    this.caption = document.createElement("input");
    this.caption.className = "image-caption";
    this.caption.placeholder = "Caption";
    this.caption.addEventListener("change", () => this.setAttr("caption", this.caption.value));
    this.caption.addEventListener("keydown", (e) => {
      if (this.saveKey(e)) return;
      if (e.key === "Enter" || e.key === "Escape") {
        e.preventDefault();
        if (e.key === "Escape") this.caption.value = attrsOf(this.node).caption;
        this.caption.blur();
        this.view.focus();
      }
    });

    const caption = document.createElement("figcaption");
    caption.append(this.caption);
    this.dom.append(this.frame, caption, this.tools, this.info, this.alt);

    if (typeof ResizeObserver !== "undefined") {
      this.observer = new ResizeObserver(() => this.load());
      this.observer.observe(this.frame);
    }
    this.render();
  }

  /** Lay out from the attributes: the frame's width and shape, the texts, the rendition. */
  private render() {
    const a = attrsOf(this.node);
    const [w, h] = shownSize(a);
    this.frame.style.width = `${a.width * 100}%`;
    // In a row the figure takes its share of the row (CSS reads --w) and the frame fills it.
    this.dom.style.setProperty("--w", `${a.width * 100}%`);
    this.rowButtons();
    this.frame.style.aspectRatio = w > 0 && h > 0 ? `${w} / ${h}` : "4 / 3";
    this.img.alt = a.alt || a.caption || "image";
    if (document.activeElement !== this.caption) this.caption.value = a.caption;
    if (document.activeElement !== this.alt) this.alt.value = a.alt;
    const editable = this.host.editable();
    this.caption.readOnly = !editable;
    this.alt.readOnly = !editable;
    this.dom.classList.toggle("readonly", !editable);
    this.dom.classList.toggle("no-caption", !a.caption);
    const choices = [["", `Print: document (${this.host.dpi()} dpi)`], ...DPI_CHOICES.map((d) => [String(d), `Print: ${d} dpi`])];
    this.dpiSelect.replaceChildren(...choices.map(([v, label]) => new Option(label, v)));
    this.dpiSelect.value = a.dpi == null ? "" : String(a.dpi);
    this.dpiSelect.disabled = !editable;
    // Annotations: the same SVG the report prints, over the frame (its own escaped markup).
    const shapes = shapesOf((this.node.attrs as { overlay?: unknown }).overlay);
    const key = JSON.stringify([shapes, w, h]);
    if (key !== this.overlayKey) {
      this.overlayKey = key;
      this.overlay.innerHTML = overlaySvg(shapes, w, h);
    }
    this.load();
    void this.describe();
  }

  private async describe() {
    const a = attrsOf(this.node);
    const facts = a.asset ? await this.host.info(a.asset) : null;
    if (attrsOf(this.node) !== a) return; // edited meanwhile: that render describes it
    const d = describe(a, this.host.paper(), facts?.bytes ?? null, this.host.bytes, this.host.dpi());
    const shapes = shapesOf((this.node.attrs as { overlay?: unknown }).overlay);
    const odd = unknownShapes(shapes);
    const notes = shapes.length ? ` · ${shapes.length} annotation${shapes.length === 1 ? "" : "s"}${odd ? ` (${odd} need a newer Cruncha)` : ""}` : "";
    this.info.textContent = this.note ?? d.text + notes + (d.soft ? " — may print soft" : "");
    this.info.classList.toggle("soft", !this.note && d.soft);
    this.resetButton.disabled = !hasEdits(a, facts);
    // The path is this computer's own (never in the document), shown only here.
    this.reloadButton.disabled = !facts?.source || !this.host.editable();
    this.reloadButton.title = facts?.source
      ? `Reload from file: ${facts.source}`
      : "Reload from file: this computer doesn't know the file (the image was pasted, reduced, or imported elsewhere)";
  }

  /** Reload from file; a note ("hasn't changed") shows in the info strip for a few seconds. */
  private async reload(pos: number) {
    this.reloadButton.disabled = true;
    const note = await this.host.reload(pos);
    this.reloadButton.disabled = false;
    if (!note) return;
    clearTimeout(this.noteTimer);
    this.note = note;
    void this.describe();
    this.noteTimer = setTimeout(() => {
      this.note = null;
      void this.describe();
    }, 4000);
  }

  /** Reset edits: back to the stored image's own orientation, uncropped. */
  private async reset() {
    const a = attrsOf(this.node);
    const facts = a.asset ? await this.host.info(a.asset) : null;
    const natural = facts ?? { orient: 0, flip: false };
    if (hasEdits(attrsOf(this.node), natural)) this.edit(() => resetEdits(natural));
  }

  /** Request the rendition for the frame's width (device pixels), when it needs a bigger one
   *  or the edit changed. */
  private load() {
    const doc = this.host.docId();
    const a = attrsOf(this.node);
    if (!doc || !a.asset) {
      this.dom.classList.add("is-missing");
      return;
    }
    const key = JSON.stringify([doc, a.asset, a.orient, a.flip, a.crop, a.angle ?? 0, a.adjust ?? null]);
    const css = this.frame.clientWidth || this.dom.clientWidth || 640;
    // An SVG is drawn at whatever width is asked; a raster never beyond its own pixels.
    const own = a.mime === "image/svg+xml" ? Infinity : shownSize(a)[0] || Infinity;
    const want = Math.min(css * (window.devicePixelRatio || 1), own);
    const changed = key !== this.srcKey;
    if (!changed && want <= this.requested) return;
    this.srcKey = key;
    this.requested = changed ? want : Math.max(want, this.requested);
    this.img.src = imageUrl(doc, a.asset, { orient: a.orient, flip: a.flip, crop: a.crop, angle: a.angle, adjust: a.adjust }, want);
  }

  private edit(change: (a: ImageAttrs) => Partial<ImageAttrs>) {
    if (!this.host.editable()) return;
    const pos = this.getPos();
    if (pos == null) return;
    // Turning, mirroring or cropping moves the annotations with the picture.
    const a = attrsOf(this.node);
    const next = { ...this.node.attrs, ...withOverlay(a, change(a)) };
    const tr = this.view.state.tr.setNodeMarkup(pos, undefined, next);
    tr.setSelection(NodeSelection.create(tr.doc, pos));
    this.view.dispatch(tr);
  }

  /** Put a caption or alt text being typed into the document (they are set on `change`, i.e.
   *  on Enter or blur): a save made from elsewhere (⌘S, closing, quitting) carries it
   *  (ADR-0032 UI-4). */
  commitPending() {
    for (const [el, name] of [[this.caption, "caption"], [this.alt, "alt"]] as const) {
      if (document.activeElement === el && !el.readOnly) this.setAttr(name, el.value);
    }
  }

  /** ⌘S (Ctrl+S) in the caption or alt text saves what is typed; the field stays open, as in
   *  a calc's editor. */
  private saveKey(e: KeyboardEvent): boolean {
    if (e.key.toLowerCase() !== "s" || !(e.metaKey || e.ctrlKey) || e.shiftKey || e.altKey) return false;
    e.preventDefault();
    this.host.save();
    return true;
  }

  private setAttr(name: "caption" | "alt", value: string) {
    if (attrsOf(this.node)[name] === value) return;
    this.edit(() => ({ [name]: value }));
  }

  private startResize(e: PointerEvent) {
    if (!this.host.editable() || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const pos = this.getPos();
    const row = pos != null ? placeOf(this.view.state, pos) : null;
    const column = this.dom.getBoundingClientRect();
    const centre = column.left + column.width / 2;
    // In a row: a share of the row, measured from the image's left edge, leaving the others theirs.
    const rowBox = row ? this.dom.parentElement!.getBoundingClientRect() : null;
    const others = row ? row.row.content.content.reduce((t, n, i) => (i === row.index ? t : t + (n.attrs.width as number)), 0) : 0;
    this.handle.setPointerCapture(e.pointerId);
    let width = attrsOf(this.node).width;
    const move = (m: PointerEvent) => {
      if (rowBox) {
        width = Math.round(Math.min(1 - others, Math.max(0.1, (m.clientX - column.left) / rowBox.width)) * 100) / 100;
        this.dom.style.setProperty("--w", `${width * 100}%`);
      } else {
        // The image is centred: twice the distance from the centre is its width.
        width = snapWidth((2 * Math.abs(m.clientX - centre)) / column.width, m.altKey);
        this.frame.style.width = `${width * 100}%`;
      }
      this.dom.dataset.width = `${Math.round(width * 100)} %`;
    };
    const up = () => {
      this.handle.removeEventListener("pointermove", move);
      this.handle.removeEventListener("pointerup", up);
      this.handle.removeEventListener("pointercancel", up);
      delete this.dom.dataset.width;
      if (width !== attrsOf(this.node).width) this.edit(() => ({ width }));
      else this.render();
    };
    this.handle.addEventListener("pointermove", move);
    this.handle.addEventListener("pointerup", up);
    this.handle.addEventListener("pointercancel", up);
  }

  update(node: Node) {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.render();
    return true;
  }

  /** Which row action applies here (the neighbours may have changed since the last render). */
  private rowButtons() {
    const pos = this.getPos();
    const inRow = pos != null && !!placeOf(this.view.state, pos);
    this.leaveButton.hidden = !inRow;
    this.joinButton.hidden = inRow || pos == null || !canJoinNext(this.view.state, pos);
  }

  selectNode() {
    this.rowButtons();
    this.dom.classList.add("ProseMirror-selectednode");
  }

  deselectNode() {
    this.dom.classList.remove("ProseMirror-selectednode");
  }

  /** The caption, alt text, toolbar and handle handle their own events. */
  stopEvent(e: Event) {
    const t = e.target as HTMLElement | null;
    return !!t && (t === this.caption || t === this.alt || this.tools.contains(t) || t === this.handle);
  }

  ignoreMutation() {
    return true;
  }

  destroy() {
    this.observer?.disconnect();
    clearTimeout(this.noteTimer);
  }
}
