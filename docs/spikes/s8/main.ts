// SPDX-License-Identifier: GPL-3.0-or-later
// Spike S8 page: the app's own editor (schema, plugins, image view) over a 300-image document,
// in WKWebView, with renditions from the app's handler (proxied by host.swift). It times the
// first render, the first screen of images, a steady scroll to the end and jumps, and posts
// phase marks so the host can read the web process's memory at each.
import { EditorState } from "prosemirror-state";
import { EditorView } from "prosemirror-view";
import { docFromCells } from "../../../app/src/lib/editor/cells";
import { editorPlugins } from "../../../app/src/lib/editor/plugins";
import { ImageView, type ImageHost } from "../../../app/src/lib/editor/imageView";

const log = (s: string) => (window as any).webkit.messageHandlers.log.postMessage(s);
const frame = () => new Promise<number>((r) => requestAnimationFrame(r));
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function main() {
  const { doc, cells } = await (await fetch("/cells.json")).json();
  log(`MARK loaded ${cells.length} cells`);
  const host: ImageHost = {
    docId: () => doc,
    editable: () => true,
    paper: () => "us-letter",
    dpi: () => 200,
    info: async () => ({ bytes: 0, orient: 0, flip: false, source: null }),
    bytes: (n) => `${n} B`,
    copy: () => {},
    replace: () => {},
    reload: async () => null,
    crop: () => {},
    reduce: () => {},
  };
  const el = document.getElementById("editor")!;
  const t0 = performance.now();
  const view = new EditorView(el, {
    state: EditorState.create({ doc: docFromCells(cells), plugins: editorPlugins(() => {}) }),
    nodeViews: { image: (n, v, getPos) => new ImageView(n, v, getPos, host) },
  });
  const built = performance.now() - t0;
  // Is the first frame late because of work, or because frames aren't being delivered?
  await sleep(0);
  const layoutStart = performance.now();
  void document.body.offsetHeight; // forces style and layout
  log(`RESULT after build: timer ${(layoutStart - t0).toFixed(0)} ms; forced layout ${(performance.now() - layoutStart).toFixed(0)} ms`);
  await frame();
  log(`RESULT first frame at ${(performance.now() - t0).toFixed(0)} ms`);
  await frame();
  const painted = performance.now() - t0;
  const imgs = Array.from(view.dom.querySelectorAll("figure.image-block img")) as HTMLImageElement[];
  const scroller = document.scrollingElement!;
  log(`RESULT editor: ${imgs.length} images; built in ${built.toFixed(0)} ms, painted at ${painted.toFixed(0)} ms; page ${scroller.scrollHeight} px tall`);
  log("MARK opened");

  const inView = () =>
    imgs.filter((i) => {
      const r = i.getBoundingClientRect();
      return r.bottom > 0 && r.top < innerHeight;
    });
  const ready = (i: HTMLImageElement) => i.complete && i.naturalWidth > 0;
  async function untilShown(limit = 15000) {
    const t = performance.now();
    while (performance.now() - t < limit) {
      if (inView().every(ready)) return performance.now() - t;
      await frame();
    }
    return NaN;
  }
  log(`RESULT first screen of images: ${(painted + (await untilShown())).toFixed(0)} ms after the editor started`);
  log("MARK first screen");
  if (location.hash === "#quick") {
    await fetch("/done").catch(() => {});
    log("DONE");
    return;
  }

  // A steady scroll to the end at `speed` px/s, as a trackpad fling holds it.
  async function scroll(speed: number) {
    scroller.scrollTop = 0;
    await sleep(300);
    const gaps: number[] = [];
    let last = await frame();
    const start = last;
    let blank = 0;
    let frames = 0;
    while (scroller.scrollTop + innerHeight < scroller.scrollHeight - 2) {
      const now = await frame();
      gaps.push(now - last);
      scroller.scrollTop += (speed * (now - last)) / 1000;
      last = now;
      frames++;
      if (frames % 6 === 0 && inView().some((i) => !ready(i))) blank++;
    }
    const secs = (last - start) / 1000;
    gaps.sort((a, b) => a - b);
    const p = (q: number) => gaps[Math.min(gaps.length - 1, Math.floor(q * gaps.length))].toFixed(1);
    const long = gaps.filter((g) => g > 50).length;
    log(
      `RESULT scroll at ${speed} px/s: ${secs.toFixed(1)} s, ${gaps.length} frames (${(gaps.length / secs).toFixed(0)} fps); frame median ${p(0.5)} ms, p95 ${p(0.95)} ms, p99 ${p(0.99)} ms, max ${gaps[gaps.length - 1].toFixed(0)} ms; ${long} frames over 50 ms; an image still loading on screen in ${((100 * blank) / Math.max(1, Math.floor(frames / 6))).toFixed(0)} % of samples`,
    );
  }
  await scroll(1500);
  log("MARK scrolled once (cold)");
  await scroll(1500);
  log("MARK scrolled twice (warm)");
  await scroll(6000);
  log("MARK fast scroll");

  // Jumps (the outline, a search hit): time until every image on screen has drawn.
  const waits: number[] = [];
  let seed = 7;
  for (let k = 0; k < 20; k++) {
    seed = (seed * 48271) % 2147483647;
    scroller.scrollTop = (seed / 2147483647) * (scroller.scrollHeight - innerHeight);
    await frame();
    waits.push(await untilShown());
  }
  waits.sort((a, b) => a - b);
  log(`RESULT jumps: images on screen drawn after median ${waits[10].toFixed(0)} ms, max ${waits[19].toFixed(0)} ms (20 jumps)`);
  const loaded = imgs.filter(ready).length;
  log(`RESULT ${loaded} of ${imgs.length} images loaded by the end`);
  log("MARK jumps");
  await sleep(3000);
  log("MARK idle 3 s");
  await fetch("/done").catch(() => {});
  log("DONE");
}

main().catch((e) => log(`DONE error ${e}`));
