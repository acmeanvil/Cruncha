// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// The Symbols tab's search, grouping and recent row (ADR-0052 §3).
import { expect, test } from "vitest";
import type { SymbolEntry } from "./api";
import { findSymbols, grouped, recentSymbols, useSymbol } from "./symbolRef";

const e = (name: string, text: string, group: string, note = ""): SymbolEntry => ({ name, text, group, calc: true, note });
const ALL = [
  e("Omega", "Ω", "Greek, upper case", "also the ohm"),
  e("degree", "°", "Units", "an angle; °C and °F for temperature"),
  e("deg", "°", "Units", "an angle; °C and °F for temperature"),
  e("ohm", "Ω", "Units", "with prefixes: kΩ"),
];

test("search finds by name, character, group and note", () => {
  expect(findSymbols(ALL, "omega").map((x) => x.name)).toEqual(["Omega"]);
  expect(findSymbols(ALL, "Ω").map((x) => x.name)).toEqual(["Omega", "ohm"]);
  expect(findSymbols(ALL, "ohm").map((x) => x.name)).toEqual(["Omega", "ohm"]);
  expect(findSymbols(ALL, "deg").map((x) => x.name)).toEqual(["degree", "deg"]);
  expect(findSymbols(ALL, " ").length).toBe(4);
});

test("a character's names are one entry in its group", () => {
  const g = grouped(ALL);
  expect(g.map((x) => x.group)).toEqual(["Greek, upper case", "Units"]);
  expect(g[1].entries.map((l) => l.map((x) => x.name))).toEqual([["degree", "deg"], ["ohm"]]);
});

test("recently used: newest first, no repeats", () => {
  localStorage.clear();
  expect(recentSymbols()).toEqual([]);
  useSymbol("α");
  useSymbol("°");
  expect(useSymbol("α")).toEqual(["α", "°"]);
  expect(recentSymbols()).toEqual(["α", "°"]);
});
