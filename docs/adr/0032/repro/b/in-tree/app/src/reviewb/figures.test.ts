// SPDX-License-Identifier: GPL-3.0-or-later
// Review B (ADR-0032), SBX-8: the figure sanitizer's link and script-URL removal is one pass.
import { expect, test, vi } from "vitest";
vi.mock("plotly.js-dist-min/plotly.min.js?url", () => ({ default: "plotly.js" }));
const { sanitizePlotly } = await import("../lib/editor/figures");

test("SBX-8: nested markup survives the sanitizer", () => {
  const spec = {
    data: [{ type: "scatter", x: [1], y: [1], text: ['<<a>a href="https://evil.example/login">click</a>'], hovertemplate: '<<a x>a href="javajavascript:script:alert(1)">x' },
           { type: "image", source: "https://evil.example/pixel.png" }],
    layout: { title: { text: '<<a>a href="https://evil.example">Results</a>' }, images: [{ source: "https://evil.example/a.png" }] },
    config: { showLink: true },
  };
  const out = sanitizePlotly(spec)!;
  const text = JSON.stringify(out);
  console.log(text);
  expect("config" in (out as object)).toBe(false);
  expect((out.layout.images as unknown[]).length).toBe(0);
  // What should hold: no link markup and no script URL in any string.
  expect(/<a\b/i.test(text), "an <a> tag survived").toBe(false);
  expect(/javascript:/i.test(text), "a javascript: URL survived").toBe(false);
});
