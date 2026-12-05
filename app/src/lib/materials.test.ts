// SPDX-License-Identifier: GPL-3.0-or-later
// The Materials tab's list (ADR-0051 §3): Lacewing's headings (type, group, a series in a large
// group) and search over name, group, type and specification.
import { expect, test } from "vitest";
import type { MaterialSummary } from "./api";
import { SPLIT_ABOVE, findMaterials, headings } from "./materials";

const m = (name: string, type: string, group: string, specification = ""): MaterialSummary => ({
  id: name.toLowerCase().replace(/\W+/g, "-"),
  name,
  type,
  group,
  specification,
  properties: 4,
  curves: 0,
});

test("headings are type, then group, metals first", () => {
  const h = headings([m("PEEK", "Polymer", "Plastic Unfilled"), m("6061 T6", "Metal", "Aluminum"), m("A36", "Metal", "Carbon Steel")]);
  expect(h.map((x) => x.title)).toEqual(["Metal", "Polymer"]);
  expect(h[0].children.map((x) => x.title)).toEqual(["Aluminum", "Carbon Steel"]);
  expect(h[0].count).toBe(2);
});

test("a large group splits by series where most names have a four-digit designation", () => {
  const al = Array.from({ length: SPLIT_ABOVE + 1 }, (_, i) => m(`${i % 2 ? 6061 : 7075} T${i}, AL`, "Metal", "Aluminum"));
  const g = headings(al)[0].children[0];
  expect(g.children.map((x) => x.title)).toEqual(["6xxx series", "7xxx series"]);
  expect(g.count).toBe(SPLIT_ABOVE + 1);
  const named = Array.from({ length: SPLIT_ABOVE + 1 }, (_, i) => m(`${i % 2 ? "ASTM" : "EN"} grade ${i}`, "Metal", "Carbon Steel"));
  expect(headings(named)[0].children[0].children.map((x) => x.title)).toEqual(["ASTM", "EN"]);
});

test("search matches every word across name, group, type and specification", () => {
  const all = [m("316/316L SS", "Metal", "Stainless Steel", "ASTM A240"), m("6061 T6, AL", "Metal", "Aluminum", "ASTM B209")];
  expect(findMaterials(all, "stainless a240").map((x) => x.name)).toEqual(["316/316L SS"]);
  expect(findMaterials(all, "astm").length).toBe(2);
  expect(findMaterials(all, "  ").length).toBe(2);
  expect(findMaterials(all, "titanium")).toEqual([]);
});
