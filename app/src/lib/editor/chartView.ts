// SPDX-License-Identifier: GPL-3.0-or-later
// A calc's chart in the editor (ADR-0050 §3): drawn from the engine's samples with the SVG DOM
// (no markup strings), in the theme's colours, with a probe under the pointer. Reports draw
// the same chart with cruncha-chart's SVG; the tick rules here are that crate's.
import type { Chart, ChartProbe, ChartSeries } from "../api";

const NS = "http://www.w3.org/2000/svg";
export const WIDTH = 600;
export const HEIGHT = 340;
const LEFT = 64;
const RIGHT = 16;
const TOP = 30;
const BOTTOM = 44;

/** Round tick values over `range` (1, 2, 2.5 or 5 × 10ⁿ apart); a log axis ticks each decade. */
export function ticks(range: [number, number], log: boolean, target: number): number[] {
  if (log) {
    const lo = Math.floor(Math.log10(range[0]));
    const hi = Math.ceil(Math.log10(range[1]));
    const n = Math.min(Math.max(hi - lo, 1), 30);
    return Array.from({ length: n + 1 }, (_, k) => 10 ** (lo + k));
  }
  const span = range[1] - range[0];
  const raw = span / Math.max(target, 1);
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => span / s <= target + 0.5) ?? 10 * mag;
  const first = Math.floor(range[0] / step);
  const last = Math.ceil(range[1] / step);
  const out: number[] = [];
  for (let k = 0; k <= Math.min(last - first, 100); k++) out.push(clean((first + k) * step));
  return out;
}

function clean(x: number): number {
  if (x === 0) return 0;
  const digits = 12 - Math.floor(Math.log10(Math.abs(x)));
  const f = 10 ** Math.min(Math.max(digits, -300), 300);
  return Math.round(x * f) / f;
}

/** A tick or probe label: up to six significant digits, an exponent for the very large and small. */
export function label(x: number): string {
  if (x === 0) return "0";
  const a = Math.abs(x);
  if (a < 1e-4 || a >= 1e7) {
    const e = Math.floor(Math.log10(a));
    return `${trim(clean(x / 10 ** e).toFixed(5))}e${e}`;
  }
  const decimals = Math.min(Math.max(5 - Math.floor(Math.log10(a)), 0), 10);
  return trim(x.toFixed(decimals));
}

function trim(s: string): string {
  return s.includes(".") ? s.replace(/0+$/, "").replace(/\.$/, "") : s;
}

/** The ranges the axes show: the data's, zero for `fromZero`, the fixed y limits. */
export function bounds(c: Chart): { x: [number, number]; y: [number, number] } {
  let x: [number, number] = [Infinity, -Infinity];
  let y: [number, number] = [Infinity, -Infinity];
  for (const s of c.series)
    for (const [px, py] of s.points) {
      if ((c.x.log && px <= 0) || (c.y.log && py <= 0)) continue;
      x = [Math.min(x[0], px), Math.max(x[1], px)];
      y = [Math.min(y[0], py), Math.max(y[1], py)];
    }
  if (!Number.isFinite(x[0])) return { x: [0, 1], y: [0, 1] };
  if (c.fromZero && !c.y.log) y = [Math.min(y[0], 0), Math.max(y[1], 0)];
  if (c.yRange) y = [c.yRange[0], c.yRange[1]];
  return { x: widen(x, c.x.log), y: widen(y, c.y.log) };
}

function widen(r: [number, number], log: boolean): [number, number] {
  if (r[1] > r[0]) return r;
  if (log) return [r[0] / 10, r[0] * 10];
  const d = r[0] === 0 ? 1 : Math.abs(r[0]) * 0.1;
  return [r[0] - d, r[0] + d];
}

function title(name: string, unit: string): string {
  if (!unit) return name;
  return name ? `${name} (${unit})` : `(${unit})`;
}

function el<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string | number>, parent?: Element): SVGElementTagNameMap[K] {
  const e = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  parent?.append(e);
  return e;
}

/** Where the plot puts values, and back. */
export interface Frame {
  x: [number, number];
  y: [number, number];
  px(v: number): number;
  py(v: number): number;
  dataX(px: number): number;
}

