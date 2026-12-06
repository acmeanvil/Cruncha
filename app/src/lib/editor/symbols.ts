// SPDX-License-Identifier: GPL-3.0-or-later
// Backslash completion (ADR-0052 §1), as in Julia and Jupyter: `\alpha` then Tab gives α, `\α`
// then Tab gives `\alpha`. After `\` and one character a popup lists the matches; while it is
// open Tab, Enter (or a click) takes the highlighted one, ↑/↓ move and Esc closes it. Without a
// backslash name before the caret every key keeps its meaning. Space never converts.
//
// The table is `cruncha_lang::symbols`, served by the `symbol_table` command; `loadSymbols`
// fetches it once and the editor starts it when it opens. Fields (the calc source and its
// description) use `FieldCompletion`; prose uses `symbolPlugin`.
import { Plugin, PluginKey, type EditorState } from "prosemirror-state";
import type { EditorView } from "prosemirror-view";
import { api, type SymbolEntry } from "../api";
import { schema } from "./schema";

let table: SymbolEntry[] = [];
let loading: Promise<void> | null = null;

/** Use this table (tests; the app loads it with `loadSymbols`). */
export function setSymbols(t: SymbolEntry[]) {
  table = t;
}

export function symbolTable(): SymbolEntry[] {
  return table;
}

/** Fetch the table once. A failure is retried next time. */
export function loadSymbols(): Promise<void> {
  loading ??= Promise.resolve()
    .then(() => api.symbolTable())
    .then((t) => setSymbols(Array.isArray(t) ? t : []))
    .catch(() => {
      loading = null;
    });
  return loading;
}

/** A backslash name ending at the caret: where its `\` is and what follows it. */
export function nameBefore(text: string, caret: number): { start: number; query: string } | null {
  const before = text.slice(0, caret);
  const start = before.lastIndexOf("\\");
  if (start < 0) return null;
  const query = before.slice(start + 1);
  if (query === "" || query.length > 24 || /\s/.test(query)) return null;
  return { start, query };
}

export interface Completion {
  entry: SymbolEntry;
  /** What replaces `\query`: the symbol, or `\name` for a reverse lookup. */
  insert: string;
}

const LIMIT = 12;

/** The matches for `query`: a name exactly, then names that start with it (case first as
 *  typed), then names that contain it; or, when it is a symbol's text, that symbol's names. */
export function completions(query: string, entries: SymbolEntry[] = table): Completion[] {
  const reverse = entries.filter((e) => e.text === query);
  if (reverse.length) return reverse.slice(0, LIMIT).map((entry) => ({ entry, insert: `\\${entry.name}` }));
  const lower = query.toLowerCase();
  const rank = (e: SymbolEntry) =>
    e.name === query ? 0 : e.name.startsWith(query) ? 1 : e.name.toLowerCase().startsWith(lower) ? 2 : e.name.toLowerCase().includes(lower) ? 3 : 9;
  return entries
    .map((entry, i) => ({ entry, r: rank(entry), i }))
    .filter((x) => x.r < 9)
    .sort((a, b) => a.r - b.r || a.entry.name.length - b.entry.name.length || a.i - b.i)
    .slice(0, LIMIT)
    .map(({ entry }) => ({ entry, insert: entry.text }));
}

/** The popup: one row per completion, the highlighted one marked. Kept on `document.body`,
 *  at fixed viewport coordinates; a press on it doesn't take the focus from the field. */
