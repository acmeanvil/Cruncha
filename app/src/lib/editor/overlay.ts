// SPDX-License-Identifier: GPL-3.0-or-later
// Image annotations (ADR-0031 §11, item 10): shapes stored in the image block's `overlay`,
// never baked into pixels. Coordinates are in the 0–1 range of the shown (turned, mirrored,
// cropped) frame; stroke widths and text sizes are fractions of the frame's width. The same
// SVG is drawn here and by the backend (`overlay.rs`: reports, view_image, Copy image); the
// fixture `fixtures/overlay.json` holds both to the same output.
import { frameSize, shownSize, turnedSize, type Crop, type ImageAttrs } from "./imageEdit";

export type ShapeType = "arrow" | "line" | "rect" | "ellipse" | "text" | "leader";
export const SHAPE_TYPES: ShapeType[] = ["arrow", "line", "rect", "ellipse", "text", "leader"];

/** One annotation. Lines, arrows and leaders run from (x1, y1) to (x2, y2) (an arrow's head and
 *  a leader's point are at the first end for a leader, the second for an arrow); a box or ellipse
 *  fills the box between them; text sits at (x1, y1), its left end, centred on that line; a
 *  leader's text at (x2, y2). */
export interface Shape {
  id: string;
  type: ShapeType;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  color: string;
  /** Stroke width, as a fraction of the frame's width. */
  width: number;
  text: string;
  /** Text size, as a fraction of the frame's width. */
  size: number;
}

export const COLORS = ["#d62728", "#ff7f0e", "#ffd400", "#2ca02c", "#1f77b4", "#000000", "#ffffff"];
export const WIDTHS: { label: string; value: number }[] = [
  { label: "Thin", value: 0.002 },
  { label: "Medium", value: 0.004 },
  { label: "Thick", value: 0.008 },
];
export const SIZES: { label: string; value: number }[] = [
  { label: "S", value: 0.022 },
  { label: "M", value: 0.032 },
  { label: "L", value: 0.048 },
];

const r4 = (n: number) => Math.round(n * 1e4) / 1e4;
const finite = (n: unknown, d: number) => (typeof n === "number" && Number.isFinite(n) ? n : d);

/** A stored shape with every key, in the order written (unknown types are kept as they are). */
export function normalize(s: Partial<Shape> & Record<string, unknown>): Shape {
  return {
    id: String(s.id ?? ""),
    type: s.type as ShapeType,
    x1: r4(finite(s.x1, 0)),
    y1: r4(finite(s.y1, 0)),
    x2: r4(finite(s.x2, 0)),
    y2: r4(finite(s.y2, 0)),
    color: /^#[0-9a-f]{6}$/i.test(String(s.color)) ? String(s.color).toLowerCase() : COLORS[0],
    width: r4(Math.min(0.05, Math.max(0.0005, finite(s.width, WIDTHS[1].value)))),
    text: String(s.text ?? ""),
    size: r4(Math.min(0.2, Math.max(0.005, finite(s.size, SIZES[1].value)))),
  };
}

/** The block's shapes (anything that isn't an object is dropped). */
export function shapesOf(overlay: unknown): Shape[] {
  return Array.isArray(overlay) ? overlay.filter((s) => s && typeof s === "object").map(normalize) : [];
}

/** How many of them this build can't draw. */
export const unknownShapes = (shapes: Shape[]) => shapes.filter((s) => !SHAPE_TYPES.includes(s.type)).length;

