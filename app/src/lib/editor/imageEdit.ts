// SPDX-License-Identifier: GPL-3.0-or-later
// Image block edits (ADR-0031): every edit is a change of attributes, never of pixels. The
// shown image is the asset turned `orient` quarter turns clockwise, then mirrored if `flip`,
// then cropped by `crop` (in the shown image's pixels), as `images::render` does.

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
}

/** The pixel size after turning and mirroring (before the crop). */
export function turnedSize(a: Pick<ImageAttrs, "px" | "orient">): [number, number] {
  return a.orient % 2 === 1 ? [a.px[1], a.px[0]] : [a.px[0], a.px[1]];
}

/** The pixel size as shown: turned, then cropped. */
export function shownSize(a: Pick<ImageAttrs, "px" | "orient" | "crop">): [number, number] {
  return a.crop ? [a.crop[2], a.crop[3]] : turnedSize(a);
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
  const [W, H] = turnedSize(a);
  const [x, y, w, h] = a.crop;
  // In the shown frame: clockwise maps (x, y) to (H − y − h, x); anticlockwise to (y, W − x − w).
  const crop: Crop = dir === 1 ? [H - y - h, x, h, w] : [y, W - x - w, h, w];
  return { orient, crop };
}

/** Mirror the shown image left to right; a crop keeps the same part. */
export function flip(a: ImageAttrs): Partial<ImageAttrs> {
  if (!a.crop) return { flip: !a.flip };
  const [W] = turnedSize(a);
  const [x, y, w, h] = a.crop;
  return { flip: !a.flip, crop: [W - x - w, y, w, h] };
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

/** The document's default print resolution until it's a document setting (ADR-0031 §5). */
export const DEFAULT_DPI = 200;

/** Below this, a printed image looks soft: the info strip says so. */
export const SOFT_DPI = 150;

/** How the image prints: its width in inches, and the resolution its pixels give at that size
 *  (`dpi` caps what the report uses; this is what the pixels allow). */
export function printed(a: ImageAttrs, paper: string): { inches: number; dpi: number } {
  const inches = a.width * textWidthIn(paper);
  const [w] = shownSize(a);
  return { inches, dpi: Math.round(w / inches) };
}

/** A short "PNG · 3840 × 2160 · 1.4 MB · 4.8 in at 400 dpi" line for the info strip. */
export function describe(a: ImageAttrs, paper: string, bytes: number | null, size: (n: number) => string): { text: string; soft: boolean } {
  const fmt = a.mime.replace("image/", "").toUpperCase() || "Image";
  const [w, h] = shownSize(a);
  const p = printed(a, paper);
  const target = a.dpi ?? DEFAULT_DPI;
  const parts = [fmt, `${w} × ${h} px`];
  if (bytes != null) parts.push(size(bytes));
  parts.push(`prints ${p.inches.toFixed(1)} in wide at ${Math.min(p.dpi, target)} dpi`);
  if (a.reduced) parts.push(`reduced on import from ${a.reduced[0]} × ${a.reduced[1]}`);
  return { text: parts.join(" · "), soft: p.dpi < SOFT_DPI };
}