class Popup {
  el: HTMLDivElement;
  items: Completion[] = [];
  index = 0;
  constructor(private onPick: (c: Completion) => void, private forCalc: () => boolean) {
    this.el = document.createElement("div");
    this.el.className = "symbol-popup";
    this.el.setAttribute("role", "listbox");
    this.el.addEventListener("mousedown", (e) => {
      e.preventDefault();
      const row = (e.target as HTMLElement).closest<HTMLElement>("[data-i]");
      if (row) this.onPick(this.items[Number(row.dataset.i)]);
    });
  }
  get open() {
    return this.el.isConnected;
  }
  show(items: Completion[], at: { left: number; bottom: number }) {
    this.items = items;
    this.index = Math.min(this.index, items.length - 1);
    const calc = this.forCalc();
    this.el.replaceChildren(
      ...items.map((c, i) => {
        const row = document.createElement("div");
        row.className = "symbol-row" + (i === this.index ? " on" : "") + (calc && !c.entry.calc ? " text-only" : "");
        row.dataset.i = String(i);
        row.setAttribute("role", "option");
        row.setAttribute("aria-selected", String(i === this.index));
        const ch = document.createElement("span");
        ch.className = "symbol-char";
        ch.textContent = c.entry.text;
        const name = document.createElement("code");
        name.textContent = `\\${c.entry.name}`;
        const note = document.createElement("span");
        note.className = "symbol-note";
        note.textContent = calc && !c.entry.calc ? "text only" : c.entry.note;
        row.append(ch, name, note);
        return row;
      }),
    );
    this.el.style.left = `${Math.round(at.left)}px`;
    this.el.style.top = `${Math.round(at.bottom + 2)}px`;
    if (!this.open) document.body.append(this.el);
  }
  move(by: number) {
    if (!this.items.length) return;
    this.index = (this.index + by + this.items.length) % this.items.length;
    this.el.querySelectorAll(".symbol-row").forEach((r, i) => {
      r.classList.toggle("on", i === this.index);
      r.setAttribute("aria-selected", String(i === this.index));
    });
  }
  close() {
    this.el.remove();
    this.items = [];
    this.index = 0;
  }
}

/** Viewport coordinates under the caret of a textarea or input (a mirror element measures it). */
function caretCoords(field: HTMLTextAreaElement | HTMLInputElement, caret: number): { left: number; bottom: number } {
  const box = field.getBoundingClientRect();
  const style = getComputedStyle(field);
  const mirror = document.createElement("div");
  for (const p of ["fontFamily", "fontSize", "fontWeight", "letterSpacing", "lineHeight", "paddingLeft", "paddingTop", "borderLeftWidth", "borderTopWidth", "tabSize"] as const) {
    mirror.style[p] = style[p];
  }
  mirror.style.position = "absolute";
  mirror.style.visibility = "hidden";
  mirror.style.whiteSpace = field instanceof HTMLTextAreaElement ? "pre-wrap" : "pre";
  mirror.style.width = `${field.clientWidth}px`;
  mirror.textContent = field.value.slice(0, caret);
  const mark = document.createElement("span");
  mark.textContent = "​";
  mirror.append(mark);
  document.body.append(mirror);
  const lineHeight = parseFloat(style.lineHeight) || parseFloat(style.fontSize) * 1.3 || 16;
  const left = box.left + mark.offsetLeft - field.scrollLeft;
  const bottom = box.top + mark.offsetTop - field.scrollTop + lineHeight;
  mirror.remove();
  return { left: Number.isFinite(left) ? left : box.left, bottom: Number.isFinite(bottom) ? Math.min(bottom, box.bottom) : box.bottom };
}

/**
 * Completion in a textarea or an input. `keydown` returns true when it took the key (the
 * field's own handler then does nothing with it); `input` events refresh the popup.
 */
export class FieldCompletion {
  private popup: Popup;
  private onInput = () => this.update();
  private onBlur = () => this.popup.close();
  constructor(
    private field: HTMLTextAreaElement | HTMLInputElement,
    /** A calc's source: entries calcs don't read are marked "text only". */
    private calc = false,
  ) {
    this.popup = new Popup((c) => this.accept(c), () => this.calc);
    field.addEventListener("input", this.onInput);
    field.addEventListener("blur", this.onBlur);
  }

  get open() {
    return this.popup.open;
  }

  private current() {
    const caret = this.field.selectionStart ?? 0;
    if (caret !== this.field.selectionEnd) return null;
    const at = nameBefore(this.field.value, caret);
    return at ? { ...at, caret } : null;
  }

  /** Show, refresh or close the popup for what is before the caret. */
  update() {
    const at = this.current();
    const items = at ? completions(at.query) : [];
    if (!at || !items.length) return this.popup.close();
    this.popup.show(items, caretCoords(this.field, at.caret));
  }

