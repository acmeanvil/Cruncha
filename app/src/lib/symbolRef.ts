// SPDX-License-Identifier: GPL-3.0-or-later
// The Symbols tab (ADR-0052 §3): the backslash table by group, searched by name, character,
// group or note, and a row of recently used symbols kept in this computer's local storage.
import type { SymbolEntry } from "./api";

/** The entries that match every word of `query` (a symbol typed alone matches its entries). */
export function findSymbols(all: SymbolEntry[], query: string): SymbolEntry[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return all;
  return all.filter((e) => {
    const hay = `${e.name} ${e.text} ${e.group} ${e.note}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

/** One entry per text, in table order, grouped by heading. */
export function grouped(entries: SymbolEntry[]): { group: string; entries: SymbolEntry[][] }[] {
  const out: { group: string; entries: SymbolEntry[][] }[] = [];
  for (const e of entries) {
    let g = out.find((x) => x.group === e.group);
    if (!g) out.push((g = { group: e.group, entries: [] }));
    const same = g.entries.find((list) => list[0].text === e.text);
    if (same) same.push(e);
    else g.entries.push([e]);
  }
  return out;
}

const KEY = "cruncha.recentSymbols";
const KEEP = 16;

/** The recently used symbols' texts, newest first (empty when storage is unavailable). */
export function recentSymbols(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x) => typeof x === "string").slice(0, KEEP) : [];
  } catch {
    return [];
  }
}

/** Put `text` first in the recent row. */
export function useSymbol(text: string): string[] {
  const next = [text, ...recentSymbols().filter((t) => t !== text)].slice(0, KEEP);
  try {
    localStorage.setItem(KEY, JSON.stringify(next));
  } catch {
    /* storage unavailable: the row just isn't kept */
  }
  return next;
}
