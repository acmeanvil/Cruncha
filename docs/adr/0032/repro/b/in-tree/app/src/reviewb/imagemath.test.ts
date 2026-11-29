// SPDX-License-Identifier: GPL-3.0-or-later
// Review B (ADR-0032): property checks of the image maths. A crop must show the same part of the
// stored picture after a quarter turn or a mirror; frame <-> source must be inverses.
import { expect, test } from "vitest";
import { flip, frameSize, rotate, type Crop, type ImageAttrs } from "../lib/editor/imageEdit";
import { toFrame, toSource, withOverlay, shapesOf } from "../lib/editor/overlay";

let seed = 12345;
const rnd = () => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
const int = (a: number, b: number) => a + Math.floor(rnd() * (b - a + 1));

function attrs(angle: number): ImageAttrs {
  const px: [number, number] = [int(50, 4000), int(50, 4000)];
  const a = { asset: "x", mime: "image/png", px, orient: int(0, 3), flip: rnd() < 0.5, crop: null, width: 1, dpi: null, caption: "", alt: "", origin: "", reduced: null, angle } as ImageAttrs;
  const [FW, FH] = frameSize(a);
  const w = int(1, FW), h = int(1, FH);
  a.crop = [int(0, FW - w), int(0, FH - h), w, h];
  return a;
}
/** The crop's four corners as points of the stored image, in pixels, sorted. */
function cornersInSource(a: ImageAttrs): number[][] {
  const pts = [[0, 0], [1, 0], [0, 1], [1, 1]].map(([x, y]) => toSource(a, [x, y])).map(([u, v]) => [u * a.px[0], v * a.px[1]]);
  return pts.sort((p, q) => p[0] - q[0] || p[1] - q[1]);
}
const maxDiff = (p: number[][], q: number[][]) => Math.max(...p.map((x, i) => Math.max(Math.abs(x[0] - q[i][0]), Math.abs(x[1] - q[i][1]))));

for (const angle of [0, 7.5, -33]) {
  test(`frame <-> source are inverses; turns and mirrors keep the cropped part (angle ${angle})`, () => {
    let worstInv = 0, worstTurn = 0, worstFlip = 0;
    for (let i = 0; i < 3000; i++) {
      const a = attrs(angle);
      const p: [number, number] = [rnd(), rnd()];
      const q = toFrame(a, toSource(a, p));
      worstInv = Math.max(worstInv, Math.abs(q[0] - p[0]) * a.crop![2], Math.abs(q[1] - p[1]) * a.crop![3]);
      const before = cornersInSource(a);
      for (const dir of [1, -1] as const) {
        const b = { ...a, ...rotate(a, dir) } as ImageAttrs;
        worstTurn = Math.max(worstTurn, maxDiff(before, cornersInSource(b)));
        const [FW, FH] = frameSize(b);
        const c = b.crop as Crop;
        expect(c[0] >= 0 && c[1] >= 0 && c[0] + c[2] <= FW && c[1] + c[3] <= FH, `crop ${c} outside frame ${FW}x${FH}`).toBe(true);
      }
      const f = { ...a, ...flip(a) } as ImageAttrs;
      worstFlip = Math.max(worstFlip, maxDiff(before, cornersInSource(f)));
    }
    console.log(`angle ${angle}: worst error in px: inverse ${worstInv.toFixed(3)}, quarter turn ${worstTurn.toFixed(3)}, mirror ${worstFlip.toFixed(3)}`);
    expect(worstInv).toBeLessThan(0.01);
    expect(worstTurn).toBeLessThan(1.5);
    expect(worstFlip).toBeLessThan(1.5);
  });
}

test("an annotation stays on the same source point through turn, mirror and crop", () => {
  let worst = 0;
  for (let i = 0; i < 2000; i++) {
    const a = { ...attrs(i % 2 ? 12 : 0), overlay: [{ id: "s", type: "arrow", x1: rnd(), y1: rnd(), x2: rnd(), y2: rnd(), color: "#d62728", width: 0.004, text: "", size: 0.03 }] } as ImageAttrs;
    const s0 = shapesOf(a.overlay)[0];
    const src0 = toSource(a, [s0.x1, s0.y1]);
    const change = i % 3 === 0 ? rotate(a, 1) : i % 3 === 1 ? flip(a) : { crop: null };
    const b = { ...a, ...withOverlay(a, change) } as ImageAttrs;
    const s1 = shapesOf(b.overlay)[0];
    const src1 = toSource(b, [s1.x1, s1.y1]);
    worst = Math.max(worst, Math.abs(src0[0] - src1[0]) * a.px[0], Math.abs(src0[1] - src1[1]) * a.px[1]);
  }
  console.log("annotation drift, worst px in the stored image:", worst.toFixed(3));
  expect(worst).toBeLessThan(2);
});
