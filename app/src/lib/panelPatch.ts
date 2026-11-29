// SPDX-License-Identifier: GPL-3.0-or-later
// The agent panel's state arrives whole (a command's answer) or as a patch per agent event
// (ADR-0032 PERF-2): the panel without its entries, and the entries from `from` on.
import type { AgentEntry, PanelView } from "./api";

export interface PanelPatch {
  /** The `seq` of the view this patch applies to. */
  base: number;
  head: PanelView;
  from: number;
  entries: AgentEntry[];
}

/** `view` with `patch` applied, or null when it doesn't apply to it (a view or patch was
 *  missed or came out of order): fetch the whole view then. */
export function applyPatch(view: PanelView | null, patch: PanelPatch): PanelView | null {
  if (!view || view.seq !== patch.base || patch.from > view.entries.length) return null;
  return { ...patch.head, entries: [...view.entries.slice(0, patch.from), ...patch.entries] };
}

/** A whole view replaces the shown one unless it is older (a command's answer that arrived
 *  after a later patch). */
export function newer(view: PanelView | null, v: PanelView): boolean {
  return !view || v.seq >= view.seq;
}
