// SPDX-License-Identifier: GPL-3.0-or-later
// Image block edits (ADR-0031): every edit is a change of attributes, never of pixels. The
// shown image is the asset turned `orient` quarter turns clockwise, then mirrored if `flip`,
// then turned `angle` degrees clockwise on a canvas that holds all of it (its *frame*), then
// cropped by `crop` (in the frame's pixels), then adjusted, as `images::render` does.

export type Crop = [number, number, number, number];

export interface ImageAttrs {
  asset: string;
  mime: string;
  px: [number, number];
  orient: number;
  flip: boolean;
  crop: Crop | null;
  width: number;
  dpi: number | null;
  caption: string;
  alt: string;
  origin: string;
  reduced: [number, number] | null;
  /** Annotations (ADR-0031 §11; `overlay.ts`), in the shown frame's coordinates. */
  overlay?: unknown;
  /** Free rotation, degrees clockwise (ADR-0031 item 12); 0 if absent. */
  angle?: number;
  /** Brightness and contrast, −1 to 1 each; null: as stored. */
  adjust?: Adjust | null;
}

export interface Adjust {
  brightness: number;
  contrast: number;
}

/** The size of `w` × `h` turned `angle` degrees, on a canvas that holds all of it (as
 *  `images::rotated_size`, which works in hundredths of a degree). */
export function rotatedSize(w: number, h: number, angle: number): [number, number] {
  const a = Math.round(Math.min(180, Math.max(-180, angle || 0)) * 100);
  if (a === 0) return [w, h];
  const t = ((a / 100) * Math.PI) / 180;
  const [c, s] = [Math.abs(Math.cos(t)), Math.abs(Math.sin(t))];
  return [Math.max(1, Math.round(w * c + h * s)), Math.max(1, Math.round(w * s + h * c))];
}

/** The frame a crop is measured in: turned, mirrored and rotated `angle`, uncropped. */
export function frameSize(a: Pick<ImageAttrs, "px" | "orient" | "angle">): [number, number] {
  const [w, h] = turnedSize(a);
  return rotatedSize(w, h, a.angle ?? 0);
}

/** The largest crop of the turned image's own shape that holds no corner of the canvas after
 *  turning it `angle` degrees: what straightening shows. */
export function straightenCrop(a: Pick<ImageAttrs, "px" | "orient">, angle: number): Crop | null {
  if (!angle) return null;
  const [W, H] = turnedSize(a);
  const [FW, FH] = rotatedSize(W, H, angle);
  const t = (Math.abs(angle) * Math.PI) / 180;
  const [c, s] = [Math.cos(t), Math.sin(t)];
  const k = Math.min(W / (W * c + H * s), H / (W * s + H * c));
  const [w, h] = [Math.floor(W * k), Math.floor(H * k)];
  return [Math.round((FW - w) / 2), Math.round((FH - h) / 2), w, h];
}

/** The pixel size after turning and mirroring (before the crop). */
export function turnedSize(a: Pick<ImageAttrs, "px" | "orient">): [number, number] {
  return a.orient % 2 === 1 ? [a.px[1], a.px[0]] : [a.px[0], a.px[1]];
}

/** The pixel size as shown: turned, then cropped. */
export function shownSize(a: Pick<ImageAttrs, "px" | "orient" | "crop" | "angle">): [number, number] {
  return a.crop ? [a.crop[2], a.crop[3]] : frameSize(a);
}

/**
 * Turn the shown image a quarter turn: `dir` 1 clockwise, -1 anticlockwise. The mirror is
 * applied after the turn, so a mirrored image turns the other way in `orient` to look turned
 * the way the user asked. A crop turns with the image, so the same part stays shown.
 */
export function rotate(a: ImageAttrs, dir: 1 | -1): Partial<ImageAttrs> {
  const step = a.flip ? -dir : dir;
  const orient = (((a.orient + step) % 4) + 4) % 4;
  if (!a.crop) return { orient };
  const [W, H] = frameSize(a);
  const [x, y, w, h] = a.crop;
  // In the shown frame: clockwise maps (x, y) to (H − y − h, x); anticlockwise to (y, W − x − w).
  const crop: Crop = dir === 1 ? [H - y - h, x, h, w] : [y, W - x - w, h, w];
  return { orient, crop };
}

