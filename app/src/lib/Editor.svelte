<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- The document editor: one ProseMirror block per cell (lib/editor/). Editable for the latest
     version; read-only for history. Saves through DocSync (commit on submit or idle). -->
<script lang="ts">
  import { isMac, keys } from "./keys";
  import FindBar from "./FindBar.svelte";
  import { canReplace, findKey, findMeta, findPlugin, matchesIn, placeAfter, replaceMatches, segments, type FindState, type Query, type Scope } from "./editor/find";
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { EditorState, NodeSelection, Plugin, TextSelection } from "prosemirror-state";
  import { Fragment, Slice, type Node as PMNode } from "prosemirror-model";
  import { Decoration, DecorationSet, EditorView } from "prosemirror-view";
  import type { RenamePlan } from "./api";
  import { findMatches, plainMatcher } from "./editor/find";
  import type { Cell, CellResult, CommitView, ImageFacts, ImageView as StoredImage, ImportOutcome, OutputView, TemplateCell, TemplateDetail } from "./api";
  import { CalcView } from "./editor/calcView";
  import { ImageView, type ImageHost } from "./editor/imageView";
  import { afterReduce, cropNeedsChoice, shownSize, swapImage, type ImageAttrs } from "./editor/imageEdit";
  import { withOverlay } from "./editor/overlay";
  import { figureSvg } from "./editor/figures";
  import { placeOf } from "./editor/imageRow";
  import AnnotateDialog from "./AnnotateDialog.svelte";
  import AdjustDialog from "./AdjustDialog.svelte";
  import CropDialog from "./CropDialog.svelte";
  import ReduceDialog from "./ReduceDialog.svelte";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import Modal from "./Modal.svelte";
  import { bytes } from "./format";
  import { CodeView } from "./editor/codeView";
  import { api } from "./api";
  import { cellToNode, docFromCells, nodeToContent, showsAsset, withDescription } from "./editor/cells";
  import { markdownPaste } from "./editor/paste";
  import { adaptPasted, pastedCells, plainText, stampOrigin, withSources } from "./editor/clipboard";
  import PasteClashDialog, { type Choice, type Clash } from "./PasteClashDialog.svelte";
  import type { SelectionBookmark } from "prosemirror-state";
  import {
    currentBlock,
    editorPlugins,
    insertBlock,
    insertBlocks,
    insertPageBreak,
    moveBlock,
    newCalc,
    newCode,
    newHeading,
    newImage,
    newParagraph,
  } from "./editor/plugins";
  import { outlineOf, type OutlineItem } from "./editor/outline";
  import { variablesOf, type Variable } from "./editor/variables";
  import { Results } from "./editor/results";
  import { schema } from "./editor/schema";
  import { formatState, insertRule, linkHref, linkTarget, setLink, setStyle, toggleFormat, toggleList, toggleQuote, type FormatState } from "./editor/format";
  import { DocSync, type SaveState } from "./editor/sync";
  import { logAction } from "./log";

  let {
    cells,
    results,
    editable,
    loadKey,
    oncommitted,
    onsavestate,
    onoutline,
    onvariables,
    onnotrunhere,
    onerror,
    onproposal,
    onfunctions,
    onunits,
    ontemplates,
    ontables,
    onconstants,
    onmaterials,
    origin = null,
    docId = null,
    version = null,
    stashKey = null,
  }: {
    cells: Cell[];
    results: Record<string, CellResult>;
    editable: boolean;
    /** Changing it reloads the editor from `cells` (another document or version). */
    loadKey: string;
    oncommitted: (v: CommitView) => void;
    onsavestate: (s: SaveState) => void;
    onoutline?: (items: OutlineItem[]) => void;
    onvariables?: (vars: Variable[]) => void;
    /** How many code cells show a stored result this installation didn't compute (ADR-0032
     *  AGENT-3: "not run on this computer"). */
    onnotrunhere?: (count: number) => void;
    onerror?: (message: string) => void;
    /** A proposal marker was clicked. */
    onproposal?: () => void;
    /** The toolbar's function reference button. */
    onfunctions?: () => void;
    /** The toolbar's units button. */
    onunits?: () => void;
    /** The toolbar's templates button. */
    ontemplates?: () => void;
    /** Open the Tables tab: standard parts' size tables (ADR-0027). */
    ontables?: () => void;
    /** Open the Constants tab (ADR-0043). */
    onconstants?: () => void;
    /** Open the Materials tab (ADR-0051). */
    onmaterials?: () => void;
    /** The shown document version (`document:<id>@v<n>`): copied cells carry it (ADR-0024). */
    origin?: string | null;
    /** The document shown: saves and runs go to it, whichever tab is active (ADR-0024). */
    docId?: string | null;
    /** The version `cells` are from (the latest): saves are based on it (ADR-0032 UI-1). Read,
     *  with `docId`, when `loadKey` changes; never when a save is sent. */
    version?: number | null;
    /** `<doc id>@<version>` for the latest version: a state kept with [`stash`] under this key
     *  is put back instead of rebuilding from `cells` (a tab's undo history and selection). */
    stashKey?: string | null;
  } = $props();

  // ---- Images (ADR-0031 §5, §7) ----

  /** The report's paper (Settings → Reports), for the printed size in an image's info strip. */
  let paper = "us-letter";
  const assetFacts = new Map<string, Promise<ImageFacts | null>>();
  function imageFacts(asset: string): Promise<ImageFacts | null> {
    let p = assetFacts.get(asset);
    if (!p) {
      p = api.imageInfo(asset, docId ?? undefined).catch(() => {
        assetFacts.delete(asset);
        return null;
      });
      assetFacts.set(asset, p);
    }
    return p;
  }
  /** The document's print resolution for images (Document settings → Report; the meta cell). */
  const docDpi = $derived(
    (cells.find((c) => c.kind === "meta")?.attrs as { report?: { options?: { imageDpi?: number } } } | undefined)?.report?.options?.imageDpi ?? 200,
  );
  const imageHost: ImageHost = {
    docId: () => docId,
    editable: () => editable,
    paper: () => paper,
    dpi: () => docDpi,
    info: imageFacts,
    crop: (pos) => void openImageDialog(pos, "crop"),
    reduce: (pos) => void openImageDialog(pos, "reduce"),
    annotate: (pos) => void openImageDialog(pos, "annotate"),
    adjust: (pos) => void openImageDialog(pos, "adjust"),
    save: () => void flush(),
    bytes,
    copy(a) {
      if (!docId) return;
      logAction("Copy image");
      api.copyImage(docId, a.asset, a.orient, a.flip, a.crop, Math.min(shownSize(a)[0], 4000), JSON.stringify(a.overlay ?? []), { angle: a.angle, adjust: a.adjust }).catch((e) => onerror?.(`Couldn't copy the image: ${e}`));
    },
    replace: (pos) => void replaceImage(pos),
    reload: (pos) => reloadImage(pos),
  };

  /** The crop or reduce dialog, for the image cell `id` (found again on apply, as the document
   *  may have changed under the dialog). */
  let imageDialog = $state<{ kind: "crop" | "reduce" | "annotate" | "adjust"; id: string; attrs: ImageAttrs; facts: ImageFacts | null } | null>(null);

  /** Where an image block is, so it can be found again after other edits: its cell's id, or for an
   *  image in a row (ADR-0031 item 11), the row's id and `#` and its index. */
  function imageRef(pos: number): string | null {
    if (!view) return null;
    const place = placeOf(view.state, pos);
    if (place) return place.row.attrs.id ? `${place.row.attrs.id}#${place.index}` : null;
    return (view.state.doc.nodeAt(pos)?.attrs.id as string | null) ?? null;
  }

  function imageAt(ref: string): { pos: number; node: PMNode } | null {
    if (!view) return null;
    const [id, index] = ref.split("#");
    let found: { pos: number; node: PMNode } | null = null;
    view.state.doc.forEach((node, pos) => {
      if (found || node.attrs.id !== id) return;
      if (index == null && node.type === schema.nodes.image) found = { pos, node };
      if (index != null && node.type === schema.nodes.image_row && Number(index) < node.childCount) {
        let at = pos + 1;
        for (let i = 0; i < Number(index); i++) at += node.child(i).nodeSize;
        found = { pos: at, node: node.child(Number(index)) };
      }
    });
    return found;
  }

  async function openImageDialog(pos: number, kind: "crop" | "reduce" | "annotate" | "adjust") {
    const node = view?.state.doc.nodeAt(pos);
    if (!node || node.type !== schema.nodes.image || !docId) return;
    const attrs = node.attrs as unknown as ImageAttrs;
    logAction({ crop: "Crop image…", annotate: "Annotate image…", adjust: "Adjust image…", reduce: "Reduce image…" }[kind]);
    const ref = imageRef(pos);
    if (!ref) return;
    imageDialog = { kind, id: ref, attrs, facts: await imageFacts(attrs.asset) };
  }

  /** One edit of the dialog's image (one undo), selecting it after. */
  function editImage(id: string, change: Partial<ImageAttrs>) {
    imageDialog = null;
    const at = imageAt(id);
    if (!at || !view) return;
    // A new crop or turn moves the annotations with the picture.
    const tr = view.state.tr.setNodeMarkup(at.pos, undefined, { ...at.node.attrs, ...withOverlay(at.node.attrs as ImageAttrs, change) });
    tr.setSelection(NodeSelection.create(tr.doc, at.pos));
    view.dispatch(tr);
    view.focus();
  }

  const IMAGE_FILE = /\.(png|jpe?g|webp|gif|bmp|tiff?|svg)$/i;
  const IMAGE_FILTERS = [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "svg"] }];

  type AskOutcome = Extract<ImportOutcome, { state: "ask" }>;
  /** Large imports waiting for "reduce?" (Settings → Images: Ask to reduce size). */
  let askImages = $state<{ items: AskOutcome[]; resolve: (reduce: boolean | null) => void } | null>(null);

  /** Import outcomes as stored images, in the order they were chosen: large ones asked about
   *  once (for all of them), refusals reported with their reasons. */
  async function settle(outcomes: ImportOutcome[]): Promise<StoredImage[]> {
    const failed = outcomes.filter((o) => o.state === "failed");
    if (failed.length) onerror?.(failed.map((f) => `${f.name || "Pasted image"}: ${f.reason}`).join("\n"));
    const asks = outcomes.filter((o): o is AskOutcome => o.state === "ask");
    const decided = new Map<string, StoredImage>();
    if (asks.length) {
      const reduce = await new Promise<boolean | null>((resolve) => (askImages = { items: asks, resolve }));
      askImages = null;
      if (reduce !== null) {
        const done = await api.decideImages(asks.map((a) => a.token), reduce);
        done.forEach((o, i) => o.state === "stored" && decided.set(asks[i].token, o.image));
      }
    }
    return outcomes.flatMap((o) => (o.state === "stored" ? [o.image] : o.state === "ask" && decided.has(o.token) ? [decided.get(o.token)!] : []));
  }

  async function insertImageFiles(paths: string[]) {
    if (!view || !editable || paths.length === 0) return;
    logAction(`Insert ${paths.length} image(s)`);
    const g = generation;
    try {
      const imgs = await settle(await api.importImageFiles(paths, undefined, docId ?? undefined));
      if (imgs.length) whenEditable(g, imgs.length > 1 ? "The images" : "The image", () => run(insertBlocks(imgs.map(newImage))));
    } catch (e) {
      onerror?.(`Couldn't insert the image: ${e}`);
    }
  }

  /** Insert → Image… (⌘⇧I): one or several files, after the current block. */
  async function chooseImages() {
    if (!editable) return;
    const picked = await openDialog({ multiple: true, filters: IMAGE_FILTERS, title: "Insert images" });
    const paths = picked == null ? [] : Array.isArray(picked) ? picked : [picked];
    if (paths.length === 0) return;
    cursorIntoView();
    await insertImageFiles(paths.map(String));
  }

  /** Pasted image files (a screenshot, "Copy image" in another program): their bytes go to the
   *  backend as they are. */
  async function pasteImages(files: File[]) {
    logAction(`Paste ${files.length} image(s)`);
    const g = generation;
    const doc = docId;
    try {
      const outcomes: ImportOutcome[] = [];
      for (const f of files) outcomes.push(...(await api.importImageBytes(new Uint8Array(await f.arrayBuffer()), f.name || "", undefined, doc ?? undefined)));
      const imgs = await settle(outcomes);
      if (imgs.length) whenEditable(g, imgs.length > 1 ? "The pasted images" : "The pasted image", () => run(insertBlocks(imgs.map(newImage))));
    } catch (e) {
      onerror?.(`Couldn't paste the image: ${e}`);
    }
  }

  /** "Keep the crop?" when a new file for an image block has another size. */
  let cropChoice = $state<{ from: [number, number]; to: [number, number]; resolve: (c: "scale" | "reset" | null) => void } | null>(null);

  /** Point the image cell `id` at a new file (Replace…, Reload from file) as one edit: the
   *  caption, width and print resolution stay, and the crop and turns while they still fit;
   *  a crop at another size is scaled or dropped, as the user chooses. */
  async function pointAt(id: string, img: StoredImage, action: string, g = generation) {
    const before = still(g) ? imageAt(id) : null;
    if (!before) return;
    const a = before.node.attrs as ImageAttrs;
    const natural = await imageFacts(a.asset);
    let crop: "scale" | "reset" = "reset";
    if (cropNeedsChoice(a, natural, img)) {
      const c = await new Promise<"scale" | "reset" | null>((resolve) => (cropChoice = { from: a.px, to: img.px, resolve }));
      cropChoice = null;
      if (c === null) return;
      crop = c;
    }
    const at = still(g) ? imageAt(id) : null; // found again: the document may have changed meanwhile
    if (!at || !view) return;
    logAction(action);
    const cur = at.node.attrs as ImageAttrs;
    view.dispatch(view.state.tr.setNodeMarkup(at.pos, undefined, { ...at.node.attrs, ...withOverlay(cur, swapImage(cur, natural, img, crop)) }));
  }

  /** Replace…: another file in the same block. */
  async function replaceImage(pos: number) {
    const id = imageRef(pos);
    const g = generation;
    const doc = docId;
    const picked = await openDialog({ multiple: false, filters: IMAGE_FILTERS, title: "Replace image" });
    if (!picked || !id || !still(g)) return;
    try {
      const [img] = await settle(await api.importImageFiles([String(picked)], undefined, doc ?? undefined));
      if (img) await pointAt(id, img, "Replace image", g);
    } catch (e) {
      onerror?.(`Couldn't replace the image: ${e}`);
    }
  }

  /** Reload from file (ADR-0031 §8): the file the image came from, read again (another FEA
   *  run). Resolves to a note when there's nothing to do. */
  async function reloadImage(pos: number): Promise<string | null> {
    const node = view?.state.doc.nodeAt(pos);
    const ref = imageRef(pos);
    if (!node || node.type !== schema.nodes.image || !ref) return null;
    logAction("Reload image…");
    const g = generation;
    try {
      const r = await api.reloadImage(node.attrs.asset, docId ?? undefined);
      if (r.state === "unchanged") return "The file hasn't changed: this is the image it holds.";
      await pointAt(ref, r.image, "Reload image", g);
      return null;
    } catch (e) {
      onerror?.(`Couldn't reload the image: ${e}`);
      return null;
    }
  }

  /** Files dropped on the window (Tauri delivers them to the webview, with their paths). Only
   *  the shown editor takes them, at the block under the drop. */
  function onDrop(paths: string[], x: number, y: number) {
    if (!view || !editable) return;
    const images = paths.filter((p) => IMAGE_FILE.test(p));
    if (images.length === 0 || host.offsetParent === null) return;
    const r = host.getBoundingClientRect();
    if (x < r.left - 120 || x > r.right + 120 || y < r.top || y > r.bottom + 400) return;
    const at = view.posAtCoords({ left: Math.min(Math.max(x, r.left + 1), r.right - 1), top: y });
    if (at) {
      const r0 = view.state.doc.resolve(at.pos);
      const start = r0.depth > 0 ? r0.before(1) : Math.min(at.pos, view.state.doc.content.size);
      const node = view.state.doc.nodeAt(start);
      if (node) {
        const sel = node.isTextblock ? TextSelection.create(view.state.doc, start + node.nodeSize - 1) : NodeSelection.create(view.state.doc, start);
        view.dispatch(view.state.tr.setSelection(sel));
      }
    }
    void insertImageFiles(images);
  }

  /** A paste waiting on the clash dialog (ADR-0024 §1). */
  let clash = $state<{ clashes: Clash[]; slice: Slice; cells: { kind: string; source: string }[]; at: SelectionBookmark; error: string | null; g: number } | null>(null);

  function insertPaste(slice: Slice, at: SelectionBookmark, g: number) {
    if (!view || !still(g)) return;
    const tr = view.state.tr.setSelection(at.resolve(view.state.doc)).replaceSelection(slice);
    view.dispatch(tr.scrollIntoView());
    view.focus();
  }

  async function finishPaste(choices: Choice[]) {
    if (!clash) return;
    const c = clash;
    const names: Record<string, string> = {};
    for (const ch of choices) if (ch.rename && ch.rename !== ch.name) names[ch.name] = ch.rename;
    const kept = new Set(choices.filter((ch) => ch.rename == null).map((ch) => ch.name));
    // A cell is left out when every name of it that clashes keeps the document's value (the
    // dialog allows that only for cells that define nothing else).
    const dropped = new Set(
      c.cells.map((_, i) => i).filter((i) => {
        const its = c.clashes.filter((x) => x.cells.includes(i));
        return its.length > 0 && its.every((x) => kept.has(x.name));
      }),
    );
    try {
      const renamed = Object.keys(names).length ? await api.renameCells(c.cells, names, docId ?? undefined) : c.cells.map((x) => x.source);
      clash = null;
      insertPaste(withSources(c.slice, renamed.map((src, i) => (dropped.has(i) ? null : src))), c.at, c.g);
    } catch (e) {
      clash = { ...c, error: String(e) };
    }
  }

  /** A template waiting on the clash dialog (ADR-0014 §3). */
  let templateClash = $state<{ t: TemplateDetail; clashes: Clash[]; error: string | null; g: number } | null>(null);

  const CODE = new Set(["calc", "python", "rust"]);

  /**
   * Insert a template (ADR-0014 §3) after the current block: its names are checked against
   * the document's first, and any that clash are renamed or (inputs only) bound to the
   * document's own value. The cells commit as one version, "Insert template <title> <version>",
   * each Imported from `template:<id>@<version>` (`#<row>` for a table template's row, ADR-0027).
   * Code cells arrive not run.
   */
  export async function insertTemplate(t: TemplateDetail, suffix?: string) {
    if (!view || !editable) return;
    const g = generation;
    // One addition to every name the template defines (`S_y` → `S_(y,bolt1)`), before the check.
    if (suffix?.trim()) {
      try {
        t = await withSuffix(t, suffix);
      } catch (e) {
        onerror?.(`Couldn't add “${suffix}” to the template's names: ${e}`);
        return;
      }
    }
    const code = t.cells.filter((c) => CODE.has(c.kind)).map((c) => ({ kind: c.kind, source: c.source }));
    let clashes: Clash[] = [];
    try {
      clashes = code.length ? await api.pasteClashes(code, docId ?? undefined) : [];
    } catch (e) {
      onerror?.(`Couldn't check the template's names: ${e}`);
      return;
    }
    if (!still(g)) return;
    if (clashes.length === 0) await placeTemplate(t, t.cells, g);
    else templateClash = { t, clashes, error: null, g };
  }

  /** The template with `suffix` added to every name its cells define. */
  async function withSuffix(t: TemplateDetail, suffix: string): Promise<TemplateDetail> {
    const code = t.cells.filter((c) => CODE.has(c.kind)).map((c) => ({ kind: c.kind, source: c.source }));
    const names = await api.suffixNames(code, suffix, docId ?? undefined);
    const renamed = await api.renameCells(code, names, docId ?? undefined);
    let k = 0;
    return { ...t, renames: { ...(t.renames ?? {}), ...names }, cells: t.cells.map((c) => (CODE.has(c.kind) ? { ...c, source: renamed[k++] } : c)) };
  }

  async function finishTemplate(choices: Choice[]) {
    if (!templateClash) return;
    const pending = templateClash;
    const { t, clashes } = pending;
    const names: Record<string, string> = {};
    for (const ch of choices) if (ch.rename && ch.rename !== ch.name) names[ch.name] = ch.rename;
    const kept = new Set(choices.filter((ch) => ch.rename == null).map((ch) => ch.name));
    const code = t.cells.filter((c) => CODE.has(c.kind));
    try {
      const renamed = Object.keys(names).length
        ? await api.renameCells(code.map((c) => ({ kind: c.kind, source: c.source })), names, docId ?? undefined)
        : code.map((c) => c.source);
      // An input that uses the document's value leaves its definition out.
      const out: TemplateCell[] = [];
      let k = 0;
      for (const c of t.cells) {
        if (!CODE.has(c.kind)) {
          out.push(c);
          continue;
        }
        const i = k++;
        const its = clashes.filter((x) => x.cells.includes(i));
        if (its.length > 0 && its.every((x) => kept.has(x.name))) continue;
        out.push({ ...c, source: renamed[i] });
      }
      templateClash = null;
      // A clash's rename follows a suffix's: the figure's labels go to the final names.
      const renames: Record<string, string> = {};
      for (const [from, to] of Object.entries(t.renames ?? {})) renames[from] = names[to] ?? to;
      for (const [from, to] of Object.entries(names)) if (!Object.values(t.renames ?? {}).includes(from)) renames[from] = to;
      await placeTemplate({ ...t, renames }, out, pending.g);
    } catch (e) {
      templateClash = { ...pending, error: String(e) };
    }
  }

  async function placeTemplate(t: TemplateDetail, cells: TemplateCell[], g: number) {
    if (!view || !still(g)) return;
    // The figure, relabelled when the insert renamed names (ADR-0049 §4); a table's goes in once.
    let figureAsset = t.figure?.asset;
    if (t.figure && t.renames && Object.keys(t.renames).length && cells.some((c) => c.attrs?.templateFigure)) {
      try {
        const f = await api.templateFigureCell(t.key, t.renames, docId ?? undefined);
        figureAsset = f.asset;
        cells = cells.map((c) => (c.attrs?.templateFigure ? f.cell : c));
      } catch (e) {
        onerror?.(`Couldn't draw the template's figure: ${e}`);
        cells = cells.filter((c) => !c.attrs?.templateFigure);
      }
      if (!still(g)) return;
    }
    if (t.row && figureAsset && showsAsset(view!.state.doc, figureAsset)) cells = cells.filter((c) => !c.attrs?.templateFigure);
    const nodes = cells.map((c) => cellToNode({ id: null, order_key: null, kind: c.kind, source: c.source, attrs: c.attrs ?? {} } as unknown as Cell));
    if (nodes.length === 0) return;
    // Its images go into the document first, so the cells that show them can be saved.
    if (cells.some((c) => c.kind === "prose" && c.source.includes('"type":"image'))) {
      try {
        await api.templateStoreAssets(t.key, docId ?? undefined);
      } catch (e) {
        onerror?.(`Couldn't add the template's images: ${e}`);
        return;
      }
    }
    // A table template's row (ADR-0027) is part of where the cells came from.
    const from = `template:${t.id}@${t.version}${t.row ? `#${t.row}` : ""}`;
    const message = t.row ? `Insert template ${t.title} ${t.version}: ${t.row}` : `Insert template ${t.title} ${t.version}`;
    if (!still(g)) return;
    try {
      await sync.insertAs(from, message, () => {
        if (!still(g)) return false; // left while the pending edits were saved
        const v = view!;
        const { pos, node: cur } = currentBlock(v.state);
        const empty = cur.type === schema.nodes.paragraph && cur.content.size === 0;
        const at = empty ? pos : pos + cur.nodeSize;
        const tr = empty ? v.state.tr.replaceWith(pos, pos + cur.nodeSize, nodes) : v.state.tr.insert(at, nodes);
        v.dispatch(tr.scrollIntoView());
        (v.nodeDOM(at) as HTMLElement | null)?.scrollIntoView({ block: "start", behavior: "smooth" });
        return true;
      });
    } catch (e) {
      onerror?.(`Couldn't insert the template: ${e instanceof Error ? e.message : e}`);
    }
  }

  /** The whole blocks the selection touches (the current block when nothing is selected), as
   *  a snippet's cells (ADR-0014 §5, Save as snippet). */
  export function selectedCells(): TemplateCell[] {
    if (!view) return [];
    const { doc, selection } = view.state;
    const { from: a, to: b, empty } = selection;
    const out: TemplateCell[] = [];
    doc.forEach((n, pos) => {
      const end = pos + n.nodeSize;
      const touched = empty ? pos <= a && a < end : pos < b && end > a;
      if (!touched || (n.type === schema.nodes.paragraph && n.content.size === 0)) return;
      const c = nodeToContent(n);
      out.push({ kind: c.kind, source: c.source, attrs: (c.attrs as Record<string, unknown>) ?? {} });
    });
    return out;
  }

  /** Editor states of tabs that aren't showing, by `stashKey`. */
  const stashes = new Map<string, EditorState>();

  /** Keep this editor's state (with its undo history) for when its tab shows again. */
  export function stash(key: string) {
    if (view) stashes.set(key, view.state);
  }

  let host: HTMLDivElement;
  let view: EditorView | undefined;
  const store = new Results();
  const sync = new DocSync(
    () => view!.state.doc,
    (v, sources) => {
      store.set(v.results, sources);
      oncommitted(v);
      refreshOutline();
    },
    (s) => onsavestate(s),
  );

  /** Commit pending edits now. Resolves to false when they couldn't be (the save state says
   *  why). */
  export function flush(): Promise<boolean> {
    commitPending();
    return sync.flush();
  }

  /** Text typed into inputs that write to the document only on Enter or blur (an open calc's
   *  source and description, an image's caption and alt text) goes into the document now, so
   *  the save that follows carries it (ADR-0032 UI-4). The inputs stay open. Called by
   *  [`flush`] and [`freeze`], before edits stop being taken. */
  function commitPending() {
    if (!view || frozen || !editable) return;
    type Hosted = HTMLElement & { calcView?: CalcView; imageView?: ImageView };
    for (const el of host.querySelectorAll<Hosted>(".calc-cell, .image-block")) {
      el.calcView?.commitPending();
      el.imageView?.commitPending();
    }
  }

  /** Each load of a document or version (`loadKey`) is a new generation. Work that waits on
   *  the backend (an image import, a paste's name check, a template's) inserts only if the
   *  editor still shows what it started in and isn't being left (ADR-0032 UI-9). */
  let generation = 0;
  /** No edits are taken: the document is being left (another tab or version, closing). Set
   *  synchronously before anything waits, so nothing typed meanwhile can go astray (UI-1);
   *  cleared by the next load, or by [`thaw`] if the leaving stops. */
  let frozen = false;
  const still = (g: number) => g === generation && !frozen && !!view;

  /** Inserts that finished while the editor was frozen (an image import that ends while the
   *  "unsaved" dialog is open): made if the user stays ([`thaw`]), reported if the document is
   *  left ([`load`]). Never dropped without a word. */
  let deferred: { g: number; what: string; run: () => void }[] = [];

  /** Make the insert `run` (generation `g`, described as `what`) now if the editor still shows
   *  what it started in and takes edits; after the thaw if it is frozen; otherwise tell the
   *  user it wasn't made. */
  function whenEditable(g: number, what: string, run: () => void) {
    if (still(g)) run();
    else if (g === generation && frozen && view) deferred.push({ g, what, run });
    else onerror?.(`${what} wasn't inserted: another document or version was showing by the time it was ready.`);
  }

  /** Take no more edits until the next load (or [`thaw`]). What is typed in an open calc (or
   *  an image's caption) is taken into the document first, so leaving saves it (UI-4). */
  export function freeze() {
    commitPending();
    frozen = true;
    view?.setProps({ editable: () => false });
  }

  /** Take edits again: leaving was refused or cancelled. Inserts that finished meanwhile are
   *  made now. */
  export function thaw() {
    if (!frozen) return;
    frozen = false;
    view?.setProps({ editable: () => editable });
    const waiting = deferred;
    deferred = [];
    for (const d of waiting) whenEditable(d.g, d.what, d.run);
  }

  /** Lose the edits not committed (the user chose to): the editor goes back to the committed
   *  cells, so nothing unsaved stays on screen looking saved. */
  export function discard() {
    sync.discard();
    if (!view) return;
    view.updateState(EditorState.create({ doc: docFromCells(sync.committedCells()), plugins: view.state.plugins }));
    refreshOutline();
  }

  /** Results computed in the background (Python cells finished), for the latest version. */
  export function applyResults(r: Record<string, CellResult>) {
    store.set(r, sync.sources());
    refreshOutline();
  }

  /** Save, then run Python cells (`ids`, or all). */
  export async function runPython(ids?: string[]) {
    const g = generation;
    const doc = docId;
    if (!(await sync.flush())) {
      onerror?.(`Not run: the latest edits couldn't be saved (${sync.state.error})`);
      return;
    }
    if (g !== generation) return; // another document or version is showing now
    try {
      const r = await api.runPython(ids, doc ?? undefined);
      if (g === generation) applyResults(r);
    } catch (e) {
      onerror?.(String(e));
    }
  }

  const codeActions = {
    run: (id: string) => void runPython([id]),
    stop: () => void api.stopPython(docId ?? undefined).catch((e) => onerror?.(String(e))),
    keepImage: (id: string, o: OutputView) => void keepImage(id, o),
  };

  /** "Keep as image" (ADR-0031 item 13): a picture output as an image block after its cell. A
   *  matplotlib PNG goes in as it is; a figure as its static SVG (so it stays vector). */
  async function keepImage(cellId: string, o: OutputView) {
    if (!view || !editable || !docId) return;
    logAction("Keep output as image");
    const g = generation;
    const doc = docId;
    try {
      const fromDataUrl = (url: string) => {
        const [head, data] = url.split(",", 2);
        if (!/^data:image\/(png|jpeg|svg\+xml);base64$/.test(head ?? "")) throw new Error("not an image");
        return Uint8Array.from(atob(data ?? ""), (c) => c.charCodeAt(0));
      };
      let bytes: Uint8Array;
      let name: string;
      if (o.kind === "image") {
        bytes = fromDataUrl(o.src);
        name = "python-figure.png";
      } else if (o.kind === "figure") {
        if (o.staticSrc) {
          bytes = fromDataUrl(o.staticSrc);
          name = o.staticSrc.startsWith("data:image/svg") ? "python-figure.svg" : "python-figure.png";
        } else {
          bytes = new TextEncoder().encode(await figureSvg(o.mime, o.spec));
          name = "python-figure.svg";
        }
      } else return;
      const imgs = await settle(await api.importImageBytes(bytes, name, undefined, doc));
      if (!imgs.length) return;
      whenEditable(g, "The kept output image", () => {
        if (!view) return;
        // After the cell (found again: the document may have changed meanwhile).
        let at: number | null = null;
        view.state.doc.forEach((n, p) => {
          if (n.attrs.id === cellId) at = p + n.nodeSize;
        });
        if (at == null) {
          onerror?.("The kept output image wasn't inserted: its cell is no longer in the document.");
          return;
        }
        const tr = view.state.tr.insert(at, imgs.map(newImage));
        tr.setSelection(NodeSelection.create(tr.doc, at));
        view.dispatch(tr.scrollIntoView());
        view.focus();
      });
    } catch (e) {
      onerror?.(`Couldn't keep the output as an image: ${e}`);
    }
  }

  /** Put the cursor at the block at `pos` and scroll it into view. */
  export function jumpTo(pos: number) {
    if (!view) return;
    const node = view.state.doc.nodeAt(pos);
    if (!node) return;
    const sel = node.isTextblock
      ? TextSelection.create(view.state.doc, pos + 1)
      : NodeSelection.create(view.state.doc, pos);
    view.dispatch(view.state.tr.setSelection(sel).scrollIntoView());
    view.focus();
    (view.nodeDOM(pos) as HTMLElement | null)?.scrollIntoView({ block: "start", behavior: "smooth" });
  }

  /** Position of the block for cell `id`, if it is in the document. */
  function posOf(id: string): number | null {
    let found: number | null = null;
    view?.state.doc.forEach((n, pos) => {
      if (found === null && n.attrs.id === id) found = pos;
    });
    return found;
  }

  /**
   * Type `text` into the calc being edited, at its cursor (then the cursor goes `back`
   * characters before the end of `text`, e.g. inside `sqrt()`). With no calc open, add a calc
   * below the current block with `text` and open it.
   */
  export function insertInCalc(text: string, back = 0) {
    if (!view || !editable) return;
    const active = document.activeElement;
    if (active instanceof HTMLTextAreaElement && active.classList.contains("calc-input") && host.contains(active)) {
      const { selectionStart: a, selectionEnd: b } = active;
      active.setRangeText(text, a, b, "end");
      const at = a + text.length - back;
      active.setSelectionRange(at, at);
      active.dispatchEvent(new Event("input", { bubbles: true }));
      active.focus();
      return;
    }
    const sel = view.state.selection;
    const at = sel instanceof NodeSelection ? sel.to : sel.$from.depth >= 1 ? sel.$from.after(1) : sel.$from.pos;
    const fresh = schema.nodes.calc.create({ editing: true, source: text });
    const tr = view.state.tr.insert(at, fresh);
    tr.setSelection(NodeSelection.create(tr.doc, at));
    view.dispatch(tr.scrollIntoView());
  }

  /**
   * Type a symbol where the cursor is (ADR-0052 §3): the calc source or description being
   * edited, else the text cursor in prose or code, else a new calc holding it.
   */
  export function insertSymbol(text: string) {
    if (!view || !editable) return;
    const active = document.activeElement;
    if ((active instanceof HTMLTextAreaElement || active instanceof HTMLInputElement) && active.closest(".calc-editor") && host.contains(active)) {
      active.setRangeText(text, active.selectionStart ?? 0, active.selectionEnd ?? 0, "end");
      active.dispatchEvent(new Event("input", { bubbles: true }));
      active.focus();
      return;
    }
    const sel = view.state.selection;
    if (sel instanceof TextSelection && sel.$from.parent.isTextblock && sel.$from.parent.inlineContent) {
      view.dispatch(view.state.tr.insertText(text).scrollIntoView());
      view.focus();
      return;
    }
    insertInCalc(text);
  }

  /** Jump to the block for cell `id`. */
  export function jumpToCell(id: string) {
    const pos = posOf(id);
    if (pos !== null) jumpTo(pos);
  }

  /** Set the description of calc cell `id`, and save it. */
  export function setDescription(id: string, description: string) {
    const pos = posOf(id);
    if (!view || !editable || pos === null) return;
    const node = view.state.doc.nodeAt(pos)!;
    if (node.type !== schema.nodes.calc) return;
    const cellAttrs = withDescription(node.attrs.cellAttrs, description);
    if (cellAttrs === node.attrs.cellAttrs) return;
    view.dispatch(view.state.tr.setNodeMarkup(pos, undefined, { ...node.attrs, cellAttrs }));
    void sync.flush();
  }

  // Renaming a variable (ADR-0045 §3), for the variable browser. The backend renames and
  // checks (each language's own tools, every changed cell scanned again); the editor applies
  // the result as one edit, so the save is bound to this document and version as any edit is.

  /** The cells a name can be in: every calc and code cell, as the document has them now. */
  function nameCells(): { pos: number; node: PMNode; kind: string; source: string }[] {
    const out: { pos: number; node: PMNode; kind: string; source: string }[] = [];
    view?.state.doc.forEach((node, pos) => {
      if (node.type === schema.nodes.calc) out.push({ pos, node, kind: "calc", source: node.attrs.source as string });
      else if (node.type === schema.nodes.code_block && (node.attrs.lang === "python" || node.attrs.lang === "rust")) {
        out.push({ pos, node, kind: node.attrs.lang as string, source: node.textContent });
      }
    });
    return out;
  }

  /** What renaming `old` to `to` would change; rejects with why it can't be done. */
  export async function planRename(old: string, to: string): Promise<RenamePlan> {
    if (!view || !editable) throw new Error("open the latest version to rename");
    commitPending();
    const cells = nameCells();
    return api.renameVariable(cells.map(({ kind, source }) => ({ kind, source })), old, to, docId ?? undefined);
  }

  /** How often `text` appears as a whole word where Replace reaches: text, descriptions, captions. */
  function countInText(text: string): number {
    if (!view) return 0;
    return findMatches(view.state.doc, plainMatcher({ text, matchCase: true, wholeWord: true })).filter((m) => canReplace(m, null)).length;
  }

  /** Rename the variable: every definition and use, as one undo step and one version, or
   *  nothing. Resolves to the plan and how often the old name still appears in text. */
  export async function renameVariable(old: string, to: string): Promise<{ plan: RenamePlan; inText: number }> {
    if (!view || !editable) throw new Error("open the latest version to rename");
    const g = generation;
    if (!(await sync.flush())) throw new Error("the latest edits aren't saved yet, so nothing was renamed");
    if (!still(g)) throw new Error("the document was left; nothing was renamed");
    const doc = view.state.doc;
    const cells = nameCells();
    const plan = await api.renameVariable(cells.map(({ kind, source }) => ({ kind, source })), old, to, docId ?? undefined);
    const n = (k: number, one: string, many: string) => `${k} ${k === 1 ? one : many}`;
    const message = `Rename ${old} to ${to}: ${n(plan.definitions, "definition", "definitions")}, ${n(plan.uses, "use", "uses")}`;
    const made = await sync.editAs(message, () => {
      if (!still(g) || view!.state.doc !== doc) return false; // edited meanwhile: the plan is stale
      const tr = view!.state.tr;
      for (const i of [...plan.changed].sort((a, b) => b - a)) {
        const { pos, node, kind } = cells[i];
        const source = plan.sources[i];
        if (kind === "calc") tr.setNodeMarkup(pos, undefined, { ...node.attrs, source });
        else tr.replaceWith(pos + 1, pos + node.nodeSize - 1, source ? schema.text(source) : Fragment.empty);
      }
      logAction(`Rename a variable: ${plan.changed.length} cells`);
      view!.dispatch(tr);
      return true;
    });
    if (!made) throw new Error("the document changed while the rename was checked; nothing was renamed. Try again");
    return { plan, inText: countInText(old) };
  }

  /** Open Replace on `find` as a whole word in the document's words, with `replacement`
   *  ready: after a rename, the old name where it appears in text (ADR-0045 §3). */
  export async function openReplace(find: string, replacement: string) {
    if (!view) return;
    findScope = null;
    findQuery = { text: find, matchCase: true, wholeWord: true, regex: false };
    findReplacement = replacement;
    findReplaceOpen = editable;
    findOpen = true;
    await tick();
    measureTools();
    findBar?.focus();
    search();
  }

  let outlineTimer: ReturnType<typeof setTimeout> | undefined;
  function refreshOutline(soon = false) {
    clearTimeout(outlineTimer);
    const run = () => {
      if (!view) return;
      onoutline?.(outlineOf(view.state.doc, (id) => store.definesOf(id)));
      onvariables?.(variablesOf(view.state.doc, (id) => store.committed(id)));
      if (onnotrunhere) {
        let n = 0;
        view.state.doc.forEach((node) => {
          if (node.type === schema.nodes.code_block && store.committed(node.attrs.id)?.python?.stored?.elsewhere) n++;
        });
        onnotrunhere(n);
      }
    };
    if (soon) outlineTimer = setTimeout(run, 250);
    else run();
  }

  const placeholder = new Plugin({
    props: {
      decorations(state) {
        const d = state.doc;
        if (d.childCount !== 1 || d.firstChild!.type !== schema.nodes.paragraph || d.firstChild!.content.size) return null;
        return DecorationSet.create(d, [
          Decoration.node(0, d.firstChild!.nodeSize, {
            class: "placeholder",
            "data-placeholder": "Start writing. Type = and a space for a calculation; Markdown works: # heading, - list, **bold**.",
          }),
        ]);
      },
    },
  });

  /** Open proposals in the document (ADR-0016): cells they change (id → label) and cells they
   *  add after a cell (`null`: at the start). Decorations only, never document content. */
  type Marks = { touched: Map<string, string>; inserts: { id: string; after: string | null; label: string }[] };
  let marks: Marks = { touched: new Map(), inserts: [] };

  export function setProposalMarks(m: Marks) {
    marks = m;
    view?.dispatch(view.state.tr.setMeta("proposalMarks", true));
  }

  function insertWidget(label: string) {
    return () => {
      const el = document.createElement("button");
      el.className = "proposed-insert";
      el.contentEditable = "false";
      el.textContent = `＋ ${label}`;
      el.title = "Open the Proposals tab to review it";
      el.onclick = () => onproposal?.();
      return el;
    };
  }

  const proposalMarks = new Plugin({
    props: {
      decorations(state) {
        if (!marks.touched.size && !marks.inserts.length) return null;
        const d = state.doc;
        // An insert after another proposed cell shows with that one's anchor.
        const byId = new Map(marks.inserts.map((i) => [i.id, i]));
        const anchor = (after: string | null): string | null => {
          const seen = new Set<string>();
          while (after && byId.has(after) && !seen.has(after)) {
            seen.add(after);
            after = byId.get(after)!.after;
          }
          return after;
        };
        const decos: Decoration[] = [];
        const placed = new Set<string>();
        d.forEach((n, pos) => {
          const label = marks.touched.get(n.attrs.id);
          if (label) decos.push(Decoration.node(pos, pos + n.nodeSize, { class: "proposed", "data-proposal": label }));
          marks.inserts.forEach((ins, i) => {
            if (anchor(ins.after) === n.attrs.id) {
              placed.add(ins.id);
              decos.push(Decoration.widget(pos + n.nodeSize, insertWidget(ins.label), { side: i - 1000, key: ins.id }));
            }
          });
        });
        marks.inserts.forEach((ins, i) => {
          if (placed.has(ins.id)) return;
          // At the start, or (anchor gone) at the end.
          const top = anchor(ins.after) === null;
          decos.push(Decoration.widget(top ? 0 : d.content.size, insertWidget(ins.label), { side: i - 1000, key: ins.id }));
        });
        return DecorationSet.create(d, decos);
      },
    },
  });

  function sourcesOf(cs: Cell[]) {
    return new Map(cs.map((c) => [c.id, c.source]));
  }

  function load() {
    const kept = stashKey ? stashes.get(stashKey) : undefined;
    if (stashKey) stashes.delete(stashKey);
    // A tab's kept state comes back only if the document is still at that version.
    const state =
      kept ??
      EditorState.create({
        doc: docFromCells(cells),
        plugins: [...editorPlugins(() => void sync.flush(), (id) => void runPython([id])), placeholder, proposalMarks, findPlugin()],
      });
    // Saves go to the document and version these cells are from, fixed now (ADR-0032 UI-1). A
    // kept state may hold edits that weren't committed: `recheck` below finds them (UI-2).
    if (deferred.length) {
      const what = [...new Set(deferred.map((d) => d.what))].join(", ");
      onerror?.(`${what} wasn't inserted: the document was left before it was ready.`);
      deferred = [];
    }
    generation += 1;
    frozen = false;
    clash = null;
    templateClash = null;
    imageDialog = null;
    sync.load(cells, editable && docId && version != null ? { doc: docId, version } : null);
    store.set(results, sourcesOf(cells));
    if (!view) {
      view = new EditorView(host, {
        state,
        editable: () => editable,
        nodeViews: {
          calc: (node, v, getPos) => new CalcView(node, v, getPos, store, () => void sync.flush()),
          code_block: (node, v) => new CodeView(node, v, store, codeActions),
          image: (node, v, getPos) => new ImageView(node, v, getPos, imageHost),
        },
        dispatchTransaction(tr) {
          const v = view!;
          if (frozen && tr.docChanged) return; // the document is being left: no more edits
          v.updateState(v.state.apply(tr));
          fmt = formatState(v.state);
          const f = findKey.getState(v.state);
          if (f && f !== find) find = f;
          // A regular expression's matches come from the backend: ask again after an edit.
          if (tr.docChanged && findOpen && findQuery.regex) scheduleRegex();
          if (tr.docChanged) {
            if (editable) sync.changed();
            refreshOutline(true);
          }
        },
        // Pasted Markdown (plain text, or text from a code editor, that looks like Markdown)
        // becomes cells: prose blocks, and calc/python/rust fences as cells. The backend
        // parses it (cruncha-prose), as it does for agents and templates.
        handlePaste(v, e, slice) {
          // Image files (a screenshot, an image copied in another program) become image
          // blocks, unless the paste is Cruncha's own cells, which carry their images.
          const files = Array.from(e.clipboardData?.files ?? []).filter((f) => f.type.startsWith("image/"));
          if (files.length && editable && !(e.clipboardData?.getData("text/html") ?? "").includes("data-cruncha")) {
            void pasteImages(files);
            return true;
          }
          const md = markdownPaste(v, e);
          if (md == null) {
            // Whole calc and code cells: check their names against the document's first.
            const cells = pastedCells(slice);
            if (cells.length === 0) return false;
            const at = v.state.selection.getBookmark();
            const g = generation;
            api.pasteClashes(cells, docId ?? undefined).then(
              (clashes) =>
                whenEditable(g, "The pasted cells", () => {
                  if (clashes.length === 0) insertPaste(slice, at, g);
                  else clash = { clashes, slice, cells, at, error: null, g };
                }),
              // Can't check (e.g. the backend is busy): paste as is.
              () => whenEditable(g, "The pasted cells", () => insertPaste(slice, at, g)),
            );
            return true;
          }
          const g = generation;
          api.markdownCells(md).then(
            (pieces) =>
              whenEditable(g, "The pasted text", () => {
                const nodes = pieces.map((p) => cellToNode({ id: null, order_key: null, kind: p.kind, source: p.source, attrs: p.attrs ?? {} } as unknown as Cell));
                if (nodes.length === 0) return;
                const inline = nodes.length === 1 && nodes[0].type === schema.nodes.paragraph;
                const slice = new Slice(Fragment.from(nodes), inline ? 1 : 0, inline ? 1 : 0);
                v.dispatch(v.state.tr.replaceSelection(slice).scrollIntoView());
              }),
            () => whenEditable(g, "The pasted text", () => v.dispatch(v.state.tr.insertText(md).scrollIntoView())),
          );
          return true;
        },
        // Copy and paste of cells (ADR-0024; clipboard.ts).
        transformCopied: (slice) => stampOrigin(slice, origin),
        transformPasted: (slice, v) => adaptPasted(slice, v),
        clipboardTextSerializer: (slice) => plainText(slice),
        handleDOMEvents: {
          // Links never navigate the app's page; ⌘-click opens one in the browser.
          click(v, e) {
            const a = (e.target as HTMLElement | null)?.closest?.("a[href]");
            if (!a || !v.dom.contains(a)) return false;
            e.preventDefault();
            if (e.metaKey || e.ctrlKey) void api.openUrl(a.getAttribute("href") ?? "");
            return false;
          },
        },
        handleKeyDown(v, e) {
          if ((e.metaKey || e.ctrlKey) && e.shiftKey && !e.altKey && e.key.toLowerCase() === "i") {
            void chooseImages();
            return true;
          }
          const sel = v.state.selection;
          if (e.key === "Enter" && sel instanceof NodeSelection && sel.node.type === schema.nodes.calc) {
            (v.nodeDOM(sel.from) as (HTMLElement & { calcView?: CalcView }) | null)?.calcView?.open();
            return true;
          }
          return false;
        },
      });
    } else {
      view.updateState(state);
      view.setProps({ editable: () => editable });
    }
    fmt = formatState(view.state);
    // A reloaded document starts a new editor state: an open find bar searches it again.
    if (findOpen) search();
    if (kept) sync.recheck();
    // A tab coming back resumes where it was: focused at its cursor, so ⌘Z undoes its edits.
    if (kept && editable) {
      const v = view;
      requestAnimationFrame(() => v?.focus());
    }
    hovered = null;
    menu = false;
    refreshOutline();
  }

  // The block handle: a label and actions menu beside the block under the pointer.
  let wrap: HTMLDivElement;
  let hovered = $state<{ pos: number; top: number; label: string } | null>(null);
  let menu = $state(false);

  function labelOf(n: PMNode) {
    switch (n.type.name) {
      case "heading": return `H${n.attrs.level}`;
      case "bullet_list": case "ordered_list": return "List";
      case "blockquote": return "Quote";
      case "horizontal_rule": return "Rule";
      case "page_break": return "Page break";
      case "image": return "Image";
      case "calc": return "Calc";
      case "code_block": return n.attrs.lang === "python" ? "Python" : n.attrs.lang === "rust" ? "Rust" : "TeX";
      case "raw": return n.attrs.kind;
      default: return "Text";
    }
  }

  /** The top-level block at height `y` (viewport px), including the margins around it. */
  function blockAtY(y: number): { pos: number; node: PMNode; el: HTMLElement } | null {
    if (!view) return null;
    let found: { pos: number; node: PMNode; el: HTMLElement } | null = null;
    let nearest = Infinity;
    view.state.doc.forEach((node, pos) => {
      const el = view!.nodeDOM(pos) as HTMLElement | null;
      if (!el?.getBoundingClientRect) return;
      const r = el.getBoundingClientRect();
      // Distance from the block (0 inside it): the margin between two blocks goes to the nearer.
      const d = y < r.top ? r.top - y : y > r.bottom ? y - r.bottom : 0;
      if (d < nearest) {
        nearest = d;
        found = { pos, node, el };
      }
    });
    return nearest <= 16 ? found : null;
  }

  // The handle is chosen by the pointer's height anywhere over the page, including the left
  // margin where it sits, so moving to it never loses it; leaving hides it after a pause.
  let hideTimer: ReturnType<typeof setTimeout> | undefined;
  let frame = 0;
  function hover(e: MouseEvent) {
    clearTimeout(hideTimer);
    if (!view || menu || (e.target as HTMLElement).closest?.(".handle")) return;
    const y = e.clientY;
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      const f = blockAtY(y);
      if (!f) return;
      const top = f.el.getBoundingClientRect().top - wrap.getBoundingClientRect().top;
      if (hovered?.pos !== f.pos || hovered.top !== top) hovered = { pos: f.pos, top, label: labelOf(f.node) };
    });
  }

  function unhover() {
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => {
      if (!menu) hovered = null;
    }, 400);
  }

  /** Before inserting from the toolbar: if the cursor's block is scrolled out of sight, move
   *  the cursor to the last block in view, so new blocks appear where the user is looking. */
  function cursorIntoView() {
    if (!view) return;
    const scroller = host.closest("main") ?? document.documentElement;
    const box = scroller.getBoundingClientRect();
    const bar = parseFloat(getComputedStyle(scroller).getPropertyValue("--bar-h")) || 0;
    const tools = toolsEl?.getBoundingClientRect().height ?? 0;
    const top = box.top + bar + tools;
    const curEl = view.nodeDOM(currentBlock(view.state).pos) as HTMLElement | null;
    const r = curEl?.getBoundingClientRect?.();
    if (r && r.bottom > top && r.top < box.bottom) return; // visible
    let last: { pos: number; node: PMNode } | null = null;
    view.state.doc.forEach((node, pos) => {
      const er = (view!.nodeDOM(pos) as HTMLElement | null)?.getBoundingClientRect?.();
      if (er && er.top >= top && er.bottom <= box.bottom) last = { pos, node };
    });
    if (!last) return;
    const l = last as { pos: number; node: PMNode };
    const s = l.node.isTextblock
      ? TextSelection.create(view.state.doc, l.pos + l.node.nodeSize - 1)
      : NodeSelection.create(view.state.doc, l.pos);
    view.dispatch(view.state.tr.setSelection(s));
  }

  function insert(node: PMNode) {
    cursorIntoView();
    run(insertBlock(node));
  }

  let toolsEl: HTMLDivElement | undefined = $state();
  /** The toolbar's height, for what sits under it (measured when the find bar opens, the
   *  link box comes or goes, or the window is resized). */
  let toolsH = $state(0);
  const measureTools = () => (toolsH = toolsEl?.getBoundingClientRect().height ?? 0);

  // Find and replace (ADR-0045 §1, §2). The search lives in the editor state (find.ts), so
  // its matches follow the document; this is the bar's side of it.
  let find = $state.raw<FindState>({ query: null, scope: null, matches: [], current: -1, stale: false });
  /** Why a regular expression doesn't read; and that it matched more than is shown. */
  let findError = $state<string | null>(null);
  let findTruncated = $state(false);
  let findOpen = $state(false);
  let findQuery = $state<Query>({ text: "", matchCase: false, wholeWord: false });
  let findReplacement = $state("");
  let findReplaceOpen = $state(false);
  let findScope = $state<Scope | null>(null);
  let findBusy = $state(false);
  let findBar: FindBar | undefined = $state();

  /** The cell find and replace are limited to: the code cell the cursor is in, or the calc
   *  open for editing, as the bar opens (ADR-0045 §2). */
  function scopeAtOpen(): Scope | null {
    if (!view) return null;
    const active = document.activeElement as HTMLElement | null;
    const calcEl = active?.closest?.(".calc-cell") ?? null;
    if (calcEl && host.contains(calcEl)) {
      let id: string | null = null;
      view.state.doc.forEach((n, pos) => {
        if (view!.nodeDOM(pos) === calcEl) id = n.attrs.id as string | null;
      });
      return id ? { id, kind: "calc" } : null;
    }
    const at = view.state.selection.$from;
    if (view.hasFocus() && at.depth >= 1 && at.node(1).type === schema.nodes.code_block) {
      const id = at.node(1).attrs.id as string | null;
      return id ? { id, kind: "code" } : null;
    }
    return null;
  }

  /** What is selected, as the search to start with: a few words on one line. */
  function selectedText(): string {
    const active = document.activeElement;
    let text = "";
    if (active instanceof HTMLTextAreaElement || active instanceof HTMLInputElement) {
      text = active.value.slice(active.selectionStart ?? 0, active.selectionEnd ?? 0);
    } else if (view && !view.state.selection.empty) {
      const { from, to } = view.state.selection;
      text = view.state.doc.textBetween(from, to, "\n");
    }
    return text.includes("\n") || text.length > 200 ? "" : text;
  }

  function scopeNode(scope: Scope | null): PMNode | null {
    let found: PMNode | null = null;
    if (scope) view?.state.doc.forEach((n) => (n.attrs.id === scope.id ? (found = n) : null));
    return found;
  }
  const findScopeLabel = $derived.by(() => {
    void find; // the scoped cell can go while the bar is open
    const node = scopeNode(findScope);
    if (!node) return null;
    return findScope!.kind === "calc" ? "In this calc" : `In this ${node.attrs.lang === "rust" ? "Rust" : "Python"} cell`;
  });

  // A regular expression is matched by the backend (find.rs: linear time), so its matches
  // arrive a moment later and are asked for again after each edit.
  type RegexAt = { from: number } | { place: [number, number, number] } | { index: number };
  let regexRun = 0;
  let regexTimer: ReturnType<typeof setTimeout> | undefined;
  let regexAt: RegexAt | undefined;

  async function searchRegex(at?: RegexAt): Promise<void> {
    if (!view) return;
    const run = ++regexRun;
    clearTimeout(regexTimer);
    const doc = view.state.doc;
    const query = { ...findQuery };
    const scope = findScope;
    const segs = segments(doc, scope);
    try {
      const r = await api.findRegex(query.text, query.matchCase, query.wholeWord, segs.map((s) => s.text), findReplaceOpen && editable ? findReplacement : null);
      if (run !== regexRun || !view || !findOpen) return;
      if (view.state.doc !== doc) return searchRegex(at); // edited while it was matched
      findError = null;
      findTruncated = r.truncated;
      view.dispatch(findMeta(view.state.tr, { type: "matches", query, scope, matches: matchesIn(segs, r.matches), at }));
      reveal();
    } catch (e) {
      if (run !== regexRun || !view || !findOpen) return;
      findError = String(e);
      findTruncated = false;
      view.dispatch(findMeta(view.state.tr, { type: "matches", query, scope, matches: [] }));
    }
  }

  /** Match the regular expression again shortly (after an edit, or a change to the
   *  replacement, whose groups are filled in with the matches), keeping the place. */
  function scheduleRegex() {
    clearTimeout(regexTimer);
    regexTimer = setTimeout(() => {
      const at = regexAt ?? { index: view ? (findKey.getState(view.state)?.current ?? 0) : 0 };
      regexAt = undefined;
      if (findOpen && findQuery.regex && findQuery.text) void searchRegex(at);
    }, 100);
  }

  function search() {
    if (!view) return;
    if (findScope && !scopeNode(findScope)) findScope = null; // the cell is gone
    if (findOpen && findQuery.regex && findQuery.text) return void searchRegex({ from: view.state.selection.from });
    regexRun++; // an answer still on its way is for a search that is over
    clearTimeout(regexTimer);
    findError = null;
    findTruncated = false;
    view.dispatch(findMeta(view.state.tr, { type: "search", query: findOpen ? findQuery : null, scope: findScope, from: view.state.selection.from }));
    reveal();
  }

  /** Scroll the current match into view, if it isn't. */
  function reveal() {
    if (!view) return;
    const f = findKey.getState(view.state);
    const m = f && f.current >= 0 ? f.matches[f.current] : null;
    if (!m) return;
    const at = m.range ? view.domAtPos(m.range.from).node : view.nodeDOM(m.attr!.pos);
    const el = at instanceof HTMLElement ? at : (at?.parentElement ?? null);
    if (!el) return;
    const scroller = host.closest("main") ?? document.documentElement;
    const box = scroller.getBoundingClientRect();
    const bar = parseFloat(getComputedStyle(scroller).getPropertyValue("--bar-h")) || 0;
    const top = box.top + bar + (editable ? toolsH : 0) + 90; // below the toolbar and this bar
    const r = el.getBoundingClientRect();
    if (r.top < top || r.bottom > box.bottom - 20) el.scrollIntoView?.({ block: "center" });
  }

  /** ⌘F: open the bar (or go back to it), searching for what is selected. */
  async function openFind(withReplace: boolean) {
    if (!view) return;
    if (!(findOpen && findBar?.hasFocus())) {
      // Read these before the bar takes the focus: an open calc closes (and saves) as it does.
      findScope = scopeAtOpen();
      const text = selectedText();
      if (text) findQuery = { ...findQuery, text };
    }
    logAction(`Find: open${withReplace ? " with replace" : ""}${findScope ? ` in a ${findScope.kind} cell` : ""}`);
    findOpen = true;
    if (withReplace && editable) findReplaceOpen = true;
    await tick();
    measureTools();
    findBar?.focus();
    search();
  }

  function stepFind(by: 1 | -1) {
    if (!view) return;
    const f = findKey.getState(view.state);
    if (!f || f.matches.length === 0) return;
    view.dispatch(findMeta(view.state.tr, { type: "go", index: f.current + by }));
    reveal();
  }

  function replaceOne() {
    if (!view || !editable) return;
    const f = findKey.getState(view.state);
    const m = f && f.current >= 0 ? f.matches[f.current] : null;
    if (!f || !m || f.stale || !canReplace(m, f.scope)) return;
    const { tr, count } = replaceMatches(view.state, [m], findReplacement, f.scope);
    if (count === 0) return void stepFind(1);
    logAction(`Find: replace one (${m.kind})`);
    if (f.query?.regex) {
      // The matches are asked for again after the edit: go on from just after this one.
      regexAt = { place: placeAfter(m, findReplacement) };
      view.dispatch(tr);
      return;
    }
    view.dispatch(findMeta(tr, { type: "after", place: placeAfter(m, findReplacement) }));
    reveal();
  }

  /** Replace all: one undo step and one version, whose message says what and how many. */
  async function replaceAll() {
    if (!view || !editable || findBusy) return;
    const g = generation;
    const short = (s: string) => (s.length > 40 ? `${s.slice(0, 39)}…` : s);
    findBusy = true;
    try {
      // A regular expression's matches are fresh, with this replacement's groups filled in.
      if (findQuery.regex) await searchRegex({ index: find.current });
      if (!still(g) || findError) return;
      const n = find.matches.filter((m) => canReplace(m, find.scope)).length;
      if (n === 0) return;
      const what = findQuery.regex ? `/${short(findQuery.text)}/` : `“${short(findQuery.text)}”`;
      const message = `Replace ${what} with “${short(findReplacement)}”: ${n} ${n === 1 ? "place" : "places"}`;
      await sync.editAs(message, () => {
        if (!still(g)) return false;
        const f = findKey.getState(view!.state);
        if (!f || f.stale) return false; // edited since the matches were found
        const { tr, count } = replaceMatches(view!.state, f.matches, findReplacement, f.scope);
        if (count === 0) return false;
        logAction(`Find: replace all (${count})`);
        view!.dispatch(tr);
        return true;
      });
    } catch (e) {
      onerror?.(`Couldn't replace: ${e instanceof Error ? e.message : e}`);
    } finally {
      findBusy = false;
    }
  }

  /** Close the bar and put the cursor at the current match: text is selected, a calc opens
   *  at the match, an image is selected. */
  function closeFind() {
    if (!view) return;
    const f = findKey.getState(view.state);
    const m = f && f.current >= 0 ? f.matches[f.current] : null;
    logAction("Find: close");
    findOpen = false;
    regexRun++;
    clearTimeout(regexTimer);
    findError = null;
    view.dispatch(findMeta(view.state.tr, { type: "search", query: null, scope: null }));
    const v = view;
    if (!m) return void v.focus();
    if (m.range) {
      v.dispatch(v.state.tr.setSelection(TextSelection.create(v.state.doc, m.range.from, m.range.to)));
      return void v.focus();
    }
    const { pos, field, start, end } = m.attr!;
    const node = v.state.doc.nodeAt(pos);
    const dom = v.nodeDOM(pos) as (HTMLElement & { calcView?: CalcView }) | null;
    if (node?.type === schema.nodes.calc && editable && dom?.calcView) {
      dom.calcView.open(field === "description" ? "description" : "source");
      dom.querySelector<HTMLTextAreaElement | HTMLInputElement>(field === "description" ? ".calc-desc-input" : ".calc-input")?.setSelectionRange(start, end);
      return;
    }
    if (node?.isTextblock) v.dispatch(v.state.tr.setSelection(TextSelection.create(v.state.doc, pos + 1)));
    else if (node) v.dispatch(v.state.tr.setSelection(NodeSelection.create(v.state.doc, pos)));
    v.focus();
  }

  /** The find keys, wherever the focus is in the window. */
  function findKeys(e: KeyboardEvent) {
    if (!view || e.defaultPrevented) return;
    const mod = e.metaKey || e.ctrlKey;
    const replaceKey = isMac ? e.metaKey && e.altKey && e.code === "KeyF" : e.ctrlKey && !e.altKey && e.code === "KeyH";
    if (replaceKey && !e.shiftKey) {
      e.preventDefault();
      void openFind(true);
    } else if (mod && !e.shiftKey && !e.altKey && e.code === "KeyF") {
      e.preventDefault();
      void openFind(false);
    } else if (findOpen && ((mod && !e.altKey && e.code === "KeyG") || e.key === "F3")) {
      e.preventDefault();
      stepFind(e.shiftKey ? -1 : 1);
    }
  }

  // The Format row: what the selection is, so its buttons light up or grey out. Everything
  // on it is also a Markdown rule or a shortcut; the row is for finding them.
  let fmt = $state<FormatState>(formatState(EditorState.create({ schema })));
  /** The link box under the Format row: the address being typed, and what was wrong with it. */
  let linkForm = $state<{ href: string; had: boolean; error: string | null } | null>(null);
  let linkInput: HTMLInputElement | undefined = $state();
  /** A toolbar button doesn't take the focus, so the selection it acts on stays. */
  const keepFocus = (e: MouseEvent) => e.preventDefault();
  function format(what: string, cmd: (s: EditorState, d?: EditorView["dispatch"]) => boolean) {
    logAction(`Format: ${what}`);
    run(cmd);
  }
  $effect(() => {
    void linkForm; // the link box changes the toolbar's height
    if (findOpen) void tick().then(measureTools);
  });
  function openLink() {
    if (!view) return;
    if (linkForm) return void (linkForm = null);
    const href = linkTarget(view.state).href;
    linkForm = { href: href ?? "", had: href != null, error: null };
    queueMicrotask(() => linkInput?.select());
  }
  function applyLink(remove = false) {
    if (!linkForm) return;
    if (remove) {
      format("remove link", setLink(null));
      linkForm = null;
      return;
    }
    const href = linkHref(linkForm.href);
    if (!href) {
      linkForm.error = "A link is a web address (https://…) or an email address.";
      return;
    }
    format("link", setLink(href));
    linkForm = null;
  }

  function act(kind: "text" | "calc" | "python" | "up" | "down" | "delete") {
    logAction(`Block menu: ${kind}`);
    const h = hovered;
    menu = false;
    if (!view || !h) return;
    const node = view.state.doc.nodeAt(h.pos);
    if (!node) return;
    const sel = node.isTextblock
      ? TextSelection.create(view.state.doc, h.pos + 1)
      : NodeSelection.create(view.state.doc, h.pos);
    view.dispatch(view.state.tr.setSelection(sel));
    if (kind === "up" || kind === "down") return run(moveBlock(kind === "up" ? -1 : 1));
    if (kind === "delete") {
      const tr = view.state.tr.delete(h.pos, h.pos + node.nodeSize);
      if (tr.doc.childCount === 0) tr.insert(0, schema.nodes.paragraph.create());
      tr.setSelection(TextSelection.near(tr.doc.resolve(Math.min(h.pos, tr.doc.content.size))));
      view.dispatch(tr);
      hovered = null;
      view.focus();
      return;
    }
    // Insert below this block (never replacing it, even if it's an empty paragraph).
    const fresh = kind === "calc" ? newCalc() : kind === "python" ? newCode("python") : newParagraph();
    const at = h.pos + node.nodeSize;
    const tr = view.state.tr.insert(at, fresh);
    tr.setSelection(fresh.isAtom ? NodeSelection.create(tr.doc, at) : TextSelection.create(tr.doc, at + 1));
    view.dispatch(tr.scrollIntoView());
    view.focus();
  }

  $effect(() => {
    void loadKey;
    untrack(() => (host ? load() : undefined));
  });

  let unlistenDrop: (() => void) | undefined;
  onMount(() => {
    load();
    if (editable) view?.focus();
    Promise.resolve()
      .then(() => api.getPrefs())
      .then((p) => (paper = p.reportStyle?.paper ?? "us-letter"), () => {});
    try {
      getCurrentWebview()
        .onDragDropEvent((e) => {
          if (e.payload.type !== "drop") return;
          // Physical pixels: the page's are logical.
          const scale = window.devicePixelRatio || 1;
          onDrop(e.payload.paths, e.payload.position.x / scale, e.payload.position.y / scale);
        })
        .then((u) => (unlistenDrop = u), () => {});
    } catch {
      // Not running in Tauri (tests).
    }
  });
  // Nothing of this editor runs after it has gone (ADR-0032 package 15 follow-up): its timers
  // and its idle save stop with it. Leaving saved what was pending (`leaveApp`).
  onDestroy(() => {
    unlistenDrop?.();
    clearTimeout(outlineTimer);
    clearTimeout(hideTimer);
    clearTimeout(regexTimer);
    regexRun++; // an answer still on its way finds no editor to give its matches to
    cancelAnimationFrame(frame);
    sync.stop();
    view?.destroy();
  });

  function run(cmd: (s: EditorState, d?: EditorView["dispatch"]) => boolean) {
    if (!view) return;
    cmd(view.state, view.dispatch);
    view.focus();
  }
