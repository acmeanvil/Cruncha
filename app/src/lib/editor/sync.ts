// SPDX-License-Identifier: GPL-3.0-or-later
// Saving: diff the editor's blocks against the committed cells and commit the difference as
// one version. A submitted calc commits at once; other edits after an idle pause (design 02
// §5.3: commit on submit or idle, never per keystroke).
import type { Node } from "prosemirror-model";
import { api, type Cell, type CellResult, type Change, type CommitView } from "../api";
import { cellToNode, isBlock, nodeToContent, signature, type CellContent } from "./cells";

/** Each block's cell content and signature, by node (ADR-0032 PERF-1). ProseMirror nodes are
 *  immutable, so a save serialises only the blocks that changed since the last one. */
const contentOf = new WeakMap<Node, { content: CellContent; sig: string }>();
function blockContent(node: Node): { content: CellContent; sig: string } {
  let hit = contentOf.get(node);
  if (!hit) {
    const content = nodeToContent(node);
    hit = { content, sig: signature(content) };
    contentOf.set(node, hit);
  }
  return hit;
}

export const IDLE_MS = 1500;

export type SaveStatus = "saved" | "pending" | "saving" | "error";

export interface SaveState {
  status: SaveStatus;
  error: string | null;
}

const KIND_LABEL: Record<string, string> = {
  prose: "text",
  calc: "calc",
  python: "Python",
  rust: "Rust",
  tex: "TeX",
};

/** A new block not worth a version yet: an empty paragraph or heading. Leaf blocks (image,
 *  rule, page break) have no content and are never empty. */
function isEmpty(c: CellContent) {
  if (c.kind === "prose") {
    try {
      const j = JSON.parse(c.source);
      return (j.type === "paragraph" || j.type === "heading") && (!j.content || j.content.length === 0);
    } catch {
      return false;
    }
  }
  return c.source.trim() === "";
}

function short(s: string, n = 48) {
  const one = s.replace(/\s+/g, " ").trim();
  return one.length > n ? one.slice(0, n - 1) + "…" : one;
}

/** A history message for a change set, e.g. "edit calc M = w L^2/8" or "edit 3 cells". */
export function describe(adds: CellContent[], edits: CellContent[], deletes: Cell[]): string {
  const total = adds.length + edits.length + deletes.length;
  const label = (k: string) => KIND_LABEL[k] ?? k;
  if (total === 1) {
    if (adds.length) return `add ${label(adds[0].kind)}${adds[0].kind === "calc" ? ` ${short(adds[0].source)}` : ""}`;
    if (edits.length) return `edit ${label(edits[0].kind)}${edits[0].kind === "calc" ? ` ${short(edits[0].source)}` : ""}`;
    return `delete ${label(deletes[0].kind)}${deletes[0].kind === "calc" ? ` ${short(deletes[0].source)}` : ""}`;
  }
  const parts: string[] = [];
  if (adds.length) parts.push(`add ${adds.length}`);
  if (edits.length) parts.push(`edit ${edits.length}`);
  if (deletes.length) parts.push(`delete ${deletes.length}`);
  return `${parts.join(", ")} cells`;
}

/** Where a save goes (ADR-0032 UI-1): the document the editor showed and the version its
 *  cells are from, fixed when they're loaded, never read from what is on screen when the
 *  commit is sent. The backend refuses a save based on a version its document didn't have. */
export interface SaveTarget {
  doc: string;
  version: number;
}

export class DocSync {
  /** Committed cells shown in the editor, by id. */
  private committed = new Map<string, Cell>();
  private sigs = new Map<string, string>();
  private timer: ReturnType<typeof setTimeout> | undefined;
  private chain: Promise<void> = Promise.resolve();
  private dirty = false;
  /** The next commit inserts a template (ADR-0014 §3): its new cells are Imported from it. */
  private importing: { source: string | null; message: string } | null = null;
  /** The document and version these edits belong to (`null`: nothing to save into, e.g. a
   *  past version). Each commit moves it to the version it made. */
  private target: SaveTarget | null = null;
  state: SaveState = { status: "saved", error: null };

  constructor(
    private getDoc: () => Node,
    private onCommitted: (v: CommitView, sources: Map<string, string>) => void,
    private onState: (s: SaveState) => void,
  ) {}

  /** The committed source of each cell (results are for these). */
  sources(): Map<string, string> {
    return new Map([...this.committed.values()].map((c) => [c.id, c.source]));
  }

  /** Start from these committed cells of `target` (the editor shows exactly these; for a kept
   *  editor state that may not be so: call [`recheck`] once the editor shows it). */
  load(cells: Cell[], target: SaveTarget | null) {
    clearTimeout(this.timer);
    this.committed = new Map(cells.filter(isBlock).map((c) => [c.id, c]));
    // Each cell's signature is the block the editor shows for it, not the stored cell: a block
    // this build shows differently from how it is stored (an older form of the JSON, defaults
    // added) is saved only when the user changes it (ADR-0032 UI-6).
    this.sigs = new Map([...this.committed.values()].map((c) => [c.id, signature(nodeToContent(cellToNode(c)))]));
    this.target = target;
    this.dirty = false;
    this.importing = null;
    this.set({ status: "saved", error: null });
  }

  /** The editor shows a kept state (a tab coming back): any edits in it that aren't committed
   *  are found and saved, never taken as saved (ADR-0032 UI-2). */
  recheck() {
    const { adds, edits, deletes } = this.diff();
    if (adds.length + edits.length + deletes.length) this.changed();
  }

