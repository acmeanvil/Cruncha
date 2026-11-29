// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import {
  afterReduce, clampRect, cropFromRect, describe as describeImage, fitAspect, flip, hasEdits, printed, rectFromCrop, resetEdits, rotate,
  shownSize, snapWidth, cropNeedsChoice, imageSummary, swapImage, frameSize, rotatedSize, straightenCrop, type Crop, type ImageAttrs, type NewImage,
} from "./imageEdit";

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

test("a selection in the crop dialog maps to the turned image's pixels and back", () => {
  const box: [number, number] = [500, 250];
  const turned: [number, number] = [4000, 2000];
  expect(cropFromRect({ x: 0, y: 0, width: 500, height: 250 }, box, turned)).toBeNull();
  // Within a box pixel of the edge is still the whole image only when it rounds to it.
  expect(cropFromRect({ x: 0.04, y: 0, width: 499.96, height: 250 }, box, turned)).toBeNull();
  const crop = cropFromRect({ x: 50, y: 25, width: 200, height: 100 }, box, turned);
  expect(crop).toEqual([400, 200, 1600, 800]);
  expect(rectFromCrop(crop, box, turned)).toEqual({ x: 50, y: 25, width: 200, height: 100 });
  // Past the edges is clamped; never empty.
  expect(cropFromRect({ x: -10, y: 240, width: 600, height: 30 }, box, turned)).toEqual([0, 1920, 4000, 80]);
  expect(cropFromRect({ x: 499.9, y: 0, width: 0, height: 0 }, box, turned)).toEqual([3999, 0, 1, 1]);
});

test("the selection stays inside the image: moves are pushed back, resizes cut", () => {
  const box: [number, number] = [400, 300];
  const prev = { x: 10, y: 10, width: 100, height: 50 };
  expect(clampRect({ ...prev, x: -20 }, box, prev, false)).toEqual({ ...prev, x: 0 });
  expect(clampRect({ ...prev, x: 350, y: 280 }, box, prev, true)).toEqual({ ...prev, x: 300, y: 250 });
  expect(clampRect({ x: 10, y: 10, width: 500, height: 50 }, box, prev, false)).toEqual({ x: 10, y: 10, width: 390, height: 50 });
  expect(clampRect({ x: 10, y: 10, width: 500, height: 250 }, box, prev, true)).toBeNull();
  const fitted = fitAspect({ x: 0, y: 0, width: 400, height: 300 }, 16 / 9, box);
  expect(fitted.width / fitted.height).toBeCloseTo(16 / 9);
  expect(fitted.x).toBeGreaterThanOrEqual(0);
  expect(fitted.x + fitted.width).toBeLessThanOrEqual(400.0001);
  expect(fitted.y + fitted.height).toBeLessThanOrEqual(300.0001);
});

test("reset returns to the stored image's own orientation; reduce leaves nothing to turn or crop", () => {
  const edited = { ...base, orient: 3, flip: true, crop: [1, 2, 3, 4] as Crop, width: 0.5, caption: "kept" };
  const reset = { ...edited, ...resetEdits({ orient: 1, flip: false }) };
  expect([reset.orient, reset.flip, reset.crop, reset.width, reset.caption]).toEqual([1, false, null, 0.5, "kept"]);
  expect(hasEdits(reset, { orient: 1, flip: false })).toBe(false);
  expect(hasEdits(edited, { orient: 1, flip: false })).toBe(true);
  const v = { asset: "b".repeat(64), mime: "image/jpeg", px: [1200, 600] as [number, number], reduced: [3, 4] as [number, number] };
  expect(afterReduce(edited, v)).toEqual({ asset: v.asset, mime: "image/jpeg", px: [1200, 600], orient: 0, flip: false, crop: null, reduced: [3, 4], overlay: [], angle: 0, adjust: null });
  // A re-encode at the same size of an untouched image keeps what the import said.
  const imported = { ...base, reduced: [8000, 4000] as [number, number] };
  expect(afterReduce(imported, { ...v, px: [400, 200], reduced: [400, 200] }).reduced).toEqual([8000, 4000]);
});

test("a new file for the block (reload, replace) keeps the edits that still fit", () => {
  const a: ImageAttrs = { ...base, orient: 1, flip: true, crop: [20, 40, 100, 200], width: 0.5, caption: "Stress", dpi: 300, origin: "run1.png" };
  const img: NewImage = { asset: "b".repeat(64), mime: "image/png", px: [400, 200], orient: 0, flip: false, reduced: null, origin: "run1.png" };
  const natural = { orient: 0, flip: false };
  // The same size: everything stays, only the file changes.
  expect(cropNeedsChoice(a, natural, img)).toBe(false);
  expect(swapImage(a, natural, img)).toEqual({ asset: img.asset, mime: "image/png", px: [400, 200], reduced: null, origin: "run1.png" });
  // Another size: the crop is scaled to it (in the turned image's pixels: 200 × 400 → 300 × 800), or dropped.
  const big = { ...img, px: [800, 300] as [number, number] };
  expect(cropNeedsChoice(a, natural, big)).toBe(true);
  expect(swapImage(a, natural, big, "scale").crop).toEqual([30, 80, 150, 400]);
  expect(swapImage(a, natural, big, "reset")).toMatchObject({ crop: null, px: [800, 300] });
  expect(swapImage(a, natural, big, "reset")).not.toHaveProperty("orient");
  // A file with another own orientation shows as it is.
  expect(swapImage(a, natural, { ...img, orient: 2 })).toMatchObject({ orient: 2, flip: false, crop: null });
  expect(cropNeedsChoice(a, natural, { ...big, orient: 2 })).toBe(false);
});

test("a proposal card sums up an image's text, width and crop", () => {
  expect(imageSummary({ ...base, caption: "Stress", alt: "Contours", width: 0.5, crop: [10, 20, 100, 300] })).toBe(
    `Image “Stress” · alt “Contours” · 50 % wide · cropped to 100 × 300 at (10, 20) · file aaaaaaaa`,
  );
  expect(imageSummary({})).toBe("Image “no caption” · 100 % wide");
});

test("free rotation: the frame holds the turned image; straightening crops to no corners", () => {
  // As images::rotated_size (its test: 200 × 100 at 10° is 214 × 133).
  expect(rotatedSize(200, 100, 10)).toEqual([214, 133]);
  expect(rotatedSize(200, 100, 0)).toEqual([200, 100]);
  const a = { ...base, angle: 10 };
  expect(frameSize(a)).toEqual([429, 266]);
  expect(shownSize(a)).toEqual([429, 266]);
  // The largest 2:1 crop inside the rotated 400 × 200, centred.
  const c = straightenCrop(base, 10)!;
  expect(c[2] / c[3]).toBeCloseTo(2, 1);
  expect(Math.abs(c[0] + c[2] / 2 - 429 / 2)).toBeLessThanOrEqual(1);
  expect(c[2]).toBeLessThan(400);
  expect(straightenCrop(base, 0)).toBeNull();
  // A mirror before the rotation: the angle turns the other way to look the same.
  expect(flip(a)).toMatchObject({ flip: true, angle: -10 });
  // Reset clears straightening and adjustments; they count as edits.
  expect(resetEdits({ orient: 0, flip: false })).toMatchObject({ angle: 0, adjust: null });
  expect(hasEdits({ ...base, adjust: { brightness: 0.1, contrast: 0 } }, null)).toBe(true);
});