</script>

{#if clash}
  <PasteClashDialog clashes={clash.clashes} error={clash.error} onpaste={finishPaste} oncancel={() => (clash = null)}
    suffixer={(s) => api.suffixNames(clash!.cells, s, docId ?? undefined)} />
{/if}
{#if templateClash}
  {@const inputs = new Set(templateClash.t.inputs)}
  <PasteClashDialog
    title="Names in “{templateClash.t.title}” are already defined"
    what="template"
    action="Insert"
    canUse={(n) => inputs.has(n)}
    suffixer={(s) => api.suffixNames(templateClash!.t.cells.filter((c) => CODE.has(c.kind)).map((c) => ({ kind: c.kind, source: c.source })), s, docId ?? undefined)}
    clashes={templateClash.clashes}
    error={templateClash.error}
    onpaste={finishTemplate}
    oncancel={() => (templateClash = null)}
  />
{/if}

{#if imageDialog && docId}
  {@const d = imageDialog}
  {#if d.kind === "crop"}
    <CropDialog
      doc={docId}
      attrs={d.attrs}
      natural={d.facts}
      onapply={(c) => (logAction("Crop image"), editImage(d.id, c))}
      onclose={() => (imageDialog = null)}
    />
  {:else if d.kind === "adjust"}
    <AdjustDialog
      doc={docId}
      attrs={d.attrs}
      onapply={(adjust) => (logAction("Adjust image"), editImage(d.id, { adjust }))}
      onclose={() => (imageDialog = null)}
    />
  {:else if d.kind === "annotate"}
    <AnnotateDialog
      doc={docId}
      attrs={d.attrs}
      onapply={(overlay) => (logAction("Annotate image"), editImage(d.id, { overlay } as Partial<ImageAttrs>))}
      onclose={() => (imageDialog = null)}
    />
  {:else}
    <ReduceDialog
      doc={docId}
      attrs={d.attrs}
      storedBytes={d.facts?.bytes ?? null}
      {bytes}
      onapply={(v) => (logAction("Reduce image"), editImage(d.id, afterReduce(d.attrs, v)))}
      onclose={() => (imageDialog = null)}
    />
  {/if}
{/if}

{#if cropChoice}
  {@const c = cropChoice}
  <Modal title="The new image has another size" onclose={() => c.resolve(null)} width={480}>
    <p>It's {c.to[0]} × {c.to[1]} px; the one in the document is {c.from[0]} × {c.from[1]} px. Its crop can be scaled to the new size, or dropped to show all of it.</p>
    {#snippet footer()}
      <button onclick={() => c.resolve(null)}>Cancel</button>
      <button onclick={() => c.resolve("reset")}>Show all of it</button>
      <button class="primary" onclick={() => c.resolve("scale")}>Scale the crop</button>
    {/snippet}
  </Modal>
{/if}

{#if askImages}
  {@const a = askImages}
  <Modal title={a.items.length === 1 ? "Reduce this large image?" : `Reduce ${a.items.length} large images?`} onclose={() => a.resolve(null)} width={520}>
    <ul class="ask-images">
      {#each a.items as it (it.token)}
        <li>
          <strong>{it.name || "Pasted image"}</strong>: {it.px[0]} × {it.px[1]} px, {bytes(it.bytes)}
          → {it.reducedPx[0]} × {it.reducedPx[1]} px, {bytes(it.reducedBytes)}
        </li>
      {/each}
    </ul>
    <p class="small muted">Only the version you choose is stored. Settings → Images sets what happens next time.</p>
    {#snippet footer()}
      <button onclick={() => a.resolve(null)}>Cancel</button>
      <button onclick={() => a.resolve(false)}>Keep original</button>
      <button class="primary" onclick={() => a.resolve(true)}>Reduce</button>
    {/snippet}
  </Modal>
{/if}

{#if editable}
  <!-- A grid: a label, then six equal columns, then the move buttons. Row 1 inserts blocks,
       row 2 opens the reference panel's tabs, row 3 formats text; ↑ and ↓ are stacked in the
       last column, together as tall as the three rows. -->
  <div class="tools" role="toolbar" aria-label="Insert and reference" bind:this={toolsEl}>
    <span class="small muted label">Insert</span>
    <button onclick={() => (logAction("Insert text"), insert(newParagraph()))} title="Text paragraph">Text</button>
    <button onclick={() => (logAction("Insert heading"), insert(newHeading(2)))} title="Heading (type ## then space)">Heading</button>
    <button onclick={() => (logAction("Insert calc"), insert(newCalc()))} title={keys("Calculation (⌘E, or type = then space)")}>Calc</button>
    <button onclick={() => (logAction("Insert Python"), insert(newCode("python")))} title={keys("Python cell (⌘⌥P); not run yet")}>Python</button>
    <button onclick={() => (logAction("Insert image"), void chooseImages())} title={keys("Image from a file (⌘⇧I); or paste one, or drop files here")}>Image</button>
    <button onclick={() => (logAction("Insert page break"), run(insertPageBreak))} title={keys("Page break: the report starts a new page here (⌘⇧↵, or type \\pagebreak)")}>Page break</button>
    <span class="small muted label">Reference</span>
    {#if onfunctions}
      <button onclick={onfunctions} title={keys("Functions, operators and constants (⌘⇧F)")}>Functions</button>
    {/if}
    {#if onunits}
      <button onclick={onunits} title={keys("Units: lengths, forces, pressures… (⌘⇧U)")}>Units</button>
    {/if}
    {#if ontemplates}
      <button onclick={ontemplates} title={keys("Templates and snippets: insert a checked calculation, or save cells as a snippet (⌘⇧T)")}>Templates</button>
    {/if}
    {#if ontables}
      <button onclick={ontables} title={keys(`Tables of standard parts: screws, nuts, washers, bolt grades, pipe, shapes; insert a size's values (⌘⇧L)`)}>Tables</button>
    {/if}
    {#if onconstants}
      <button onclick={onconstants} title={keys("Physical constants (CODATA): insert one as a calc with its source and uncertainty (⌘⇧K)")}>Constants</button>
    {/if}
    {#if onmaterials}
      <button onclick={onmaterials} title={keys("Materials: insert a material's properties and curves as calcs with their sources (⌘⇧M)")}>Materials</button>
    {/if}
    <div class="move">
      <button onclick={() => (logAction("Move block up"), run(moveBlock(-1)))} title={keys("Move block up (⌥↑)")} aria-label="Move block up">↑</button>
      <button onclick={() => (logAction("Move block down"), run(moveBlock(1)))} title={keys("Move block down (⌥↓)")} aria-label="Move block down">↓</button>
    </div>
    <!-- Row 3: text formatting, for those who don't type Markdown. Six cells as above: the
         style menu, then pairs of half-width buttons. Off outside prose text. -->
    <span class="small muted label">Format</span>
    <select class="style" aria-label="Text style" disabled={!fmt.canStyle} value={fmt.level ?? 0}
      title={keys("Text or a heading (⌘⌥0 to ⌘⌥6, or type # then space)")}
      onchange={(e) => format(`style ${e.currentTarget.value}`, setStyle(Number(e.currentTarget.value)))}>
      <option value={0}>Text</option>
      {#each [1, 2, 3, 4, 5, 6] as l (l)}<option value={l}>Heading {l}</option>{/each}
    </select>
    <div class="pair">
      <button class="glyph" class:on={fmt.marks.strong} disabled={!fmt.text} aria-pressed={fmt.marks.strong} aria-label="Bold" onmousedown={keepFocus}
        onclick={() => format("bold", toggleFormat("strong"))} title={keys("Bold (⌘B, or type **bold**)")}><b>B</b></button>
      <button class="glyph" class:on={fmt.marks.em} disabled={!fmt.text} aria-pressed={fmt.marks.em} aria-label="Italic" onmousedown={keepFocus}
        onclick={() => format("italic", toggleFormat("em"))} title={keys("Italic (⌘I, or type *italic*)")}><i>I</i></button>
    </div>
    <div class="pair">
      <button class="glyph" class:on={fmt.marks.sub} disabled={!fmt.text} aria-pressed={fmt.marks.sub} aria-label="Subscript" onmousedown={keepFocus}
        onclick={() => format("subscript", toggleFormat("sub"))} title="Subscript, as in H₂O">x<sub>2</sub></button>
      <button class="glyph" class:on={fmt.marks.sup} disabled={!fmt.text} aria-pressed={fmt.marks.sup} aria-label="Superscript" onmousedown={keepFocus}
        onclick={() => format("superscript", toggleFormat("sup"))} title="Superscript, as in m²">x<sup>2</sup></button>
    </div>
    <div class="pair">
      <button class="glyph mono" class:on={fmt.marks.code} disabled={!fmt.text} aria-pressed={fmt.marks.code} aria-label="Code" onmousedown={keepFocus}
        onclick={() => format("code", toggleFormat("code"))} title={keys("Code: a name or value as typed (⌘`, or type `code`)")}>&lt;&gt;</button>
      <button class="glyph" class:on={fmt.link != null || linkForm != null} disabled={!fmt.text} aria-pressed={fmt.link != null} aria-label="Link" onmousedown={keepFocus}
        onclick={openLink} title={fmt.link ? `Link to ${fmt.link}: change or remove it` : "Link the selected text to a web or email address (or type [text](https://…))"}>
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M6.5 9.5a3 3 0 0 0 4.2 0l2.3-2.3a3 3 0 0 0-4.2-4.2L7.6 4.2M9.5 6.5a3 3 0 0 0-4.2 0L3 8.8A3 3 0 0 0 7.2 13l1.2-1.2" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>
      </button>
    </div>
    <div class="pair">
      <button class="glyph" class:on={fmt.list === "bullet_list"} disabled={!fmt.text} aria-pressed={fmt.list === "bullet_list"} aria-label="Bulleted list" onmousedown={keepFocus}
        onclick={() => format("bulleted list", toggleList("bullet_list"))} title={keys("Bulleted list (⌘⇧8, or type - then space)")}>
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><g fill="currentColor"><circle cx="2.5" cy="4" r="1.3"/><circle cx="2.5" cy="8" r="1.3"/><circle cx="2.5" cy="12" r="1.3"/><rect x="6" y="3.25" width="9" height="1.5" rx=".75"/><rect x="6" y="7.25" width="9" height="1.5" rx=".75"/><rect x="6" y="11.25" width="9" height="1.5" rx=".75"/></g></svg>
      </button>
      <button class="glyph" class:on={fmt.list === "ordered_list"} disabled={!fmt.text} aria-pressed={fmt.list === "ordered_list"} aria-label="Numbered list" onmousedown={keepFocus}
        onclick={() => format("numbered list", toggleList("ordered_list"))} title={keys("Numbered list (⌘⇧7, or type 1. then space)")}>
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><g fill="currentColor"><text x="0" y="5.6" font-size="5.2" font-family="sans-serif">1</text><text x="0" y="9.7" font-size="5.2" font-family="sans-serif">2</text><text x="0" y="13.8" font-size="5.2" font-family="sans-serif">3</text><rect x="6" y="3.25" width="9" height="1.5" rx=".75"/><rect x="6" y="7.25" width="9" height="1.5" rx=".75"/><rect x="6" y="11.25" width="9" height="1.5" rx=".75"/></g></svg>
      </button>
    </div>
    <div class="pair">
      <button class="glyph" class:on={fmt.quote} disabled={!fmt.text} aria-pressed={fmt.quote} aria-label="Quote" onmousedown={keepFocus}
        onclick={() => format("quote", toggleQuote)} title="Quote: an indented passage (or type > then space)">&ldquo;</button>
      <button class="glyph" aria-label="Horizontal rule" onmousedown={keepFocus}
        onclick={() => format("rule", insertRule)} title="A horizontal rule after this block (or type --- on an empty line)">&mdash;</button>
    </div>
    {#if linkForm}
      <form class="link" onsubmit={(e) => (e.preventDefault(), applyLink())}>
        <input bind:this={linkInput} type="text" inputmode="url" spellcheck="false" placeholder="https://example.com or name@example.com" aria-label="Link address"
          bind:value={linkForm.href} oninput={() => linkForm && (linkForm.error = null)}
          onkeydown={(e) => e.key === "Escape" && (e.preventDefault(), (linkForm = null), view?.focus())} />
        <button type="submit" class="primary">{linkForm.had ? "Change" : "Link"}</button>
        {#if linkForm.had}<button type="button" onclick={() => applyLink(true)}>Remove</button>{/if}
        <button type="button" onclick={() => ((linkForm = null), view?.focus())}>Cancel</button>
        {#if linkForm.error}<span class="small err">{linkForm.error}</span>{/if}
      </form>
    {/if}
  </div>
{/if}
{#if findOpen}
  <div class="findwrap" style="top: calc(var(--bar-h, 0px) + {editable ? toolsH : 0}px)">
    <div class="findbox">
      <FindBar bind:this={findBar} {find} bind:query={findQuery} bind:replacement={findReplacement} bind:replaceOpen={findReplaceOpen}
        {editable} scopeLabel={findScopeLabel} busy={findBusy} error={findError} truncated={findTruncated} onsearch={search}
        onreplacement={() => findQuery.regex && scheduleRegex()} onstep={stepFind} onreplace={replaceOne}
        onreplaceall={() => void replaceAll()} onwiden={() => ((findScope = null), search())} onclose={closeFind} />
    </div>
  </div>
{/if}
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="wrap" bind:this={wrap} onmousemove={hover} onmouseleave={unhover}>
  {#if editable && hovered}
    <div class="handle" style="top: {hovered.top}px">
      <button class="grip" title="Block actions" aria-haspopup="menu" aria-expanded={menu} onclick={() => (menu = !menu)}>
        {hovered.label}
      </button>
      {#if menu}
        <div class="menu" role="menu">
          <button role="menuitem" onclick={() => act("text")}>Add text below</button>
          <button role="menuitem" onclick={() => act("calc")}>Add calc below</button>
          <button role="menuitem" onclick={() => act("python")}>Add Python below</button>
          <hr />
          <button role="menuitem" onclick={() => act("up")}>Move up <kbd>{keys("⌥↑")}</kbd></button>
          <button role="menuitem" onclick={() => act("down")}>Move down <kbd>{keys("⌥↓")}</kbd></button>
          <hr />
          <button role="menuitem" class="danger-text" onclick={() => act("delete")}>Delete</button>
        </div>
      {/if}
    </div>
  {/if}
  <div class="editor" class:readonly={!editable} bind:this={host}></div>
</div>

<svelte:window
  onresize={() => findOpen && measureTools()}
  onkeydown={(e) => {
    if (e.key === "Escape") menu = false;
    findKeys(e);
  }}
  onmousedown={(e) => {
    // A click anywhere outside the block handle closes its menu.
    if (menu && !(e.target as HTMLElement).closest?.(".handle")) {
      menu = false;
      hovered = null;
    }
  }}
/>

<style>
  /* The wrap reaches into the page's left margin, where the handle sits, so the hover area
     is continuous from the text to the handle. */
  /* The find bar floats at the top right of the page, under the toolbar, and stays there. */
  .findwrap { position: sticky; z-index: 9; height: 0; }
  .findbox { position: absolute; right: 0; top: 6px; width: min(440px, 100%); }
  .editor :global(.find-hit) { background: color-mix(in srgb, var(--accent) 28%, transparent); border-radius: 2px; }
  .editor :global(.find-hit.find-now) { background: color-mix(in srgb, var(--accent) 65%, transparent); outline: 1px solid var(--accent); }
  .editor :global(.find-block) { box-shadow: inset 3px 0 0 color-mix(in srgb, var(--accent) 55%, transparent); }
  .editor :global(.find-block.find-now) { box-shadow: inset 3px 0 0 var(--accent), 0 0 0 1px var(--accent); }
  .wrap { position: relative; margin-left: calc(-1 * var(--gutter, 100px)); padding-left: var(--gutter, 100px); }
  .handle { position: absolute; left: calc(var(--gutter, 100px) - 92px); width: 84px; display: flex; justify-content: flex-end; z-index: 5; }
  .grip {
    font-size: 11px; padding: 1px 6px; color: var(--muted); background: none; border: 1px solid transparent;
    margin-top: 4px; white-space: nowrap; max-width: 84px; overflow: hidden; text-overflow: ellipsis;
  }
  .grip:hover, .grip[aria-expanded="true"] { border-color: var(--border); background: var(--panel); color: var(--text); }
  .menu {
    /* Opens rightward, over the page: leftward it would be clipped by the scrolling main area. */
    position: absolute; top: 26px; left: 0; min-width: 190px; display: grid; padding: 4px;
    background: var(--panel); border: 1px solid var(--border); border-radius: 8px;
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.14);
  }
  .menu button {
    border: none; background: none; text-align: left; padding: 5px 10px; border-radius: 5px;
    display: flex; justify-content: space-between; gap: 12px;
  }
  .menu button:hover { background: var(--sunken); }
  .menu hr { border: none; border-top: 1px solid var(--border); margin: 4px 0; width: 100%; }
  .menu kbd { font: 11px var(--mono); color: var(--muted); }
  .danger-text { color: var(--danger); }
  /* Sticky under the version bar (its height is --bar-h, set by App), spanning the page's
     padding so text never shows beside it. */
  .tools {
    display: grid; grid-template-columns: auto repeat(6, minmax(0, 112px)) minmax(0, 53px); gap: 6px; align-items: center;
    position: sticky; top: var(--bar-h, 0px); z-index: 8;
    margin: calc(-1 * var(--pad-t, 28px)) calc(-1 * var(--pad-r, 64px)) 8px calc(-1 * var(--pad-l, 104px));
    padding: 10px var(--pad-r, 64px) 10px var(--pad-l, 104px);
    background: var(--panel); border-bottom: 1px solid var(--border); border-radius: 6px 6px 0 0;
  }
  .tools button { padding: 3px 2px; font-size: 13px; width: 100%; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tools .label { grid-column: 1; padding-right: 4px; }
  .tools .pair { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
  .tools .move { grid-column: 8; grid-row: 1 / 4; align-self: stretch; display: flex; flex-direction: column; gap: 6px; }
  .tools .move button { flex: 1; font-size: 15px; }
  .tools .style { width: 100%; min-width: 0; font-size: 13px; padding: 2px 2px; }
  .tools .glyph { line-height: 1.25; min-height: 25px; text-align: center; }
  .tools .glyph svg { vertical-align: -2px; }
  .tools .glyph.mono { font-family: var(--mono); font-size: 12px; }
  .tools .glyph :global(sub), .tools .glyph :global(sup) { font-size: 9px; line-height: 0; }
  .tools button.on { background: color-mix(in srgb, var(--accent) 22%, var(--panel)); border-color: var(--accent); }
  .tools .link { grid-column: 2 / -1; display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  .tools .link input { flex: 1; min-width: 160px; font-size: 13px; }
  .tools .link button { width: auto; padding: 3px 10px; }
  .tools .err { color: var(--danger); flex-basis: 100%; }
  .editor :global(.ProseMirror) {
    outline: none; min-height: 50vh; font: var(--text-size, 15px)/1.6 var(--doc); padding: 4px 0 40vh;
    white-space: pre-wrap; word-wrap: break-word; color: var(--text);
  }
  .editor :global(:is(h1, h2, h3, h4, h5, h6)) { font-family: var(--sans); font-weight: 650; letter-spacing: -0.01em; line-height: 1.25; }
  .editor :global(math) { font-size: 1.08em; }
  .editor :global(.ProseMirror > *) { position: relative; }
  /* Open proposals (ADR-0016): a bar beside changed cells, a button where cells would be added. */
  .editor :global(.proposed) { box-shadow: -10px 0 0 -7px var(--accent); }
  .editor :global(.proposed::after) {
    content: attr(data-proposal); position: absolute; right: 0; top: -0.6em;
    font: 11px var(--sans); color: var(--accent); background: var(--accent-bg);
    border-radius: 8px; padding: 0 6px; pointer-events: none;
  }
  .editor :global(.proposed-insert) {
    display: block; width: 100%; text-align: left; margin: 4px 0; padding: 4px 8px;
    border: 1px dashed var(--accent); border-radius: 6px; background: var(--accent-bg);
    color: var(--accent); font: 12.5px var(--sans); cursor: pointer;
  }
  .editor :global(p) { margin: 0.35em 0; }
  .editor :global(:is(ul, ol)) { margin: 0.35em 0; padding-left: 1.6em; }
  .editor :global(li > p) { margin: 0.1em 0; }
  .editor :global(blockquote) { margin: 0.5em 0; padding: 0 0 0 0.9em; border-left: 3px solid var(--border); color: var(--muted); }
  .editor :global(hr) { border: none; border-top: 1px solid var(--border); margin: 1em 0; }
  .editor :global(hr.ProseMirror-selectednode) { border-top-color: var(--accent); }
  .editor :global(div.page-break) { position: relative; margin: 1.4em 0; border-top: 1.5px dashed var(--muted); text-align: center; height: 0; user-select: none; }
  .editor :global(div.page-break span) { position: relative; top: -0.75em; padding: 0 8px; background: var(--bg); color: var(--muted); font-size: 11px; letter-spacing: 0.04em; text-transform: uppercase; }
  .editor :global(div.page-break.ProseMirror-selectednode) { border-top-color: var(--accent); }

  /* Image blocks (ADR-0031): centred; the frame reserves the image's shape before it loads. */
  /* The figure's parts aren't text: no selection highlight over them, the app's own font. */
  .editor :global(figure.image-block) { margin: 1em 0; display: flex; flex-direction: column; align-items: center; gap: 4px; position: relative; user-select: none; -webkit-user-select: none; }
  .editor :global(figure.image-block :is(.image-alt, .image-tools button, .image-tools select, .image-info)) { font-family: var(--sans); }
  .editor :global(figure.image-block input) { user-select: text; -webkit-user-select: text; }
  .editor :global(figure.image-block ::selection) { background: transparent; }
  .editor :global(figure.image-block input::selection) { background: var(--selection, rgb(80 130 220 / 0.35)); }
  .editor :global(.image-frame) { position: relative; max-width: 100%; background: var(--surface, rgb(127 127 127 / 0.08)); border-radius: 3px; }
  .editor :global(.image-frame img) { display: block; width: 100%; height: 100%; object-fit: contain; user-select: none; }
  .editor :global(.image-overlay) { position: absolute; inset: 0; pointer-events: none; }
  .editor :global(div.image-row) { display: flex; justify-content: space-between; align-items: flex-start; gap: 0; margin: 1em 0; }
  .editor :global(div.image-row > figure.image-block) { width: var(--w, 49%); flex: none; margin: 0; }
  .editor :global(div.image-row .image-frame) { width: 100% !important; }
  .editor :global(.image-overlay svg) { display: block; width: 100%; height: 100%; }
  .editor :global(.image-missing) { display: none; position: absolute; inset: 0; place-items: center; color: var(--muted); font-size: 12px; border: 1px dashed var(--border); }
  .editor :global(figure.is-missing .image-missing) { display: grid; }
  .editor :global(figure.is-missing img) { visibility: hidden; }
  .editor :global(.image-resize) { position: absolute; top: 0; right: -5px; width: 10px; height: 100%; cursor: ew-resize; display: none; }
  .editor :global(figure.ProseMirror-selectednode:not(.readonly) .image-resize) { display: block; }
  .editor :global(figure.ProseMirror-selectednode .image-frame) { outline: 2px solid var(--accent); outline-offset: 2px; }
  .editor :global(figure[data-width]::after) { content: attr(data-width); position: absolute; top: 4px; right: 4px; font-size: 11px; padding: 1px 5px; background: var(--bg); border: 1px solid var(--border); border-radius: 3px; }
  .editor :global(figcaption) { width: 100%; text-align: center; }
  .editor :global(.image-caption) { width: 100%; text-align: center; border: none; background: none; font: inherit; font-size: 0.92em; color: var(--muted); padding: 2px 4px; }
  .editor :global(.image-caption:focus) { outline: 1px solid var(--border); color: var(--fg); }
  .editor :global(figure.no-caption:not(.ProseMirror-selectednode) figcaption) { display: none; }
  .editor :global(figure.readonly .image-caption) { pointer-events: none; }
  .editor :global(.image-tools), .editor :global(.image-info), .editor :global(.image-alt) { display: none; }
  .editor :global(figure.ProseMirror-selectednode:not(.readonly) .image-tools) { display: flex; gap: 4px; flex-wrap: wrap; justify-content: center; }
  .editor :global(figure.ProseMirror-selectednode .image-info) { display: block; font-size: 11.5px; color: var(--muted); text-align: center; }
  .editor :global(.image-info.soft) { color: var(--warn, #b26b00); }
  .editor :global(figure.ProseMirror-selectednode:not(.readonly) .image-alt) { display: block; width: min(420px, 100%); font-size: 12px; }
  .editor :global(.image-tools :is(button, select)) { font-size: 12px; padding: 1px 8px; }
  .ask-images { margin: 4px 0 8px; padding-left: 18px; font-size: 13px; }
  .editor :global(a[href]) { color: var(--accent); text-decoration: underline; text-underline-offset: 2px; cursor: text; }
  /* The standard HTML heading scale, relative to the text size. */
  .editor :global(h1) { font-size: 2em; margin: 0.5em 0 0.3em; }
  .editor :global(h2) { font-size: 1.5em; margin: 0.8em 0 0.3em; }
  .editor :global(h3) { font-size: 1.17em; margin: 0.9em 0 0.25em; }
  .editor :global(h4) { font-size: 1em; margin: 0.9em 0 0.2em; }
  .editor :global(h5) { font-size: 0.83em; margin: 0.9em 0 0.2em; }
  .editor :global(h6) { font-size: 0.67em; margin: 0.9em 0 0.2em; text-transform: uppercase; letter-spacing: 0.04em; }
  .editor :global(.placeholder::before) {
    content: attr(data-placeholder); color: var(--muted); position: absolute; pointer-events: none;
  }
  .editor :global(.calc-cell) {
    margin: 0.25em -9px; padding: 2px 8px; border-radius: 6px; border: 1px solid transparent;
    font-size: var(--calc-size, 15px);
  }
  .editor :global(.calc-cell:hover) { background: var(--sunken); }
  .editor :global(.calc-cell.selected) { border-color: var(--select-border); background: var(--select); }
  .editor :global(.calc-cell.editing) { border-color: var(--accent); background: var(--panel); }
  .editor :global(.calc-display) { cursor: text; min-height: 1.6em; position: relative; display: flex; align-items: center; gap: 8px; }
  /* A chart takes a row of its own; the formula keeps sharing the first with its description. */
  .editor :global(.calc-display.has-chart) { flex-wrap: wrap; }
  .editor :global(.calc-display.has-chart > .calc-math) { flex: 1 1 0; min-width: 0; }
  .editor :global(.calc-math) { overflow-x: auto; overflow-y: hidden; }
  .editor :global(.calc-display.has-error) { box-shadow: inset 3px 0 0 var(--danger); padding-left: 8px; margin-left: -8px; }
  .editor :global(.calc-lint) {
    flex: none; width: 18px; height: 18px; border-radius: 50%; font: 700 11px/18px var(--sans); text-align: center;
    color: var(--warn); background: var(--warn-bg); cursor: help;
  }
  .editor.readonly :global(.calc-display) { cursor: default; }
  .editor :global(.calc-display math) { margin: 0.2em 0; text-align: left; display: block; }
  .editor :global(.calc-input) {
    width: 100%; resize: none; font: 0.93em/1.5 var(--mono); color: var(--text);
    background: var(--sunken); border: 1px solid var(--border); border-radius: 4px; padding: 6px 8px;
  }
  .editor :global(.calc-preview) { min-height: 1.6em; padding: 2px 0 4px; }
  /* Room under wide math for its horizontal scroll bar, which macOS draws over the content's
     bottom edge: without it the bar sat on the description box (the owner's report). */
  .editor :global(.calc-preview .calc-math) { padding-bottom: 12px; }
  .editor :global(.calc-hint) { font-size: 11px; color: var(--muted); }
  /* ADR-0052: the backslash completion's popup (on document.body, at the caret). */
  :global(.symbol-popup) {
    position: fixed; z-index: 1000; min-width: 220px; max-width: 360px; max-height: 260px; overflow: auto;
    background: var(--bg); color: var(--text); border: 1px solid var(--border); border-radius: 6px;
    box-shadow: 0 6px 18px rgb(0 0 0 / 0.18); padding: 3px 0; font: 13px var(--sans);
  }
  :global(.symbol-row) { display: grid; grid-template-columns: 2.2em auto 1fr; gap: 8px; align-items: baseline; padding: 2px 10px; cursor: pointer; }
  :global(.symbol-row.on) { background: color-mix(in srgb, var(--accent) 18%, var(--bg)); }
  :global(.symbol-row.text-only) { opacity: 0.6; }
  :global(.symbol-char) { font-size: 15px; text-align: center; }
  :global(.symbol-row code) { font: 12px var(--mono); }
  :global(.symbol-note) { font-size: 11px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* A calc's chart (ADR-0050): the theme's colours; series in six distinct hues. */
  /* Its own row under the formula and description, the editor's full width (it shared their
     row and was squeezed: the owner's report); the text is sized in the chart's 600-unit box. */
  .editor :global(.calc-chart) { display: block; flex: 0 0 100%; width: 100%; max-width: 820px; margin: 6px 0 2px; cursor: crosshair; }
  .editor :global(.calc-chart svg) { display: block; width: 100%; height: auto; font: 13px var(--sans, Inter, sans-serif); }
  .editor :global(.calc-chart .axis-title) { font-size: 14px; }
  .editor :global(.calc-chart .grid) { stroke: color-mix(in srgb, var(--border) 70%, transparent); stroke-width: 1; }
  .editor :global(.calc-chart .frame) { fill: none; stroke: var(--muted); stroke-width: 1; }
  .editor :global(.calc-chart .zero) { stroke: var(--muted); stroke-width: 1; }
  .editor :global(.calc-chart .tick) { fill: var(--muted); }
  .editor :global(.calc-chart .axis-title), .editor :global(.calc-chart .legend text) { fill: var(--text); }
  .editor :global(.calc-chart .series path) { fill: none; stroke-width: 1.8; stroke-linejoin: round; }
  .editor :global(.calc-chart .s0) { stroke: #2f6fb0; fill: #2f6fb0; }
  .editor :global(.calc-chart .s1) { stroke: #d9480f; fill: #d9480f; }
  .editor :global(.calc-chart .s2) { stroke: #2e8b57; fill: #2e8b57; }
  .editor :global(.calc-chart .s3) { stroke: #8e44ad; fill: #8e44ad; }
  .editor :global(.calc-chart .s4) { stroke: #b7791f; fill: #b7791f; }
  .editor :global(.calc-chart .s5) { stroke: #0e7490; fill: #0e7490; }
  .editor :global(.calc-chart .series path) { fill: none; }
  .editor :global(.calc-chart .legend line) { stroke-width: 1.8; }
  .editor :global(.calc-chart .legend text) { stroke: none; }
  .editor :global(.calc-chart .probe line) { stroke: var(--muted); stroke-dasharray: 3 3; }
  .editor :global(.calc-chart .probe circle) { stroke: var(--bg); stroke-width: 1.5; }
  .editor :global(.calc-chart .tools line) { stroke-width: 1.3; stroke-dasharray: 6 3; }
  .editor :global(.chart-tools) { display: flex; flex-wrap: wrap; gap: 6px; padding: 4px 0 0 64px; }
  .editor :global(.chart-tools button), .editor :global(.calc-chart .chart-reset) { font: 12px var(--sans, Inter, sans-serif); padding: 1px 8px; }
  .editor :global(.chart-tools button[aria-pressed="true"]) { background: color-mix(in srgb, var(--accent) 18%, transparent); border-color: var(--accent); }
  .editor :global(.calc-chart .selection) { fill: color-mix(in srgb, var(--accent) 16%, transparent); stroke: var(--accent); stroke-width: 1; }
  .editor :global(.calc-chart .chart-reset) { font-size: 12px; padding: 1px 8px; margin-left: 64px; }
  .editor :global(.chart-readout) { font: 12px var(--mono); color: var(--muted); min-height: 1.4em; padding: 2px 0 0 64px; white-space: pre-wrap; }
  .editor :global(.calc-desc) {
    margin-left: auto; padding-left: 16px; flex: 0 1 auto; max-width: 45%; text-align: right;
    font: italic 0.93em/1.35 var(--doc); color: var(--muted);
  }
  .editor :global(.calc-desc-input) {
    width: 100%; margin: 2px 0 4px; font: italic 0.93em var(--doc); color: var(--text);
    background: var(--sunken); border: 1px solid var(--border); border-radius: 4px; padding: 4px 8px;
  }
  .editor :global(.calc-source) { font: 0.93em var(--mono); color: var(--code); }
  .editor :global(.calc-source.pending) { color: var(--muted); }
  .editor :global(.calc-error) { color: var(--danger); font: 0.83em var(--sans); }
  .editor :global(.calc-written-out) { font: 0.83em var(--sans); }
  .editor :global(.calc-written-out code) { white-space: pre-wrap; }
  .editor :global(.code-wrap) {
    margin: 0.5em 0; border: 1px solid var(--border); border-radius: 6px; background: var(--sunken);
    font-size: var(--code-size, 13px);
  }
  .editor :global(.code-wrap[data-state="running"]),
  .editor :global(.code-wrap[data-state="starting"]) { border-color: var(--accent); }
  .editor :global(.code-wrap[data-state="error"]) { border-color: var(--danger); }
  .editor :global(.code-head) {
    display: flex; align-items: center; gap: 8px; padding: 3px 6px 0 12px; font: 11.5px var(--sans);
    color: var(--muted); user-select: none;
  }
  .editor :global(.code-state.running), .editor :global(.code-state.queued) { color: var(--accent); }
  .editor :global(.code-state.error) { color: var(--danger); }
  .editor :global(.code-state.edited), .editor :global(.code-state.untrusted), .editor :global(.code-state.no_python) { color: var(--warn); }
  .editor :global(.code-stored) {
    font-size: 11px; padding: 0 6px; border-radius: 8px; background: var(--sunken); white-space: nowrap;
    overflow: hidden; text-overflow: ellipsis; min-width: 0;
  }
  .editor :global(.code-stored.elsewhere) { color: var(--warn); }
  .editor :global(.code-run) {
    margin-left: auto; font-size: 11.5px; padding: 1px 8px; border-radius: 4px; background: var(--panel);
  }
  .editor :global(pre.code-cell) {
    font: 1em/1.5 var(--mono); margin: 0; padding: 4px 12px 10px; white-space: pre-wrap; background: none;
  }
  .editor :global(.code-out) {
    display: none; padding: 8px 12px 10px; border-top: 1px solid var(--border); background: var(--panel);
    border-radius: 0 0 6px 6px; font: 1em var(--sans); overflow-x: auto;
  }
  .editor :global(.code-wrap.has-output .code-out) { display: grid; gap: 8px; }
  .editor :global(.code-wrap.stale .code-out) { opacity: 0.55; }
  .editor :global(.code-figure) { display: block; background: white; border-radius: 4px; }
  /* The fixed output containers lay out as if their children were the grid's own. */
  .editor :global(.code-out-note), .editor :global(.code-outputs), .editor :global(.code-out-rest) { display: contents; }
  .editor :global(.code-plot) { display: grid; gap: 2px; min-width: 0; }
  .editor :global(.code-keep) { position: relative; min-width: 0; }
  .editor :global(.code-keep-button) { position: absolute; top: 6px; right: 6px; font-family: var(--sans); font-size: 11.5px; padding: 2px 8px; opacity: 0; transition: opacity 0.12s; }
  .editor :global(.code-keep:hover .code-keep-button), .editor :global(.code-keep-button:focus-visible) { opacity: 1; }
  .editor :global(.code-plot iframe.figure-frame) { width: 100%; height: 384px; border: 0; background: transparent; display: block; }
  .editor :global(.code-plot-summary) { color: var(--muted); font-size: 0.85em; }
  .editor :global(.code-out pre) { margin: 0; font: 0.96em/1.45 var(--mono); white-space: pre-wrap; }
  .editor :global(.code-stderr) { color: var(--warn); }
  .editor :global(.code-error) { color: var(--danger); }
  .editor :global(.code-tb) { color: var(--danger); opacity: 0.85; margin-top: 4px !important; }
  .editor :global(.code-note) { color: var(--muted); font-style: italic; }
  .editor :global(.code-defs) { display: flex; flex-wrap: wrap; gap: 4px 14px; color: var(--muted); font: 0.92em var(--mono); }
  .editor :global(.code-def b) { color: var(--text); font-weight: 600; }
  .editor :global(.code-table) { overflow-x: auto; }
  .editor :global(.code-table table) { border-collapse: collapse; font: 0.96em var(--mono); }
  .editor :global(.code-table th), .editor :global(.code-table td) {
    border-bottom: 1px solid var(--border); padding: 2px 10px; text-align: right; white-space: nowrap;
  }
  .editor :global(.code-table th) { color: var(--muted); font-weight: 600; }
  .editor :global(.code-table td.null) { color: var(--muted); }
  .editor :global(.code-more) { color: var(--muted); font-size: 0.92em; margin-top: 4px; }
  .editor :global(.calc-waiting) { color: var(--muted); font: italic 0.83em var(--sans); }
  .editor :global(.raw-cell) {
    background: var(--sunken); border-radius: 6px; padding: 6px 12px; margin: 0.4em 0;
  }
  .editor :global(.raw-cell .kind) { font-size: 11px; color: var(--muted); }
  .editor :global(.raw-cell pre) { margin: 0; font: var(--code-size, 13px) var(--mono); white-space: pre-wrap; }
  .editor :global(.ProseMirror-selectednode) { outline: 2px solid var(--select-border); }
  .editor :global(.ProseMirror-gapcursor) { display: none; position: absolute; }
  .editor :global(.ProseMirror-focused .ProseMirror-gapcursor) { display: block; }
  .editor :global(.ProseMirror-gapcursor::after) {
    content: ""; display: block; position: absolute; top: -2px; width: 20px;
    border-top: 1px solid var(--text); animation: gapblink 1.1s steps(2, start) infinite;
  }
  @keyframes gapblink { to { visibility: hidden; } }
</style>