/** Mirror the shown image left to right; a crop keeps the same part. The mirror comes before
 *  the free rotation, so a rotation turns the other way to keep looking the same. */
export function flip(a: ImageAttrs): Partial<ImageAttrs> {
  const angle = a.angle ? { angle: -a.angle } : {};
  if (!a.crop) return { flip: !a.flip, ...angle };
  const [W] = frameSize(a);
  const [x, y, w, h] = a.crop;
  return { flip: !a.flip, ...angle, crop: [W - x - w, y, w, h] };
}

/** Reset edits: the image as it was stored (its own orientation), uncropped. Width, caption and
 *  resolution stay: they're layout, not edits of the picture. */
export function resetEdits(natural: { orient: number; flip: boolean }): Partial<ImageAttrs> {
  return { orient: natural.orient, flip: natural.flip, crop: null, angle: 0, adjust: null };
}

/** Whether `a` has edits that Reset would undo. */
export function hasEdits(a: ImageAttrs, natural: { orient: number; flip: boolean } | null): boolean {
  const n = natural ?? { orient: 0, flip: false };
  return a.crop !== null || a.orient !== n.orient || a.flip !== n.flip || !!a.angle || !!a.adjust;
}

/** A rectangle in the crop dialog's box (CSS pixels): Cropper's selection. */
export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** The crop a selection in a `box` (the turned image drawn at that size) stands for, in the
 *  turned image's pixels; `null` when it covers the whole image. */
export function cropFromRect(r: Rect, box: [number, number], turned: [number, number]): Crop | null {
  const [W, H] = turned;
  const sx = W / box[0];
  const sy = H / box[1];
  const x0 = Math.min(W - 1, Math.max(0, Math.round(r.x * sx)));
  const y0 = Math.min(H - 1, Math.max(0, Math.round(r.y * sy)));
  const x1 = Math.min(W, Math.max(x0 + 1, Math.round((r.x + r.width) * sx)));
  const y1 = Math.min(H, Math.max(y0 + 1, Math.round((r.y + r.height) * sy)));
  if (x0 === 0 && y0 === 0 && x1 === W && y1 === H) return null;
  return [x0, y0, x1 - x0, y1 - y0];
}

/** The selection that shows `crop` (the whole box when `null`). */
export function rectFromCrop(crop: Crop | null, box: [number, number], turned: [number, number]): Rect {
  if (!crop) return { x: 0, y: 0, width: box[0], height: box[1] };
  const sx = box[0] / turned[0];
  const sy = box[1] / turned[1];
  return { x: crop[0] * sx, y: crop[1] * sy, width: crop[2] * sx, height: crop[3] * sy };
}

/** `r` kept inside the box: a move is pushed back in; a resize is cut at the edge. A change
 *  with a fixed aspect that would need cutting gives `null` (refused, Cropper keeps the last). */
export function clampRect(r: Rect, box: [number, number], prev: Rect, fixedAspect: boolean): Rect | null {
  const eps = 0.5;
  const inside = r.x >= -eps && r.y >= -eps && r.x + r.width <= box[0] + eps && r.y + r.height <= box[1] + eps;
  if (inside) return r;
  const moved = Math.abs(r.width - prev.width) < eps && Math.abs(r.height - prev.height) < eps;
  if (moved) {
    return { ...r, x: Math.min(Math.max(0, r.x), box[0] - r.width), y: Math.min(Math.max(0, r.y), box[1] - r.height) };
  }
  if (fixedAspect) return null;
  const x = Math.max(0, r.x);
  const y = Math.max(0, r.y);
  return { x, y, width: Math.min(r.x + r.width, box[0]) - x, height: Math.min(r.y + r.height, box[1]) - y };
}

/** The crop dialog's aspect presets; `original` is the uncropped image's own. */
export const ASPECTS: { label: string; ratio: number | "original" | null }[] = [
  { label: "Free", ratio: null },
  { label: "Original", ratio: "original" },
  { label: "1:1", ratio: 1 },
  { label: "4:3", ratio: 4 / 3 },
  { label: "3:4", ratio: 3 / 4 },
  { label: "16:9", ratio: 16 / 9 },
];

