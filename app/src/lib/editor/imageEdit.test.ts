// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { describe as describeImage, flip, printed, rotate, shownSize, snapWidth, type Crop, type ImageAttrs } from "./imageEdit";

const base: ImageAttrs = {
  asset: "a".repeat(64), mime: "image/png", px: [400, 200], orient: 0, flip: false, crop: null,
  width: 1, dpi: null, caption: "", alt: "", origin: "", reduced: null,
};

/** What a pixel of the asset at (x, y) shows up as, under the attributes: the reference model
 *  of `images::render` (turn clockwise, then mirror), to check the edits against. */
function shown(a: ImageAttrs, x: number, y: number): [number, number] {
  let [W, H] = a.px;
  let p: [number, number] = [x, y];
  for (let i = 0; i < a.orient; i++) {
    p = [H - 1 - p[1], p[0]];
    [W, H] = [H, W];
  }
  if (a.flip) p = [W - 1 - p[0], p[1]];
  return p;
}

function inCrop(c: Crop | null, p: [number, number]) {
  return !c || (p[0] >= c[0] && p[0] < c[0] + c[2] && p[1] >= c[1] && p[1] < c[1] + c[3]);
}

test("turning and mirroring keep the same part of the image cropped", () => {
  const start = { ...base, crop: [50, 20, 100, 60] as Crop };
  const inside: [number, number] = [60, 30];
  const outside: [number, number] = [300, 150];
  let a = start;
  for (const op of [(x: ImageAttrs) => rotate(x, 1), flip, (x: ImageAttrs) => rotate(x, 1), (x: ImageAttrs) => rotate(x, -1), flip, (x: ImageAttrs) => rotate(x, -1)]) {
    a = { ...a, ...op(a) };
    expect(inCrop(a.crop, shown(a, ...inside))).toBe(true);
    expect(inCrop(a.crop, shown(a, ...outside))).toBe(false);
  }
  // Back where it started.
  expect({ orient: a.orient, flip: a.flip, crop: a.crop }).toEqual({ orient: 0, flip: false, crop: [50, 20, 100, 60] });
});

test("a mirrored image turns the way the user asked", () => {
  // Clockwise: the top-left corner moves to the top-right.
  for (const f of [false, true]) {
    const a = { ...base, flip: f };
    const before = shown(a, 0, 0);
    const after = { ...a, ...rotate(a, 1) };
    const [W] = shownSize(a);
    const [, H2] = shownSize(after);
    // A point at the shown top-left (sx, sy) goes to (H − 1 − sy, sx) in the turned frame.
    expect(shown(after, 0, 0)).toEqual([shownSize(a)[1] - 1 - before[1], before[0]]);
    expect(H2).toBe(W);
  }
});

test("widths snap, clamp and print at a resolution", () => {
  expect(snapWidth(0.52)).toBe(0.5);
  expect(snapWidth(0.52, true)).toBe(0.52);
  expect(snapWidth(0.34)).toBe(0.3333);
  expect(snapWidth(0.02)).toBe(0.1);
  expect(snapWidth(1.4)).toBe(1);
  const wide = { ...base, px: [1386, 500] as [number, number] };
  expect(printed(wide, "us-letter").dpi).toBe(200);
  const d = describeImage({ ...wide, width: 0.5 }, "us-letter", 2048, (n) => `${n} B`);
  expect(d.text).toBe("PNG · 1386 × 500 px · 2048 B · prints 3.5 in wide at 200 dpi");
  expect(describeImage({ ...base, px: [300, 100] }, "a4", null, String).soft).toBe(true);
});
