// SPDX-License-Identifier: GPL-3.0-or-later
// The Materials tab's list (ADR-0051 §3), as Lacewing Lab files its library: type, then group,
// then, in a group of more than 15 materials, a series ("6xxx series") where most names carry a
// four-digit designation, else the names' shared first word. Search matches name, group, type
// and specification; every word must match.
import type { MaterialSummary } from "./api";

/** A group larger than this is split once more. */
export const SPLIT_ABOVE = 15;

export interface Heading {
  title: string;
  /** Materials directly under it. */
  materials: MaterialSummary[];
  children: Heading[];
  /** How many materials under it, at any depth. */
  count: number;
}

const TYPE_ORDER = ["Metal", "Polymer", "Ceramic", "Composite", "Fluid"];

function typeRank(t: string): number {
  const i = TYPE_ORDER.indexOf(t);
  return t === "" || t === "Other" ? 99 : i < 0 ? 50 : i;
}

/** The materials that match every word of `query`. */
export function findMaterials(all: MaterialSummary[], query: string): MaterialSummary[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return all;
  return all.filter((m) => {
    const text = `${m.name} ${m.group} ${m.type} ${m.specification}`.toLowerCase();
    return words.every((w) => text.includes(w));
  });
}

/** The series a name is filed under in a large group: "6xxx series", or its first word. */
function series(names: string[]): (name: string) => string {
  const digits = (n: string) => n.match(/\b(\d)\d{3}\b/)?.[1];
  const most = names.filter((n) => digits(n)).length * 2 > names.length;
  return (n) => {
    if (most) {
      const d = digits(n);
      return d ? `${d}xxx series` : "Other";
    }
    return n.split(/[\s,]+/)[0] || "Other";
  };
}

function heading(title: string, materials: MaterialSummary[], children: Heading[] = []): Heading {
  return { title, materials, children, count: materials.length + children.reduce((n, c) => n + c.count, 0) };
}

/** The headings over `materials`: type, group, and a series in a large group. */
export function headings(materials: MaterialSummary[]): Heading[] {
  const byType = new Map<string, MaterialSummary[]>();
  for (const m of materials) {
    const t = m.type || "Other";
    byType.set(t, [...(byType.get(t) ?? []), m]);
  }
  const byName = (a: MaterialSummary, b: MaterialSummary) => a.name.localeCompare(b.name, undefined, { numeric: true });
  return [...byType.entries()]
    .sort(([a], [b]) => typeRank(a) - typeRank(b) || a.localeCompare(b))
    .map(([type, ms]) => {
      const byGroup = new Map<string, MaterialSummary[]>();
      for (const m of ms) {
        const g = m.group || "Other";
        byGroup.set(g, [...(byGroup.get(g) ?? []), m]);
      }
      const groups = [...byGroup.entries()]
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([group, gs]) => {
          if (gs.length <= SPLIT_ABOVE) return heading(group, [...gs].sort(byName));
          const of = series(gs.map((m) => m.name));
          const bySeries = new Map<string, MaterialSummary[]>();
          for (const m of gs) bySeries.set(of(m.name), [...(bySeries.get(of(m.name)) ?? []), m]);
          const parts = [...bySeries.entries()]
            .sort(([a], [b]) => a.localeCompare(b, undefined, { numeric: true }))
            .map(([s, ss]) => heading(s, [...ss].sort(byName)));
          return heading(group, [], parts);
        });
      return heading(type, [], groups);
    });
}
