// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// A calc's chart in the editor (ADR-0050 §3): the same ticks as cruncha-chart's report SVG,
// a probe that reads each series at the pointer, and a chart built from the DOM, not markup.
import { afterEach, expect, test } from "vitest";
import type { Chart } from "../api";
import { keptCalcs, label, literal, rangeCalc, renderChart, substitute, ticks, valueCalcs, valuesAt, zoomed } from "./chartView";
import type { ChartProbe } from "../api";

afterEach(() => {
  document.body.innerHTML = "";
});

const shear: Chart = {
  x: { label: "x", unit: "m", log: false },
  y: { label: "V", unit: "kN", log: false },
  series: [{ label: "V", markers: false, points: [[0, 20], [2, 20], [2.000000001, -10], [6, -10]], source: "V(x, a, P, R_A)", xSource: "" }],
  fromZero: false,
  yRange: null,
  var: "x",
};

const ro: Chart = {
  x: { label: "ε", unit: "%", log: false },
  y: { label: "σ", unit: "MPa", log: false },
  series: [{ label: "σ", markers: false, points: [[0, 0], [0.375, 350]], source: "σ", xSource: "ε(σ, E, σ_y, n)" }],
  fromZero: true,
  yRange: null,
  var: "σ",
};

test("ticks and labels are cruncha-chart's", () => {
  // The same cases as crates/cruncha-chart's own tests.
  expect(ticks([0, 6], false, 8)).toEqual([0, 1, 2, 3, 4, 5, 6]);
  expect(ticks([-12.5, 37.5], false, 6)).toEqual([-20, -10, 0, 10, 20, 30, 40]);
  expect(ticks([0, 0.3], false, 6)).toEqual([0, 0.05, 0.1, 0.15, 0.2, 0.25, 0.3]);
  expect(ticks([3, 4000], true, 6)).toEqual([1, 10, 100, 1000, 10000]);
  expect([label(0.1 + 0.2), label(1500), label(-2.5), label(2e9), label(1.5e-6)]).toEqual(["0.3", "1500", "-2.5", "2e9", "1.5e-6"]);
});

test("the probe reads each side of a jump", () => {
  expect(valuesAt(shear, 1)).toEqual([20]);
  expect(valuesAt(shear, 4)).toEqual([-10]);
  expect(valuesAt(shear, 7)).toEqual([null]);
});

test("the chart is SVG built from elements, with its titles and a readout", () => {
  const box = renderChart(shear);
  document.body.append(box);
  const svg = box.querySelector("svg")!;
  expect(svg.getAttribute("viewBox")).toBe("0 0 600 340");
  expect(svg.querySelectorAll(".series path")).toHaveLength(1);
  const titles = [...svg.querySelectorAll(".axis-title")].map((t) => t.textContent);
  expect(titles).toEqual(["x (m)", "V (kN)"]);
  expect(box.querySelector(".chart-readout")?.textContent).toContain("Point at the chart");
  // A label is text, never markup.
  const odd = renderChart({ ...shear, series: [{ ...shear.series[0], label: "<b>V</b>" }, shear.series[0]] });
  expect(odd.querySelector("b")).toBeNull();
  expect([...odd.querySelectorAll(".legend text")].map((t) => t.textContent)).toContain("<b>V</b>");
});

test("a probe's variable is substituted as a whole name only", () => {
  expect(substitute("V(x, a, P, R_A) + x_1 + ax", "x", "1 'm'")).toBe("V((1 'm'), a, P, R_A) + x_1 + ax");
  expect(substitute("σ / E + σ_y", "σ", "350 'MPa'")).toBe("(350 'MPa') / E + σ_y");
  expect([literal(1 / 3, "m"), literal(350, "")]).toEqual(["0.3333333333 'm'", "350"]);
});