export function frame(c: Chart): Frame {
  const b = bounds(c);
  const xt = ticks(b.x, c.x.log, 8);
  const yt = ticks(b.y, c.y.log, 6);
  const xr: [number, number] = [Math.min(xt[0], b.x[0]), Math.max(xt[xt.length - 1], b.x[1])];
  const yr: [number, number] = c.yRange ? [c.yRange[0], c.yRange[1]] : [Math.min(yt[0], b.y[0]), Math.max(yt[yt.length - 1], b.y[1])];
  const pw = WIDTH - LEFT - RIGHT;
  const ph = HEIGHT - TOP - BOTTOM;
  const f = (v: number, r: [number, number], log: boolean) =>
    log ? (Math.log10(Math.max(v, Number.MIN_VALUE)) - Math.log10(r[0])) / (Math.log10(r[1]) - Math.log10(r[0])) : (v - r[0]) / (r[1] - r[0]);
  return {
    x: xr,
    y: yr,
    px: (v) => LEFT + f(v, xr, c.x.log) * pw,
    py: (v) => TOP + (1 - f(v, yr, c.y.log)) * ph,
    dataX: (p) => {
      const t = (p - LEFT) / pw;
      return c.x.log ? 10 ** (Math.log10(xr[0]) + t * (Math.log10(xr[1]) - Math.log10(xr[0]))) : xr[0] + t * (xr[1] - xr[0]);
    },
  };
}

/** Each series' value at `x`, read from its samples (a jump gives the side the pointer is on);
 *  `null` where a series doesn't reach `x`. */
export function valuesAt(c: Chart, x: number): (number | null)[] {
  return c.series.map((s) => at(s, x));
}

function at(s: ChartSeries, x: number): number | null {
  const p = s.points;
  if (s.markers) {
    let best: number | null = null;
    let d = Infinity;
    for (const [px, py] of p) if (Math.abs(px - x) < d) [d, best] = [Math.abs(px - x), py];
    return best;
  }
  for (let i = 0; i + 1 < p.length; i++) {
    const [x0, y0] = p[i];
    const [x1, y1] = p[i + 1];
    if ((x >= x0 && x <= x1) || (x <= x0 && x >= x1)) {
      if (x1 === x0) continue;
      return y0 + ((x - x0) / (x1 - x0)) * (y1 - y0);
    }
  }
  return null;
}

/** What a chart can ask of the app: the engine's values at an x, and a calc inserted after it. */
export interface ChartActions {
  probe?: (x: number) => Promise<ChartProbe>;
  keep?: (source: string) => void;
}

/** A number for a calc's source: ten significant digits, no exponent noise. */
export function literal(v: number, unit: string): string {
  const n = String(Number(v.toPrecision(10)));
  return unit ? `${n} '${unit}'` : n;
}

/** `source` with the plot's variable replaced by `value` (a whole name only, never part of
 *  one or a function's name). */
export function substitute(source: string, name: string, value: string): string {
  const esc = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return source.replace(new RegExp(`(?<![\\p{L}\\p{N}_′])${esc}(?![\\p{L}\\p{N}_′(])`, "gu"), `(${value})`);
}

/** A name for a kept value: the series' own when it has one (`V` → `V_p`), else `y_p`. */
function keptName(label: string, suffix: string): string {
  const base = /^[\p{L}][\p{L}\p{N}′]*(?:_[\p{L}\p{N},]+)?$/u.test(label) ? label : "y";
  return base.includes("_") ? `${base.replace(/_\(?([^)]*)\)?$/, "_($1,")}${suffix})` : `${base}_${suffix}`;
}

/** The calcs a pinned probe can keep (ADR-0050 §4): the value, the slope and the secant at
 *  it, as the engine would work them out, each tied to the document's values. */
export function keptCalcs(c: Chart, k: number, p: ChartProbe): { what: string; source: string }[] {
  const s = c.series[k];
  const at = p.series[k];
  if (!s?.source || at?.t == null || at.y == null) return [];
  const t = literal(at.t, p.varUnit);
  const y = substitute(s.source, c.var, t);
  const out = [{ what: "value", source: `${keptName(s.label, "p")} = ${y} = ?? ${c.y.unit}`.trim() }];
  if (s.xSource) {
    const dy = `derivative(${s.source}, ${c.var}, ${t})`;
    const dx = `derivative(${s.xSource}, ${c.var}, ${t})`;
    out.push({ what: "slope", source: `${keptName(s.label, "tan")} = ${dy} / ${dx} = ?? ${p.slopeUnit}`.trim() });
    out.push({ what: "secant", source: `${keptName(s.label, "sec")} = ${y} / ${substitute(s.xSource, c.var, t)} = ?? ${p.slopeUnit}`.trim() });
  } else {
    out.push({ what: "slope", source: `${keptName(s.label, "tan")} = derivative(${s.source}, ${c.var}, ${t}) = ?? ${p.slopeUnit}`.trim() });
    out.push({ what: "secant", source: `${keptName(s.label, "sec")} = ${y} / (${t}) = ?? ${p.slopeUnit}`.trim() });
  }
  return out;
}