/** A selection of aspect `ratio` (width / height) with about `r`'s area, centred where `r` is,
 *  inside the box. */
export function fitAspect(r: Rect, ratio: number, box: [number, number]): Rect {
  const area = Math.max(1, r.width * r.height);
  let width = Math.sqrt(area * ratio);
  let height = width / ratio;
  const k = Math.min(1, box[0] / width, box[1] / height);
  width *= k;
  height *= k;
  const cx = r.x + r.width / 2;
  const cy = r.y + r.height / 2;
  return {
    x: Math.min(Math.max(0, cx - width / 2), box[0] - width),
    y: Math.min(Math.max(0, cy - height / 2), box[1] - height),
    width,
    height,
  };
}

/** The block after "Reduce stored size…" stored `v` (the image as shown, smaller): the new
 *  asset needs no turn or crop. `reduced` says what it was reduced from; a re-encode at the
 *  same size keeps what the block said before when nothing was cropped or turned. */
export function afterReduce(
  a: ImageAttrs,
  v: { asset: string; mime: string; px: [number, number]; reduced: [number, number] | null },
): Partial<ImageAttrs> {
  const sameSize = !!v.reduced && v.reduced[0] === v.px[0] && v.reduced[1] === v.px[1];
  const untouched = !a.crop && a.orient === 0 && !a.flip;
  const reduced = sameSize ? (untouched ? a.reduced : null) : v.reduced;
  // The new image is the old frame, so annotations stay where they are.
  return { asset: v.asset, mime: v.mime, px: v.px, orient: 0, flip: false, crop: null, reduced, overlay: a.overlay ?? [], angle: 0, adjust: null };
}

/** A new file for the block (Replace…, Reload from file). */
export interface NewImage {
  asset: string;
  mime: string;
  px: [number, number];
  /** Its own orientation. */
  orient: number;
  flip: boolean;
  reduced: [number, number] | null;
  origin: string;
}

const sameOwnTurn = (natural: { orient: number; flip: boolean } | null, img: NewImage) =>
  (natural?.orient ?? 0) === img.orient && (natural?.flip ?? false) === img.flip;

/** The block's crop would need a choice: the new image has another size (a crop at the same
 *  size stays as it is). */
export function cropNeedsChoice(a: ImageAttrs, natural: { orient: number; flip: boolean } | null, img: NewImage): boolean {
  return !!a.crop && sameOwnTurn(natural, img) && (a.px[0] !== img.px[0] || a.px[1] !== img.px[1]);
}

/**
 * Point the block at another file (Replace…, Reload from file, ADR-0031 §8). The caption,
 * alt text, width and print resolution stay. The turns and mirror stay while the new file has
 * the same own orientation as the old (`natural`), else it shows as it is. A crop stays at the
 * same pixel size; at another size it's scaled to the new one (`"scale"`) or dropped.
 */
export function swapImage(
  a: ImageAttrs,
  natural: { orient: number; flip: boolean } | null,
  img: NewImage,
  crop: "scale" | "reset" = "reset",
): Partial<ImageAttrs> {
  const file = { asset: img.asset, mime: img.mime, px: img.px, reduced: img.reduced, origin: img.origin || a.origin };
  if (!sameOwnTurn(natural, img)) return { ...file, orient: img.orient, flip: img.flip, crop: null };
  if (!a.crop || (a.px[0] === img.px[0] && a.px[1] === img.px[1])) return file;
  if (crop === "reset") return { ...file, crop: null };
  const [w0, h0] = frameSize(a);
  const [w1, h1] = frameSize({ px: img.px, orient: a.orient, angle: a.angle });
  const [x, y, w, h] = a.crop;
  const sx = w1 / w0;
  const sy = h1 / h0;
  const nx = Math.min(w1 - 1, Math.round(x * sx));
  const ny = Math.min(h1 - 1, Math.round(y * sy));
  const scaled: Crop = [nx, ny, Math.max(1, Math.min(w1 - nx, Math.round(w * sx))), Math.max(1, Math.min(h1 - ny, Math.round(h * sy)))];
  return { ...file, crop: scaled };
}