  /** Replace `\query` with the completion, as typing would (an `input` event follows). */
  accept(c: Completion) {
    const at = this.current();
    this.popup.close();
    if (!at) return;
    const f = this.field;
    f.setRangeText(c.insert, at.start, at.caret, "end");
    f.dispatchEvent(new Event("input", { bubbles: true }));
  }

  keydown(e: KeyboardEvent): boolean {
    if (e.isComposing || e.metaKey || e.ctrlKey || e.altKey) return false;
    if (this.popup.open) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        this.popup.move(e.key === "ArrowDown" ? 1 : -1);
        return true;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        this.popup.close();
        return true;
      }
      // Enter takes the highlighted entry too, while the list is open.
      if (e.key === "Enter" && !e.shiftKey && this.popup.items.length) {
        e.preventDefault();
        this.accept(this.popup.items[this.popup.index] ?? this.popup.items[0]);
        return true;
      }
    }
    if (e.key === "Tab" && !e.shiftKey) {
      const at = this.current();
      const items = at ? completions(at.query) : [];
      if (!items.length) return false;
      e.preventDefault();
      this.accept(this.popup.open ? (this.popup.items[this.popup.index] ?? items[0]) : items[0]);
      return true;
    }
    return false;
  }

  destroy() {
    this.popup.close();
    this.field.removeEventListener("input", this.onInput);
    this.field.removeEventListener("blur", this.onBlur);
  }
}

const key = new PluginKey("symbols");

/** The backslash name before a collapsed cursor in a prose textblock (not code, not raw). */
function proseNameBefore(state: EditorState) {
  const { $from, empty } = state.selection;
  if (!empty || !$from.parent.isTextblock || $from.parent.type === schema.nodes.code_block || $from.parent.type.spec.code) return null;
  const text = $from.parent.textBetween(0, $from.parentOffset, undefined, "￼");
  const at = nameBefore(text, text.length);
  return at ? { from: $from.pos - (text.length - at.start), to: $from.pos, query: at.query } : null;
}

/** Backslash completion in prose (ADR-0052 §1). Put it before the keymaps: it takes Tab
 *  only with a name before the cursor, and ↑/↓/Esc only while its popup is open. */
export function symbolPlugin(): Plugin {
  let popup: Popup | null = null;
  let view: EditorView | null = null;
  const accept = (c: Completion) => {
    if (!view) return;
    const at = proseNameBefore(view.state);
    popup?.close();
    if (at) view.dispatch(view.state.tr.insertText(c.insert, at.from, at.to));
    view.focus();
  };
  return new Plugin({
    key,
    view(v) {
      view = v;
      if (!table.length) void loadSymbols();
      popup = new Popup(accept, () => false);
      return {
        update(v) {
          const at = v.hasFocus() ? proseNameBefore(v.state) : null;
          const items = at ? completions(at.query) : [];
          if (!at || !items.length) return popup?.close();
          let c: { left: number; bottom: number };
          try {
            c = v.coordsAtPos(at.to);
          } catch {
            c = v.dom.getBoundingClientRect(); // no layout (tests)
          }
          popup?.show(items, { left: c.left, bottom: c.bottom });
        },
        destroy() {
          popup?.close();
          view = popup = null;
        },
      };
    },
    props: {
      handleDOMEvents: {
        blur: () => {
          popup?.close();
          return false;
        },
      },
      handleKeyDown(v, e) {
        if (e.isComposing || e.metaKey || e.ctrlKey || e.altKey) return false;
        if (popup?.open) {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            popup.move(e.key === "ArrowDown" ? 1 : -1);
            return true;
          }
          if (e.key === "Escape") {
            popup.close();
            return true;
          }
          if (e.key === "Enter" && !e.shiftKey && popup.items.length) {
            accept(popup.items[popup.index] ?? popup.items[0]);
            return true;
          }
        }
        if (e.key === "Tab" && !e.shiftKey) {
          const at = proseNameBefore(v.state);
          const items = at ? completions(at.query) : [];
          if (!items.length) return false;
          accept(popup?.open ? (popup.items[popup.index] ?? items[0]) : items[0]);
          return true;
        }
        return false;
      },
    },
  });
}