/** A value in an axis's unit as a calc literal: a % axis is written as the plain fraction. */
function axisLiteral(v: number, unit: string): string {
  return unit === "%" ? literal(v / 100, "") : literal(v, unit);
}

/** The series as `plot` and `samples` take them: one, or a column of them. */
function seriesSource(c: Chart): string | null {
  const parts = c.series.filter((s) => !s.markers || s.source).map((s) => (s.xSource ? `curve(${s.xSource}, ${s.source})` : s.source));
  if (parts.some((p) => !p)) return null;
  return parts.length === 1 ? parts[0] : `[${parts.join("; ")}]`;
}

/** A range of a chart as a live calc (ADR-0050 §5): `samples(…)` over the variable's range
 *  `[ta, tb]` (in `unit`), `n` values. */
export function rangeCalc(c: Chart, ta: number, tb: number, unit: string, n = 21): string | null {
  const series = seriesSource(c);
  if (!series) return null;
  const name = keptName(c.series.length === 1 ? c.series[0].label : "y", "r");
  return `${name} = samples(${series}, ${c.var}, ${axisLiteral(ta, unit)}, ${axisLiteral(tb, unit)}, ${n})`;
}

/** A range of a chart as values (ADR-0050 §5): each series' own points from `a` to `b` on the
 *  x-axis, frozen as two vectors, x and y, in the axes' units. */
export function valueCalcs(c: Chart, a: number, b: number): string[] {
  const vec = (vs: number[], unit: string) => {
    const xs = vs.map((v) => String(Number((unit === "%" ? v / 100 : v).toPrecision(10))));
    return `[${xs.join("; ")}]${unit && unit !== "%" ? ` '${unit}'` : ""}`;
  };
  const out: string[] = [];
  c.series.forEach((s) => {
    const pts = s.points.filter(([x]) => x >= Math.min(a, b) && x <= Math.max(a, b));
    if (pts.length === 0) return;
    const one = c.series.length === 1;
    const xName = one ? keptName(c.x.label || c.var || "x", "s") : keptName(s.label, "xs");
    out.push(`${xName} = ${vec(pts.map((p) => p[0]), c.x.unit)}`);
    out.push(`${keptName(s.label, "s")} = ${vec(pts.map((p) => p[1]), c.y.unit)}`);
  });
  return out;
}

/** The chart with its x-axis narrowed to `[a, b]`: each series' points there, cut where it
 *  crosses the edges. */
export function zoomed(c: Chart, a: number, b: number): Chart {
  const [lo, hi] = [Math.min(a, b), Math.max(a, b)];
  return {
    ...c,
    series: c.series.map((s) => {
      if (s.markers) return { ...s, points: s.points.filter(([x]) => x >= lo && x <= hi) };
      const pts: [number, number][] = [];
      for (let i = 0; i < s.points.length; i++) {
        const [x, y] = s.points[i];
        const prev = s.points[i - 1];
        for (const edge of [lo, hi])
          if (prev && (prev[0] - edge) * (x - edge) < 0 && x !== prev[0]) pts.push([edge, prev[1] + ((edge - prev[0]) / (x - prev[0])) * (y - prev[1])]);
        if (x >= lo && x <= hi) pts.push([x, y]);
      }
      return { ...s, points: pts.sort((p, q) => p[0] - q[0]) };
    }),
  };
}

/** The chart as an element: the SVG, a readout the probe fills, and the probe's tools. A drag
 *  across it selects a range: zoom to it, or export it as a live calc or as values. */