/** An image block's text attributes in one line, for a proposal card (agents change only
 *  these: ADR-0031 §9). */
export function imageSummary(a: Partial<ImageAttrs>): string {
  const parts = [`Image “${a.caption || "no caption"}”`];
  if (a.alt) parts.push(`alt “${a.alt}”`);
  parts.push(`${Math.round((a.width ?? 1) * 100)} % wide`);
  if (a.crop) parts.push(`cropped to ${a.crop[2]} × ${a.crop[3]} at (${a.crop[0]}, ${a.crop[1]})`);
  if (a.asset) parts.push(`file ${a.asset.slice(0, 8)}`);
  return parts.join(" · ");
}

/** Width snaps: fractions of the text width a figure is usually given. */
export const WIDTH_SNAPS = [0.25, 1 / 3, 0.5, 2 / 3, 0.75, 1];

/** A dragged width (a fraction of the text width): clamped to 10–100 %, snapped when within
 *  3 % of a snap unless `free`, and rounded to four places. */
export function snapWidth(frac: number, free = false): number {
  let w = Math.min(1, Math.max(0.1, frac));
  if (!free) {
    const near = WIDTH_SNAPS.find((s) => Math.abs(s - w) <= 0.03);
    if (near !== undefined) w = near;
  }
  return Math.round(w * 1e4) / 1e4;
}

/** The report's text width in inches: the page less 2 cm margins each side (calc-package.typ). */
export function textWidthIn(paper: "us-letter" | "a4" | string): number {
  const page = paper === "a4" ? 21.0 : 21.59;
  return (page - 4) / 2.54;
}

/** The default print resolution (Document settings → Report → Images; ADR-0031 §5). */
export const DEFAULT_DPI = 200;

/** Below this, a printed image looks soft: the info strip says so. */
export const SOFT_DPI = 150;

/** Resolutions an image can set for itself (`null`: the document's). */
export const DPI_CHOICES = [150, 200, 300, 600];

/** How the image prints: its width in inches, and the resolution its pixels give at that size
 *  (`dpi` caps what the report uses; this is what the pixels allow). */
export function printed(a: ImageAttrs, paper: string): { inches: number; dpi: number } {
  const inches = a.width * textWidthIn(paper);
  const [w] = shownSize(a);
  return { inches, dpi: Math.round(w / inches) };
}

/** A short "PNG · 3840 × 2160 · 1.4 MB · 4.8 in at 400 dpi" line for the info strip. */
export function describe(
  a: ImageAttrs,
  paper: string,
  bytes: number | null,
  size: (n: number) => string,
  defaultDpi = DEFAULT_DPI,
): { text: string; soft: boolean } {
  // An SVG (ADR-0031 item 13) is drawn at whatever size is needed: never soft.
  const vector = a.mime === "image/svg+xml";
  const fmt = vector ? "SVG (vector)" : a.mime.replace("image/", "").toUpperCase() || "Image";
  const [w, h] = shownSize(a);
  const p = printed(a, paper);
  const target = a.dpi ?? defaultDpi;
  const parts = [fmt, `${w} × ${h} px`];
  if (bytes != null) parts.push(size(bytes));
  parts.push(`prints ${p.inches.toFixed(1)} in wide at ${vector ? target : Math.min(p.dpi, target)} dpi`);
  if (a.reduced) parts.push(`reduced from ${a.reduced[0]} × ${a.reduced[1]}`);
  if (a.angle) parts.push(`straightened ${a.angle > 0 ? "+" : ""}${a.angle}°`);
  if (a.adjust) {
    const pct = (x: number) => `${x > 0 ? "+" : ""}${Math.round(x * 100)} %`;
    parts.push(`brightness ${pct(a.adjust.brightness)}, contrast ${pct(a.adjust.contrast)}`);
  }
  return { text: parts.join(" · "), soft: !vector && p.dpi < SOFT_DPI };
}
