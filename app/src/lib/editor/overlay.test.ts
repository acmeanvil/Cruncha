// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { flip, rotate, type ImageAttrs } from "./imageEdit";
import { emWidth, labelsTooLarge, normalize, overlaySvg, reframe, shapesOf, toFrame, toSource, unknownShapes, withOverlay, type Shape } from "./overlay";

const base: ImageAttrs = {
  asset: "a".repeat(64), mime: "image/png", px: [400, 200], orient: 0, flip: false, crop: null,
  width: 1, dpi: null, caption: "", alt: "", origin: "", reduced: null,
};
const shape = (x1: number, y1: number, x2 = 0.5, y2 = 0.5): Shape => normalize({ id: "s", type: "arrow", x1, y1, x2, y2 });

test("frame and stored-image coordinates map both ways under every turn, mirror, rotation and crop", () => {
  for (const orient of [0, 1, 2, 3]) {
    for (const [fl, angle] of [[false, 0], [true, 0], [false, 12.5], [true, -7]] as const) {
      const a = { ...base, orient, flip: fl, angle, crop: orient % 2 ? ([20, 40, 100, 300] as [number, number, number, number]) : ([40, 20, 300, 100] as [number, number, number, number]) };
      const p: [number, number] = [0.3, 0.7];
      const back = toFrame(a, toSource(a, p));
      expect(back[0]).toBeCloseTo(0.3, 9);
      expect(back[1]).toBeCloseTo(0.7, 9);
    }
  }
});

test("annotations stay on the same spot of the picture when it's turned, mirrored or cropped", () => {
  const a = { ...base, overlay: [shape(0.25, 0.25)] } as ImageAttrs & { overlay: unknown };
  const spot = toSource(a, [0.25, 0.25]);
  let cur = a;
  for (const change of [(x: ImageAttrs) => rotate(x, 1), (x: ImageAttrs) => flip(x), (x: ImageAttrs) => ({ crop: [50, 10, 200, 150] as [number, number, number, number] }), (x: ImageAttrs) => rotate(x, -1)]) {
    const c = withOverlay(cur, change(cur));
    cur = { ...cur, ...c } as typeof a;
    const s = shapesOf(cur.overlay)[0];
    const at = toSource(cur, [s.x1, s.y1]);
    expect(at[0]).toBeCloseTo(spot[0], 3);
    expect(at[1]).toBeCloseTo(spot[1], 3);
  }
  // Four quarter turns bring every shape back where it was.
  let r = { ...base, overlay: [shape(0.1, 0.2, 0.7, 0.9)] } as ImageAttrs & { overlay: unknown };
  for (let i = 0; i < 4; i++) r = { ...r, ...withOverlay(r, rotate(r, 1)) } as typeof r;
  expect(shapesOf(r.overlay)[0]).toMatchObject({ x1: 0.1, y1: 0.2, x2: 0.7, y2: 0.9 });
  // A narrower crop keeps the stroke the same thickness on the picture: a larger fraction of the frame.
  const narrow = shapesOf(withOverlay(a, { crop: [0, 0, 200, 200] }).overlay)[0];
  expect(narrow.width).toBeCloseTo(0.008, 4);
  // An edit that doesn't move the picture leaves them alone.
  expect(withOverlay(a, { caption: "x" } as Partial<ImageAttrs>)).toEqual({ caption: "x" });
});

test("shapes are normalized, unknown kinds counted, text escaped", () => {
  const s = shapesOf([{ id: "t", type: "text", x1: 0.1, y1: 0.1, text: "<b>&\"", color: "red" }, { id: "z", type: "zigzag" }, 7]);
  expect(s).toHaveLength(2);
  expect(s[0].color).toBe("#d62728");
  expect(unknownShapes(s)).toBe(1);
  const svg = overlaySvg(s, 400, 200);
  expect(svg).toContain("&lt;b&gt;&amp;&quot;");
  expect(svg).not.toContain("<b>");
  expect(overlaySvg([], 400, 200)).toBe("");
});