  /** The committed cells, in document order (what the editor goes back to on a discard). */
  committedCells(): Cell[] {
    return [...this.committed.values()].sort((a, b) => (a.order_key < b.order_key ? -1 : a.order_key > b.order_key ? 1 : 0));
  }

  /** The editor has gone: no idle save fires after it (a save already sent finishes). */
  stop() {
    clearTimeout(this.timer);
  }

  /** Drop the edits not committed yet (the user chose to lose them). */
  discard() {
    clearTimeout(this.timer);
    this.dirty = false;
    this.importing = null;
    this.set({ status: "saved", error: null });
  }

  private set(s: SaveState) {
    this.state = s;
    this.onState(s);
  }

  /** The editor changed: commit after an idle pause. */
  changed() {
    this.dirty = true;
    if (this.state.status !== "saving") this.set({ status: "pending", error: this.state.error });
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.flush(), IDLE_MS);
  }

  /** Commit now (a submitted calc, Mod-S, switching versions, closing). Resolves to whether
   *  the edits made so far are committed: false when the commit failed (the state says why). */
  flush(): Promise<boolean> {
    clearTimeout(this.timer);
    const run = this.chain.then(() => this.commitOnce());
    this.chain = run;
    return run.then(() => this.state.status !== "error");
  }

  /** Insert cells from a template as one version of their own: pending edits are committed
   *  first, then `insert` runs and its new cells commit with `message`, provenance `source`.
   *  If the pending edits can't be committed nothing is inserted (they'd be stamped as the
   *  template's, ADR-0032 UI-12): this throws. `insert` returns false when it inserted nothing
   *  (the editor moved on meanwhile). */
  async insertAs(source: string, message: string, insert: () => boolean): Promise<boolean> {
    if (!(await this.flush())) throw new Error(`the latest edits aren't saved yet (${this.state.error})`);
    if (!insert()) return false;
    this.importing = { source, message };
    this.dirty = true;
    return this.flush();
  }

  /** Make an edit as one version of its own with its own message (Replace all, ADR-0045 §2):
   *  pending edits are committed first, then `edit` runs and commits as `message`. Throws if
   *  the pending edits can't be committed; `edit` returns false when it changed nothing. */
  async editAs(message: string, edit: () => boolean): Promise<boolean> {
    if (!(await this.flush())) throw new Error(`the latest edits aren't saved yet (${this.state.error})`);
    if (!edit()) return false;
    this.importing = { source: null, message };
    this.dirty = true;
    return this.flush();
  }

  private diff() {
    const doc = this.getDoc();
    const seen = new Set<string>();
    const adds: CellContent[] = [];
    const edits: CellContent[] = [];
    const sources = new Map<string, string>();
    doc.forEach((node) => {
      const { content: c, sig } = blockContent(node);
      if (!c.id || !c.order_key) return; // not yet given an identity
      seen.add(c.id);
      sources.set(c.id, c.source);
      const old = this.sigs.get(c.id);
      if (old === undefined) {
        if (!isEmpty(c)) adds.push(c); // a new, empty block isn't worth a version yet
      } else if (old !== sig) {
        edits.push(c);
      }
    });
    const deletes = [...this.committed.values()].filter((c) => !seen.has(c.id));
    return { adds, edits, deletes, sources };
  }

  private toCell(c: CellContent, imported: string | null = null): Cell {
    const prev = this.committed.get(c.id);
    const { from, ...content } = c;
    const origin = from ?? imported;
    return {
      parent_id: null,
      defines: [],
      reads: [],
      // A new cell pasted from a document, or inserted from a template, records where it came
      // from (ADR-0024, ADR-0014).
      provenance: origin ? { state: "imported", source: origin } : { state: "human" },
      modified_by: "",
      modified_at_us: 0,
      ...prev,
      ...content,
    };
  }

  private async commitOnce() {
    if (!this.dirty && this.state.status !== "error") return;
    this.dirty = false;
    const importing = this.importing;
    this.importing = null;
    const { adds, edits, deletes, sources } = this.diff();
    if (adds.length + edits.length + deletes.length === 0) {
      if (!this.dirty) this.set({ status: "saved", error: null });
      return;
    }
    const cells = [...adds.map((c) => this.toCell(c, importing?.source ?? null)), ...edits.map((c) => this.toCell(c))];
    const changes: Change[] = [
      ...cells.map((cell) => ({ op: "upsert" as const, cell })),
      ...deletes.map((c) => ({ op: "delete" as const, id: c.id })),
    ];
    this.set({ status: "saving", error: null });
    try {
      const target = this.target;
      if (!target) throw "this view isn't a document's latest version, so edits can't be saved";
      const v = await api.commit(changes, importing?.message ?? describe(adds, edits, deletes), target);
      // The next save builds on this one (a commit may add a maintenance version too).
      if (this.target === target) this.target = { doc: target.doc, version: v.info.version };
      for (const c of cells) {
        this.committed.set(c.id, c);
        this.sigs.set(c.id, signature(c));
      }
      for (const c of deletes) {
        this.committed.delete(c.id);
        this.sigs.delete(c.id);
      }
      this.onCommitted(v, sources);
      this.set({ status: this.dirty ? "pending" : "saved", error: null });
    } catch (e) {
      this.dirty = true;
      this.importing ??= importing; // a retry still commits the insert as imported
      this.set({ status: "error", error: String(e) });
    }
  }
}

export type { CellResult };