/** A number in the SVG: at most two decimals, no trailing zeros (as overlay.rs writes it). */
export function num(n: number): string {
  const s = (Math.round(n * 100) / 100).toFixed(2).replace(/\.?0+$/, "");
  return s === "-0" ? "0" : s;
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** An arrowhead at (x, y), pointing from (fx, fy): the polygon and where the line should stop. */
function head(fx: number, fy: number, x: number, y: number, sw: number, frameW: number): { poly: string; bx: number; by: number } {
  const len = Math.hypot(x - fx, y - fy) || 1;
  const l = Math.min(len * 0.6, sw * 4 + frameW * 0.012);
  const ux = (x - fx) / len;
  const uy = (y - fy) / len;
  const bx = x - ux * l;
  const by = y - uy * l;
  const h = l * 0.45;
  const pts = [
    [x, y],
    [bx - uy * h, by + ux * h],
    [bx + uy * h, by - ux * h],
  ];
  return { poly: pts.map(([a, b]) => `${num(a)},${num(b)}`).join(" "), bx, by };
}

/** Inter's advance widths for U+0020 to U+007E, in ems (to 3 places); overlay.rs has the same. */
const ADVANCE = [
  0.281, 0.288, 0.466, 0.633, 0.642, 0.982, 0.644, 0.3, 0.365, 0.365, 0.501, 0.662, 0.288, 0.46, 0.288, 0.36, 0.631, 0.407, 0.61,
  0.618, 0.646, 0.593, 0.62, 0.566, 0.619, 0.62, 0.288, 0.302, 0.662, 0.662, 0.662, 0.511, 0.966, 0.69, 0.654, 0.73, 0.722, 0.601,
  0.59, 0.746, 0.743, 0.269, 0.571, 0.672, 0.565, 0.903, 0.753, 0.765, 0.639, 0.765, 0.644, 0.642, 0.646, 0.744, 0.69, 0.985, 0.682,
  0.679, 0.629, 0.365, 0.36, 0.365, 0.471, 0.456, 0.323, 0.562, 0.612, 0.571, 0.612, 0.583, 0.37, 0.613, 0.591, 0.242, 0.242, 0.549,
  0.242, 0.876, 0.591, 0.6, 0.612, 0.612, 0.376, 0.528, 0.327, 0.591, 0.562, 0.818, 0.546, 0.562, 0.552, 0.426, 0.333, 0.426, 0.662,
];

const wide = (u: number) =>
  (u >= 0x1100 && u <= 0x115f) || (u >= 0x2e80 && u <= 0xa4cf) || (u >= 0xac00 && u <= 0xd7a3) || (u >= 0xf900 && u <= 0xfaff) ||
  (u >= 0xfe30 && u <= 0xfe4f) || (u >= 0xff00 && u <= 0xff60) || (u >= 0xffe0 && u <= 0xffe6) || (u >= 0x1f300 && u <= 0x1faff) ||
  (u >= 0x20000 && u <= 0x3fffd);

/** A line's width in ems, estimated: Inter's advances for ASCII, 1 for wide (CJK, emoji)
 *  characters and 0.6 for the rest. The same arithmetic as overlay.rs, so both place a label in
 *  the same spot (REP-12). */
export function emWidth(line: string): number {
  let w = 0;
  for (const ch of line) {
    const u = ch.codePointAt(0)!;
    w += u >= 0x20 && u < 0x7f ? ADVANCE[u - 0x20] : wide(u) ? 1 : 0.6;
  }
  return w;
}

/** How far to move `lo..hi` so it lies within `0..len` with `pad` to spare: not at all when it
 *  does; to the start when it can't fit (the rest is clipped, the same everywhere). */
function intoFrame(lo: number, hi: number, len: number, pad: number): number {
  if (hi - lo + 2 * pad > len || lo < pad) return pad - lo;
  if (hi > len - pad) return len - pad - hi;
  return 0;
}

/** The labels in `shapes` too large for a `w` × `h` frame: they start at its top left corner
 *  and are clipped (the annotate dialog says so). */
export function labelsTooLarge(shapes: Shape[], w: number, h: number): string[] {
  return shapes
    .filter((s) => (s.type === "text" || s.type === "leader") && s.text.trim() !== "")
    .filter((s) => {
      const size = s.size * w;
      const lines = s.text.split("\n");
      const width = Math.max(...lines.map((l) => emWidth(l) * size));
      const height = (lines.length - 1) * size * 1.2 + size;
      return width + 0.4 * size > w || height + 0.4 * size > h;
    })
    .map((s) => s.text);
}

/** A label's lines at (`x`, `y`), kept inside the `w` × `h` frame (REP-12): moved in from an
 *  edge it would run past, so the editor, the report, view_image and Copy image all show all
 *  of it; a label larger than the frame starts at its top left corner and is clipped. */
function text(t: string, x: number, y: number, size: number, color: string, anchor: "start" | "end", w: number, h: number): string {
  const lines = t.split("\n");
  const lh = size * 1.2;
  let top = y - ((lines.length - 1) * lh) / 2 + size * 0.35;
  const pad = size * 0.2;
  let width = 0;
  for (const line of lines) width = Math.max(width, emWidth(line) * size);
  const lo = anchor === "end" ? x - width : x;
  x = x + intoFrame(lo, lo + width, w, pad);
  top = top + intoFrame(top - size * 0.75, top + (lines.length - 1) * lh + size * 0.25, h, pad);
  const halo = color === "#ffffff" ? "#000000" : "#ffffff";
  const common = `font-family="Inter, Helvetica, Arial, sans-serif" font-size="${num(size)}" text-anchor="${anchor}"`;
  return lines
    .map((line, i) => {
      const yy = num(top + i * lh);
      const body = esc(line);
      return (
        `<text x="${num(x)}" y="${yy}" ${common} fill="none" stroke="${halo}" stroke-width="${num(size * 0.18)}" stroke-linejoin="round">${body}</text>` +
        `<text x="${num(x)}" y="${yy}" ${common} fill="${color}">${body}</text>`
      );
    })
    .join("");
}

/** The shapes as SVG markup over a frame of `w` × `h` (its shown pixels). Empty: no overlay. */
export function overlaySvg(shapes: Shape[], w: number, h: number): string {
  const drawn = shapes.filter((s) => SHAPE_TYPES.includes(s.type));
  if (!drawn.length || w <= 0 || h <= 0) return "";
  const parts = drawn.map((s) => {
    const [x1, y1, x2, y2] = [s.x1 * w, s.y1 * h, s.x2 * w, s.y2 * h];
    const sw = s.width * w;
    const stroke = `stroke="${s.color}" stroke-width="${num(sw)}" stroke-linecap="round" fill="none"`;
    switch (s.type) {
      case "line":
        return `<line x1="${num(x1)}" y1="${num(y1)}" x2="${num(x2)}" y2="${num(y2)}" ${stroke}/>`;
      case "arrow": {
        const a = head(x1, y1, x2, y2, sw, w);
        return `<line x1="${num(x1)}" y1="${num(y1)}" x2="${num(a.bx)}" y2="${num(a.by)}" ${stroke}/><polygon points="${a.poly}" fill="${s.color}"/>`;
      }
      case "rect": {
        const [x, y] = [Math.min(x1, x2), Math.min(y1, y2)];
        return `<rect x="${num(x)}" y="${num(y)}" width="${num(Math.abs(x2 - x1))}" height="${num(Math.abs(y2 - y1))}" ${stroke}/>`;
      }
      case "ellipse":
        return `<ellipse cx="${num((x1 + x2) / 2)}" cy="${num((y1 + y2) / 2)}" rx="${num(Math.abs(x2 - x1) / 2)}" ry="${num(Math.abs(y2 - y1) / 2)}" ${stroke}/>`;
      case "text":
        return text(s.text, x1, y1, s.size * w, s.color, "start", w, h);
      case "leader": {
        const a = head(x2, y2, x1, y1, sw, w);
        const gap = s.size * w * 0.3;
        const right = x2 >= x1;
        return (
          `<line x1="${num(x2)}" y1="${num(y2)}" x2="${num(a.bx)}" y2="${num(a.by)}" ${stroke}/><polygon points="${a.poly}" fill="${s.color}"/>` +
          text(s.text, x2 + (right ? gap : -gap), y2, s.size * w, s.color, right ? "start" : "end", w, h)
        );
      }
      default:
        return "";
    }
  });
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${num(w)} ${num(h)}" width="${num(w)}" height="${num(h)}" overflow="hidden">${parts.join("")}</svg>`;
}

// ---- Keeping annotations on the picture through edits ----

type Frame = Pick<ImageAttrs, "px" | "orient" | "flip" | "crop" | "angle">;

/** The free rotation as the renderer has it (hundredths of a degree), in radians. */
const radians = (a: Frame) => ((Math.round(Math.min(180, Math.max(-180, a.angle ?? 0)) * 100) / 100) * Math.PI) / 180;

/** A point of the shown frame (0–1) as a point of the stored image (0–1 of its own size). */
export function toSource(a: Frame, [fx, fy]: [number, number]): [number, number] {
  const [W, H] = turnedSize(a);
  const [FW, FH] = frameSize(a);
  const c: Crop = a.crop ?? [0, 0, FW, FH];
  let x = c[0] + fx * c[2];
  let y = c[1] + fy * c[3];
  // Undo the free rotation (clockwise about the centre, on a canvas of the frame's size).
  const t = radians(a);
  if (t) {
    const [dx, dy] = [x - FW / 2, y - FH / 2];
    [x, y] = [dx * Math.cos(t) + dy * Math.sin(t) + W / 2, -dx * Math.sin(t) + dy * Math.cos(t) + H / 2];
  }
  if (a.flip) x = W - x;
  // Undo the clockwise quarter turns, one at a time: (x, y) in a w × h image came from
  // (y, h' − x) in the image before the turn, whose height h' is this one's width.
  let [px, py, w, h] = [x, y, W, H];
  for (let i = 0; i < ((a.orient % 4) + 4) % 4; i++) {
    [px, py] = [py, w - px];
    [w, h] = [h, w];
  }
  return [px / a.px[0], py / a.px[1]];
}

/** A point of the stored image (0–1) as a point of the shown frame (0–1). */
export function toFrame(a: Frame, [u, v]: [number, number]): [number, number] {
  let [x, y, w, h] = [u * a.px[0], v * a.px[1], a.px[0], a.px[1]];
  for (let i = 0; i < ((a.orient % 4) + 4) % 4; i++) {
    [x, y] = [h - y, x];
    [w, h] = [h, w];
  }
  if (a.flip) x = w - x;
  const [FW, FH] = frameSize(a);
  const t = radians(a);
  if (t) {
    const [dx, dy] = [x - w / 2, y - h / 2];
    [x, y] = [dx * Math.cos(t) - dy * Math.sin(t) + FW / 2, dx * Math.sin(t) + dy * Math.cos(t) + FH / 2];
  }
  const c: Crop = a.crop ?? [0, 0, FW, FH];
  return [(x - c[0]) / c[2], (y - c[1]) / c[3]];
}

/** The shapes moved from the frame `before` to the frame `after`, so each stays on the same part
 *  of the picture; sizes keep their size on the picture. A box stays a box (quarter turns). */
export function reframe(shapes: Shape[], before: Frame, after: Frame): Shape[] {
  const wb = (shownSize(before)[0] / before.px[0]) * (before.orient % 2 ? before.px[0] / before.px[1] : 1);
  const wa = (shownSize(after)[0] / after.px[0]) * (after.orient % 2 ? after.px[0] / after.px[1] : 1);
  const k = wa > 0 ? wb / wa : 1;
  return shapes.map((s) => {
    if (!SHAPE_TYPES.includes(s.type)) return s;
    const [x1, y1] = toFrame(after, toSource(before, [s.x1, s.y1]));
    const [x2, y2] = toFrame(after, toSource(before, [s.x2, s.y2]));
    return normalize({ ...s, x1, y1, x2, y2, width: s.width * k, size: s.size * k });
  });
}

/** An edit of the block's attributes that keeps its annotations on the picture: a change of
 *  turn, mirror or crop moves them (unless it sets `overlay` itself). */
export function withOverlay(a: ImageAttrs & { overlay?: unknown }, change: Partial<ImageAttrs> & { overlay?: unknown }): Partial<ImageAttrs> & { overlay?: unknown } {
  const shapes = shapesOf(a.overlay);
  if (!shapes.length || "overlay" in change) return change;
  const moves = (["orient", "flip", "crop", "px", "angle"] as const).some((k) => k in change && JSON.stringify(change[k]) !== JSON.stringify(a[k]));
  if (!moves) return change;
  return { ...change, overlay: reframe(shapes, a, { ...a, ...change }) };
}
