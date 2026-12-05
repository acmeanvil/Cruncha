// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import type { TemplateSummary } from "./api";
import { categoriesOf, filterRows, findConstants, findTemplates, proseSummary, splitList } from "./templateRef";

const t = (over: Partial<TemplateSummary>): TemplateSummary => ({
  key: "builtin:x",
  library: "builtin",
  path: "x",
  id: "x",
  version: "1.0.0",
  title: "X",
  summary: null,
  category: [],
  tags: [],
  inputs: [],
  outputs: [],
  hidden: false,
  isTable: false,
  isConstants: false,
  figureLabels: [],
  error: null,
  ...over,
});

const all = [
  t({ key: "builtin:a", id: "structural.bolts", title: "Bolt shear and tension", category: ["Structural engineering", "Connections"], tags: ["AISC 360"] }),
  t({ key: "builtin:b", id: "fluids.pipes", title: "Pipe friction", summary: "Darcy friction factor for bolted flanges? no", category: ["Fluids"], hidden: true }),
  t({ key: "user:c", library: "user", id: "user.loads", title: "Load combination", category: ["Structural engineering"], inputs: ["D", "L"] }),
];

describe("the Templates tab", () => {
  it("finds every word, title matches first", () => {
    expect(findTemplates(all, "bolt", null, "all", true).map((x) => x.key)).toEqual(["builtin:a", "builtin:b"]);
    expect(findTemplates(all, "bolt", null, "all").map((x) => x.key)).toEqual(["builtin:a"]);
    expect(findTemplates(all, "aisc bolt", null, "all").map((x) => x.key)).toEqual(["builtin:a"]);
    expect(findTemplates(all, "aisc pipe", null, "all", true)).toEqual([]);
  });

  it("filters by category and library, and lists by title", () => {
    expect(findTemplates(all, "", "Structural engineering", "all").map((x) => x.title)).toEqual(["Bolt shear and tension", "Load combination"]);
    expect(findTemplates(all, "", null, "user").map((x) => x.key)).toEqual(["user:c"]);
    expect(categoriesOf(all)).toEqual(["Fluids", "Structural engineering"]);
  });

  it("previews prose as text", () => {
    expect(proseSummary('{"type":"heading","attrs":{"level":3},"content":[{"type":"text","text":"Strength"}]}')).toEqual({ kind: "h3", text: "Strength" });
    const list = '{"type":"bullet_list","content":[{"type":"list_item","content":[{"type":"paragraph","content":[{"type":"text","text":"A307"}]}]},{"type":"list_item","content":[{"type":"paragraph","content":[{"type":"text","text":"A325"}]}]}]}';
    expect(proseSummary(list)).toEqual({ kind: "bullet_list", text: "• A307\n• A325" });
    expect(splitList(" Structural / Connections /", "/")).toEqual(["Structural", "Connections"]);
  });
});

describe("a table template's rows (ADR-0027)", () => {
  const rows = [
    ["1/4", "20", "0.25"],
    ["1/2", "13", "0.5"],
    ["1 1/2", "6", "1.5"],
    ["M8", "1.25", "13"],
  ];
  it("filters by designation, then by any value", () => {
    expect(filterRows(rows, "")).toEqual([0, 1, 2, 3]);
    expect(filterRows(rows, "1/2")).toEqual([1, 2]);
    expect(filterRows(rows, "m8")).toEqual([3]);
    expect(filterRows(rows, "13")).toEqual([1, 3]);
    expect(filterRows(rows, "x")).toEqual([]);
  });
});

describe("the Tables tab (ADR-0027)", () => {
  const nuts = t({ key: "builtin:n", id: "mechanical.tables.iso.hexNut", title: "Hex nuts", isTable: true, category: ["Mechanical engineering", "Standard parts", "Nuts"] });
  const w = t({ key: "builtin:w", id: "structural.tables.aisc.w", title: "W shapes", isTable: true, category: ["Structural engineering", "Shapes", "AISC shapes"] });
  const both = [...all, nuts, w];
  it("lists only tables, grouped by the kind of part; the Templates tab lists the rest", () => {
    expect(findTemplates(both, "", null, "all", false, true)).toEqual([nuts, w]);
    expect(findTemplates(both, "", "Nuts", "all", false, true)).toEqual([nuts]);
    expect(categoriesOf(both, true)).toEqual(["AISC shapes", "Nuts"]);
    expect(findTemplates(both, "", null, "all", true).map((x) => x.key)).not.toContain("builtin:n");
    expect(categoriesOf(both)).not.toContain("Mechanical engineering");
  });
});

describe("the Constants tab (ADR-0043)", () => {
  const k = (name: string, v: string, unit = "", common = false) => ({ name, title: name[0].toUpperCase() + name.slice(1), var: v, unit, common });
  const rows = [
    k("Boltzmann constant", "k_B", "J/K", true),
    k("electron mass", "m_e", "kg", true),
    k("molar gas constant", "R", "J/(mol·K)", true),
    k("Rydberg constant", "R_inf", "1/m", true),
    k("speed of light in vacuum", "c", "m/s", true),
    k("classical electron radius", "r_e", "m"),
  ];
  it("lists every constant in the set's order when nothing is searched", () => {
    expect(findConstants(rows, " ")).toEqual(rows);
  });
  it("finds by words of the name, by calc name and by unit; an exact calc name comes first", () => {
    expect(findConstants(rows, "electron").map((c) => c.var)).toEqual(["m_e", "r_e"]);
    expect(findConstants(rows, "constant gas").map((c) => c.var)).toEqual(["R"]);
    expect(findConstants(rows, "R").map((c) => c.var)[0]).toBe("R");
    expect(findConstants(rows, "r").map((c) => c.var).slice(0, 2)).toEqual(["R", "R_inf"]);
    expect(findConstants(rows, "m/s").map((c) => c.var)).toEqual(["c"]);
    expect(findConstants(rows, "viscosity")).toEqual([]);
  });
  it("is left out of the Templates and Tables tabs", () => {
    const set = t({ key: "builtin:k", id: "constants.codata2022", title: "CODATA 2022", isConstants: true, category: ["Constants"] });
    expect(findTemplates([...all, set], "", null, "all", true)).not.toContain(set);
    expect(findTemplates([...all, set], "", null, "all", true, true)).toEqual([]);
    expect(categoriesOf([...all, set])).not.toContain("Constants");
  });
});