test("a pinned probe keeps its value, slope and secant as calcs on the document's values", () => {
  const p: ChartProbe = { x: 1, series: [{ y: 20, slope: 0, secant: 20, t: 1 }], slopeUnit: "kN/m", varUnit: "m" };
  expect(keptCalcs(shear, 0, p).map((k) => k.source)).toEqual([
    "V_p = V((1 'm'), a, P, R_A) = ?? kN",
    "V_tan = derivative(V(x, a, P, R_A), x, 1 'm') = ?? kN/m",
    "V_sec = V((1 'm'), a, P, R_A) / (1 'm') = ?? kN/m",
  ]);
  const q: ChartProbe = { x: 0.375, series: [{ y: 350, slope: 13592.2, secant: 93333.3, t: 350 }], slopeUnit: "MPa", varUnit: "MPa" };
  expect(keptCalcs(ro, 0, q).map((k) => k.source)).toEqual([
    "σ_p = (350 'MPa') = ?? MPa",
    "σ_tan = derivative(σ, σ, 350 'MPa') / derivative(ε(σ, E, σ_y, n), σ, 350 'MPa') = ?? MPa",
    "σ_sec = (350 'MPa') / ε((350 'MPa'), E, σ_y, n) = ?? MPa",
  ]);
});

test("a click pins the probe, asks the engine, and offers the tools and Keep", async () => {
  const asked: number[] = [];
  const kept: string[] = [];
  const box = renderChart(shear, {
    probe: async (x) => {
      asked.push(x);
      return { x, series: [{ y: 20, slope: 0, secant: 20 / x, t: x }], slopeUnit: "kN/m", varUnit: "m" };
    },
    keep: (s) => kept.push(s),
  });
  document.body.append(box);
  const svg = box.querySelector("svg")!;
  svg.getBoundingClientRect = () => ({ left: 0, top: 0, width: 600, height: 340, right: 600, bottom: 340, x: 0, y: 0, toJSON: () => ({}) }) as DOMRect;
  // x = 1 m is at 64 + 520/6 px.
  svg.dispatchEvent(new MouseEvent("click", { clientX: 64 + 520 / 6, bubbles: true }));
  await Promise.resolve();
  await Promise.resolve();
  expect(asked).toHaveLength(1);
  expect(asked[0]).toBeCloseTo(1, 9);
  expect(box.querySelector(".chart-readout")!.textContent).toContain("V = 20 kN");
  const buttons = () => [...box.querySelectorAll<HTMLButtonElement>(".chart-tools button")];
  buttons().find((b) => b.textContent === "Tangent")!.click();
  expect(box.querySelectorAll(".tools .tangent")).toHaveLength(1);
  expect(box.querySelector(".chart-readout")!.textContent).toContain("slope 0 kN/m");
  buttons().find((b) => b.textContent === "Keep slope")!.click();
  expect(kept[0]).toMatch(/^V_tan = derivative\(V\(x, a, P, R_A\), x, 1 'm'\)/);
});

test("leaving the chart hides the probe, its dots included", () => {
  const box = renderChart(shear);
  document.body.append(box);
  const svg = box.querySelector("svg")!;
  svg.getBoundingClientRect = () => ({ left: 0, top: 0, width: 600, height: 340, right: 600, bottom: 340, x: 0, y: 0, toJSON: () => ({}) }) as DOMRect;
  const probe = svg.querySelector(".probe")!;
  svg.dispatchEvent(new MouseEvent("mousemove", { clientX: 150, bubbles: true }));
  expect(probe.getAttribute("display")).toBeNull();
  svg.dispatchEvent(new MouseEvent("mouseleave"));
  // A dot's own visibility="visible" would show through a hidden group: the group is removed
  // from drawing instead (the owner's report: a dot stayed on the curve).
  expect(probe.getAttribute("display")).toBe("none");
});

test("a range exports as a live samples(…) calc, or as the chart's own values", () => {
  expect(rangeCalc(shear, 0, 4, "m")).toBe("V_r = samples(V(x, a, P, R_A), x, 0 'm', 4 'm', 21)");
  // A curve's range is over its variable (σ), found by the engine at the ends.
  expect(rangeCalc(ro, 350, 450, "MPa")).toBe("σ_r = samples(curve(ε(σ, E, σ_y, n), σ), σ, 350 'MPa', 450 'MPa', 21)");
  expect(valueCalcs(shear, 0, 2)).toEqual(["x_s = [0; 2] 'm'", "V_s = [20; 20] 'kN'"]);
  // A % axis is written as the plain fraction.
  expect(valueCalcs(ro, 0.1, 1)).toEqual(["ε_s = [0.00375]", "σ_s = [350] 'MPa'"]);
});

test("zoom keeps a range of the samples, cut at its edges", () => {
  const z = zoomed(shear, 1, 3);
  expect(z.series[0].points).toEqual([[1, 20], [2, 20], [2.000000001, -10], [3, -10]]);
});
