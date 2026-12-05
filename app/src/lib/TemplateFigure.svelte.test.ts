// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// A template's figure (ADR-0049 §3): the picture comes from the backend with the marked name
// highlighted, each drawn once per theme and name; hovering over a label reports its name.
import { afterEach, expect, test, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import type { FigureView } from "./api";
import { canonicalName, sameName } from "./templateRef";

const calls: { key: string; dark: boolean; highlight: string | null }[] = [];
vi.mock("./api", () => ({
  api: {
    templateFigure: async (key: string, dark: boolean, highlight: string | null) => {
      calls.push({ key, dark, highlight });
      return `data:image/png;base64,${highlight ?? "plain"}`;
    },
  },
}));

const { default: TemplateFigure } = await import("./TemplateFigure.svelte");

let app: ReturnType<typeof mount> | null = null;
afterEach(() => {
  if (app) unmount(app);
  app = null;
  calls.length = 0;
  document.body.innerHTML = "";
});

const figure: FigureView = {
  labels: ["d", "d_r", "σ_1"],
  boxes: [
    { label: "d", x: 0.85, y: 0.45, w: 0.03, h: 0.05 },
    { label: "d_r", x: 0.1, y: 0.45, w: 0.05, h: 0.05 },
    { label: "σ_1", x: 0.5, y: 0.2, w: 0.05, h: 0.05 },
  ],
  aspect: 1.5,
};

const settle = async () => {
  for (let i = 0; i < 3; i++) await tick();
  flushSync();
};

test("names match as the engine matches them", () => {
  expect(canonicalName("σ_1")).toBe("σ₁");
  expect(canonicalName("x_12′")).toBe("x₁₂′");
  expect(canonicalName("d_r")).toBe("d_r");
  expect(sameName("σ_1", "σ₁")).toBe(true);
  expect(sameName("d", "d_r")).toBe(false);
});

test("the picture is the backend's, with the marked name highlighted, each drawn once", async () => {
  const props = $state({ key: "builtin:t", figure, lit: null as string | null, onhover: (_: string | null) => {} });
  app = mount(TemplateFigure, { target: document.body, props });
  await settle();
  const img = () => document.querySelector("img")!;
  expect(img().getAttribute("src")).toBe("data:image/png;base64,plain");
  expect(img().getAttribute("alt")).toBe("Figure: d, d_r, σ_1");
  // A numeric subscript is the same name either way; the figure is asked by its own label.
  props.lit = "σ₁";
  await settle();
  expect(img().getAttribute("src")).toBe("data:image/png;base64,σ_1");
  expect(document.querySelector(".hit.on")?.getAttribute("title")).toBe("σ_1");
  // A name the figure doesn't draw shows it plain; back to one already drawn costs nothing.
  props.lit = "Q";
  await settle();
  props.lit = "σ_1";
  await settle();
  expect(calls.map((c) => c.highlight)).toEqual([null, "σ_1"]);
});

test("hovering over a label reports its name", async () => {
  const seen: (string | null)[] = [];
  app = mount(TemplateFigure, { target: document.body, props: { key: "builtin:t", figure, lit: null, onhover: (n: string | null) => seen.push(n) } });
  await settle();
  const hits = [...document.querySelectorAll<HTMLElement>(".hit")];
  expect(hits.map((h) => h.style.left)).toEqual(["85%", "10%", "50%"]);
  hits[1].dispatchEvent(new MouseEvent("mouseenter"));
  hits[1].dispatchEvent(new MouseEvent("mouseleave"));
  expect(seen).toEqual(["d_r", null]);
});