export function renderChart(c: Chart, actions: ChartActions = {}, full?: Chart): HTMLElement {
  const box = document.createElement("div");
  box.className = "calc-chart";
  const svg = el("svg", { viewBox: `0 0 ${WIDTH} ${HEIGHT}`, role: "img", "aria-label": `Chart of ${c.series.map((s) => s.label).join(", ")} against ${c.x.label}` });
  box.append(svg);
  const f = frame(c);
  const pw = WIDTH - LEFT - RIGHT;
  const ph = HEIGHT - TOP - BOTTOM;
  const clipId = `clip-${Math.random().toString(36).slice(2)}`;
  const defs = el("defs", {}, svg);
  el("rect", { x: LEFT, y: TOP, width: pw, height: ph }, el("clipPath", { id: clipId }, defs));
  const b = bounds(c);
  for (const v of ticks(b.x, c.x.log, 8).filter((v) => v >= f.x[0] && v <= f.x[1])) {
    el("line", { class: "grid", x1: f.px(v), x2: f.px(v), y1: TOP, y2: TOP + ph }, svg);
    el("text", { class: "tick", x: f.px(v), y: TOP + ph + 17, "text-anchor": "middle" }, svg).textContent = label(v);
  }
  for (const v of ticks(b.y, c.y.log, 6).filter((v) => v >= f.y[0] && v <= f.y[1])) {
    el("line", { class: "grid", x1: LEFT, x2: LEFT + pw, y1: f.py(v), y2: f.py(v) }, svg);
    el("text", { class: "tick", x: LEFT - 6, y: f.py(v), "text-anchor": "end", "dominant-baseline": "central" }, svg).textContent = label(v);
  }
  if (!c.y.log && f.y[0] < 0 && f.y[1] > 0) el("line", { class: "zero", x1: LEFT, x2: LEFT + pw, y1: f.py(0), y2: f.py(0) }, svg);
  el("rect", { class: "frame", x: LEFT, y: TOP, width: pw, height: ph }, svg);
  c.series.forEach((s, k) => {
    const pts = s.points.filter(([x, y]) => !((c.x.log && x <= 0) || (c.y.log && y <= 0)));
    const g = el("g", { class: `series s${k % 6}`, "clip-path": `url(#${clipId})` }, svg);
    if (s.markers) {
      for (const [x, y] of pts) el("circle", { cx: f.px(x), cy: f.py(y), r: 3 }, g);
    } else if (pts.length > 1) {
      el("path", { d: pts.map(([x, y], i) => `${i ? "L" : "M"}${f.px(x).toFixed(2)} ${f.py(y).toFixed(2)}`).join("") }, g);
    }
  });
  el("text", { class: "axis-title", x: LEFT + pw / 2, y: HEIGHT - 8, "text-anchor": "middle" }, svg).textContent = title(c.x.label, c.x.unit);
  el("text", { class: "axis-title", x: 8, y: TOP - 12 }, svg).textContent = title(c.y.label, c.y.unit);
  if (c.series.length > 1) {
    let x = LEFT + pw;
    for (let k = c.series.length - 1; k >= 0; k--) {
      const s = c.series[k];
      x -= s.label.length * 7.8 + 26;
      const g = el("g", { class: `legend s${k % 6}` }, svg);
      if (s.markers) el("circle", { cx: x + 8, cy: TOP - 12, r: 3 }, g);
      else el("line", { x1: x, x2: x + 16, y1: TOP - 12, y2: TOP - 12 }, g);
      el("text", { x: x + 20, y: TOP - 12, "dominant-baseline": "central" }, g).textContent = s.label;
    }
  }
  // The probe: a line at the pointer's x, a dot on each series, and their values below. A
  // click pins it there and asks the engine for exact values; the tools draw the tangent and
  // the secant at the pinned point.
  const probe = el("g", { class: "probe", display: "none" }, svg);
  const line = el("line", { y1: TOP, y2: TOP + ph }, probe);
  const dots = c.series.map((_, k) => el("circle", { class: `s${k % 6}`, r: 3.5 }, probe));
  const tools = el("g", { class: "tools", "clip-path": `url(#${clipId})` }, svg);
  const readout = document.createElement("div");
  readout.className = "chart-readout";
  const bar = document.createElement("div");
  bar.className = "chart-tools";
  box.append(readout, bar);
  const unit = (u: string) => (u ? ` ${u}` : "");
  const hint = actions.probe ? "Point at the chart to read it; click to pin exact values" : "Point at the chart to read its values";
  readout.textContent = hint;
  let pinned: { x: number; p: ChartProbe | null; error?: string } | null = null;
  let tangent = false;
  let secant = false;
  const place = (x: number, ys: (number | null)[]) => {
    const px = f.px(x);
    probe.removeAttribute("display");
    line.setAttribute("x1", String(px));
    line.setAttribute("x2", String(px));
    ys.forEach((y, k) => {
      dots[k].setAttribute("visibility", y == null ? "hidden" : "visible");
      if (y != null) {
        dots[k].setAttribute("cx", String(px));
        dots[k].setAttribute("cy", String(f.py(y)));
      }
    });
  };
  const describe = (x: number, ys: (number | null)[], exact: boolean) => {
    const parts = [`${c.x.label || c.var || "x"} = ${label(x)}${unit(c.x.unit)}`];
    ys.forEach((y, k) => {
      if (y != null) parts.push(`${c.series[k].label} ${exact ? "=" : "≈"} ${label(y)}${unit(c.y.unit)}`);
    });
    return parts.join("   ");
  };
  // Slopes come per unit of x (a modulus per unit strain); a % axis draws them per percent.
  const drawnSlope = (p: ChartProbe, slope: number) => (!p.slopeUnit.includes("/") && c.x.unit === "%" ? slope * 0.01 : slope);
  const drawTools = () => {
    tools.replaceChildren();
    const p = pinned?.p;
    if (!pinned || !p || c.x.log || c.y.log) return;
    const span = f.x[1] - f.x[0];
    p.series.forEach((s, k) => {
      if (s.y == null) return;
      if (tangent && s.slope != null) {
        const m = drawnSlope(p, s.slope);
        const [x0, x1] = [pinned!.x - span * 0.2, pinned!.x + span * 0.2];
        el("line", { class: `tangent s${k % 6}`, x1: f.px(x0), y1: f.py(s.y + m * (x0 - pinned!.x)), x2: f.px(x1), y2: f.py(s.y + m * (x1 - pinned!.x)) }, tools);
      }
      if (secant && s.secant != null) {
        el("line", { class: `secant s${k % 6}`, x1: f.px(0), y1: f.py(0), x2: f.px(pinned!.x), y2: f.py(s.y) }, tools);
      }
    });
  };
  const showPinned = () => {
    bar.replaceChildren();
    if (!pinned) {
      readout.textContent = hint;
      return;
    }
    const p = pinned.p;
    if (pinned.error) {
      readout.textContent = pinned.error;
      return;
    }
    if (!p) {
      readout.textContent = `${describe(pinned.x, valuesAt(c, pinned.x), false)}   (asking the engine…)`;
      return;
    }
    const lines = [describe(p.x, p.series.map((s) => s.y), true)];
    p.series.forEach((s, k) => {
      const more: string[] = [];
      if (tangent && s.slope != null) more.push(`slope ${label(s.slope)}${unit(p.slopeUnit)}`);
      if (secant && s.secant != null) more.push(`secant ${label(s.secant)}${unit(p.slopeUnit)}`);
      if (more.length) lines.push(`${c.series[k].label}: ${more.join(", ")}`);
    });
    readout.textContent = lines.join("\n");
    const button = (text: string, title: string, on: () => void, pressed?: boolean) => {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = text;
      b.title = title;
      if (pressed != null) b.setAttribute("aria-pressed", String(pressed));
      b.addEventListener("click", on);
      bar.append(b);
    };
    button("Tangent", "Draw the tangent at the pinned point and give its slope", () => {
      tangent = !tangent;
      drawTools();
      showPinned();
    }, tangent);
    button("Secant", "Draw the line from the origin to the pinned point and give its slope", () => {
      secant = !secant;
      drawTools();
      showPinned();
    }, secant);
    if (actions.keep)
      c.series.forEach((s, k) => {
        for (const kept of keptCalcs(c, k, p)) {
          if (kept.what !== "value" && !((kept.what === "slope" && tangent) || (kept.what === "secant" && secant))) continue;
          const name = c.series.length > 1 ? `${s.label} ` : "";
          button(`Keep ${name}${kept.what}`, `Insert after the chart: ${kept.source}`, () => actions.keep!(kept.source));
        }
      });
    button("Unpin", "Let the probe follow the pointer again", () => {
      pinned = null;
      tools.replaceChildren();
      probe.setAttribute("display", "none");
      showPinned();
    });
  };
  const xAt = (clientX: number): number | null => {
    const r = svg.getBoundingClientRect();
    if (!r.width) return null;
    const px = ((clientX - r.left) / r.width) * WIDTH;
    return px < LEFT || px > LEFT + pw ? null : f.dataX(px);
  };
  // A drag selects a range of x; a click without one pins the probe.
  const selection = el("rect", { class: "selection", y: TOP, height: ph, visibility: "hidden" }, svg);
  let drag: { from: number; to: number; moved: boolean } | null = null;
  let range: [number, number] | null = null;
  const showRange = () => {
    if (!range) {
      selection.setAttribute("visibility", "hidden");
      return;
    }
    const [p0, p1] = [f.px(range[0]), f.px(range[1])].sort((m, n) => m - n);
    selection.setAttribute("visibility", "visible");
    selection.setAttribute("x", String(p0));
    selection.setAttribute("width", String(p1 - p0));
    bar.replaceChildren();
    const [a, b] = [Math.min(...range), Math.max(...range)];
    readout.textContent = `${c.x.label || c.var} from ${label(a)} to ${label(b)}${unit(c.x.unit)}`;
    const button = (text: string, title: string, on: () => void) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.textContent = text;
      btn.title = title;
      btn.addEventListener("click", on);
      bar.append(btn);
    };
    button("Zoom to range", "Show only this range (the samples there, not new ones)", () => box.replaceWith(renderChart(zoomed(c, a, b), actions, full ?? c)));
    if (actions.keep) {
      const keep = actions.keep;
      const curve = c.series.some((s) => s.xSource);
      if (actions.probe && seriesSource(c))
        button("Export range", "Insert a samples(…) calc after the chart: these values, kept live with the document's", async () => {
          let calc: string | null;
          if (curve) {
            // A curve's range is over its variable: the engine finds the values at the ends.
            const [pa, pb] = await Promise.all([actions.probe!(a), actions.probe!(b)]);
            const ta = pa.series[0]?.t;
            const tb = pb.series[0]?.t;
            calc = ta != null && tb != null ? rangeCalc(c, ta, tb, pa.varUnit) : null;
          } else calc = rangeCalc(c, a, b, c.x.unit);
          if (calc) keep(calc);
          else readout.textContent = "This range can't be exported: a series doesn't reach both ends";
        });
      button("Export values", "Insert the chart's own values in this range as fixed vectors, x and y", () => {
        for (const calc of valueCalcs(c, a, b)) keep(calc);
      });
    }
    button("Clear", "Clear the selection", () => {
      range = null;
      showRange();
      readout.textContent = hint;
      bar.replaceChildren();
    });
  };
  if (full) {
    const reset = document.createElement("button");
    reset.type = "button";
    reset.className = "chart-reset";
    reset.textContent = "Show all";
    reset.title = "Back to the whole chart";
    reset.addEventListener("click", () => box.replaceWith(renderChart(full, actions)));
    box.prepend(reset);
  }
  svg.addEventListener("mousedown", (e) => {
    const x = xAt(e.clientX);
    if (x != null) drag = { from: x, to: x, moved: false };
  });
  svg.addEventListener("mousemove", (e) => {
    const x = xAt(e.clientX);
    if (drag && x != null) {
      drag.to = x;
      if (Math.abs(f.px(drag.to) - f.px(drag.from)) > 4) {
        drag.moved = true;
        range = [drag.from, drag.to];
        showRange();
      }
      return;
    }
    if (pinned || range) return;
    if (x == null) {
      probe.setAttribute("display", "none");
      readout.textContent = hint;
      return;
    }
    const ys = valuesAt(c, x);
    place(x, ys);
    readout.textContent = describe(x, ys, false);
  });
  svg.addEventListener("mouseup", () => {
    if (drag?.moved) range = [drag.from, drag.to];
    drag = drag?.moved ? { ...drag, moved: true } : null;
  });
  svg.addEventListener("mouseleave", () => {
    if (drag && !drag.moved) drag = null;
    if (pinned || range) return;
    probe.setAttribute("display", "none");
    readout.textContent = hint;
  });
  svg.addEventListener("click", (e) => {
    if (drag?.moved) {
      drag = null;
      return;
    }
    drag = null;
    range = null;
    showRange();
    const x = xAt(e.clientX);
    if (x == null || !actions.probe) return;
    const mine = { x, p: null as ChartProbe | null, error: undefined as string | undefined };
    pinned = mine;
    place(x, valuesAt(c, x));
    tools.replaceChildren();
    showPinned();
    actions.probe(x).then(
      (p) => {
        if (pinned !== mine) return;
        mine.p = p;
        place(p.x, p.series.map((s) => s.y));
        drawTools();
        showPinned();
      },
      (err) => {
        if (pinned !== mine) return;
        mine.error = `Couldn't read the chart there: ${err}`;
        showPinned();
      },
    );
  });
  // The chart is the calc's output: a click on it doesn't open the calc for editing.
  box.addEventListener("mousedown", (e) => e.stopPropagation());
  box.addEventListener("click", (e) => e.stopPropagation());
  return box;
}