// The backend draws the same SVG (overlay.rs reads this fixture too).
test("the SVG matches the shared fixture", () => {
  const file = new URL("./fixtures/overlay.json", import.meta.url);
  const shapes: Shape[] = [
    { id: "a", type: "arrow", x1: 0.1, y1: 0.1, x2: 0.4, y2: 0.35, color: "#d62728", width: 0.004, text: "", size: 0.032 },
    { id: "b", type: "line", x1: 0.05, y1: 0.9, x2: 0.95, y2: 0.9, color: "#000000", width: 0.002, text: "", size: 0.032 },
    { id: "c", type: "rect", x1: 0.6, y1: 0.2, x2: 0.5, y2: 0.6, color: "#1f77b4", width: 0.008, text: "", size: 0.032 },
    { id: "d", type: "ellipse", x1: 0.7, y1: 0.6, x2: 0.9, y2: 0.8, color: "#2ca02c", width: 0.004, text: "", size: 0.032 },
    { id: "e", type: "text", x1: 0.05, y1: 0.05, x2: 0, y2: 0, color: "#ffffff", width: 0.004, text: "Peak <σ>\nload case 3", size: 0.048 },
    { id: "f", type: "leader", x1: 0.45, y1: 0.4, x2: 0.2, y2: 0.7, color: "#ff7f0e", width: 0.004, text: "Fillet & weld", size: 0.022 },
    // REP-12: a label that would run past the right edge is moved in.
    { id: "g", type: "leader", x1: 0.8, y1: 0.3, x2: 0.93, y2: 0.2, color: "#d62728", width: 0.004, text: "Peak 212 MPa", size: 0.032 },
  ];
  const svg = overlaySvg(shapes, 1600, 900);
  if (!existsSync(file) || process.env.UPDATE_FIXTURES) writeFileSync(file, JSON.stringify({ width: 1600, height: 900, shapes, svg }, null, 2) + "\n");
  expect(svg).toBe(JSON.parse(readFileSync(file, "utf8")).svg);
});

// REP-12: a label stays inside the picture. "Peak 212 MPa" is 6.626 em in Inter (summed by hand
// from Inter's advances: P .639 e .583 a .562 k .549 ␣ .281 2 .61 1 .407 2 .61 ␣ .281 M .903 P .639
// a .562); at 30 px on a 1000 px frame that's 198.78 px, so with the 6 px pad it starts at
// 1000 − 6 − 198.78 = 795.22 instead of at the leader's end (950 + 9).
test("a label that would run past an edge is moved inside the frame", () => {
  expect(emWidth("Peak 212 MPa")).toBeCloseTo(6.626, 9);
  const leader: Shape = { id: "g", type: "leader", x1: 0.7, y1: 0.5, x2: 0.95, y2: 0.5, color: "#d62728", width: 0.004, text: "Peak 212 MPa", size: 0.03 };
  // Its baseline is 250 + 0.35 × 30 = 260.5, inside the frame already.
  expect(overlaySvg([leader], 1000, 500)).toContain('<text x="795.22" y="260.5"');
  // At the top edge: the baseline 10.5 would put the cap height (22.5) above the frame; it moves
  // down to 6 + 22.5 = 28.5.
  const top: Shape = { ...leader, type: "text", x1: 0.1, y1: 0 };
  expect(overlaySvg([top], 1000, 500)).toContain('<text x="100" y="28.5"');
  // Too wide to fit: it starts at the left edge (pad 40) and is clipped; the dialog lists it.
  const huge: Shape = { ...top, text: "A label far too long for this picture", size: 0.2 };
  expect(labelsTooLarge([huge, leader], 1000, 500)).toEqual([huge.text]);
  expect(overlaySvg([huge], 1000, 500)).toContain('<text x="40" y="190"');
});
