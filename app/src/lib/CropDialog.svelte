<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!--
  Crop and rotate (ADR-0031 §5): Cropper.js 2's selection over a screen-size rendition of the
  turned, uncropped image. The canvas has the image's exact shape, so a selection maps to the
  image's pixels by scale alone (imageEdit's cropFromRect); turns and the mirror re-render the
  image and turn the selection with it (imageEdit's rotate/flip, the same as the toolbar's).
  Nothing changes until Apply, which is one edit (one undo).
-->
<script lang="ts">
  import Modal from "./Modal.svelte";
  import { keys } from "./keys";
  import { imageUrl } from "./api";
  import { defineCropper, type SelectionElement } from "./editor/cropper";
  import {
    ASPECTS, clampRect, cropFromRect, fitAspect, flip, frameSize, rectFromCrop, resetEdits, rotate, straightenCrop,
    type Crop, type ImageAttrs, type Rect,
  } from "./editor/imageEdit";

  let {
    doc,
    attrs,
    natural,
    onapply,
    onclose,
  }: {
    doc: string;
    attrs: ImageAttrs;
    /** The stored image's own orientation (Reset). */
    natural: { orient: number; flip: boolean } | null;
    onapply: (change: Partial<ImageAttrs>) => void;
    onclose: () => void;
  } = $props();

  defineCropper();

  // svelte-ignore state_referenced_locally
  let a = $state<ImageAttrs>({ ...attrs });
  let aspect = $state<number | "original" | null>(null);
  let shown = $state<Rect>({ x: 0, y: 0, width: 0, height: 0 });

  // The frame the crop is measured in: turned, mirrored and rotated (ADR-0031 item 12).
  const turned = $derived(frameSize(a));
  /** The Straighten slider while it's dragged (the canvas turns live; the rendition follows on release). */
  let pending = $state<number | null>(null);
  const box = $derived.by((): [number, number] => {
    const maxH = Math.max(240, Math.min(520, window.innerHeight - 300));
    const k = Math.min(720 / turned[0], maxH / turned[1]);
    return [Math.max(1, Math.round(turned[0] * k)), Math.max(1, Math.round(turned[1] * k))];
  });
  const url = $derived(imageUrl(doc, a.asset, { orient: a.orient, flip: a.flip, crop: null, angle: a.angle }, box[0] * (window.devicePixelRatio || 1)));
  const ratio = $derived(aspect === "original" ? turned[0] / turned[1] : aspect);
  const crop = $derived(cropFromRect(shown, box, turned));
  const size = $derived(crop ? [crop[2], crop[3]] : turned);

  let selection: SelectionElement | null = null;

  function place(r: Rect) {
    if (!selection) return;
    selection.aspectRatio = ratio ?? NaN;
    selection.$change(r.x, r.y, r.width, r.height, ratio ?? NaN, true);
  }

  /** The selection, kept inside the image; placed on the crop once Cropper has laid it out. */
  function cropper(node: HTMLElement) {
    const sel = node as SelectionElement;
    selection = sel;
    const onchange = (e: Event) => {
      const d = (e as CustomEvent<Rect>).detail;
      const r = clampRect(d, box, shown, ratio != null);
      if (r === d) {
        shown = { x: d.x, y: d.y, width: d.width, height: d.height };
        return;
      }
      e.preventDefault();
      if (r) sel.$change(r.x, r.y, r.width, r.height);
    };
    sel.addEventListener("change", onchange);
    const start = rectFromCrop(a.crop, box, turned);
    shown = start;
    requestAnimationFrame(() => place(start));
    return {
      destroy() {
        sel.removeEventListener("change", onchange);
        if (selection === sel) selection = null;
      },
    };
  }

  function current(): ImageAttrs {
    return { ...a, crop: crop as Crop | null };
  }

  function turn(change: (x: ImageAttrs) => Partial<ImageAttrs>) {
    const now = current();
    a = { ...now, ...change(now) };
    // A fixed shape turns with the image: 4:3 becomes 3:4.
    if (typeof aspect === "number") aspect = 1 / aspect;
  }

  function setAspect(r: number | "original" | null) {
    aspect = r;
    if (!selection) return;
    const want = r === "original" ? turned[0] / turned[1] : r;
    selection.aspectRatio = want ?? NaN;
    if (want) {
      const f = fitAspect(shown, want, box);
      selection.$change(f.x, f.y, f.width, f.height, want, true);
    }
  }

  function reset() {
    const before = url;
    a = { ...a, ...resetEdits(natural ?? { orient: 0, flip: false }) };
    aspect = null;
    // The same picture (no turn to undo) keeps its canvas: select all of it.
    if (url === before) place(rectFromCrop(null, box, turned));
  }

  /** Straighten: the image turned `deg`, cropped to the largest rectangle of its own shape that
   *  shows no corner (adjustable after). */
  function straighten(deg: number) {
    pending = null;
    const angle = Math.round(Math.min(45, Math.max(-45, deg)) * 10) / 10;
    if (angle === (a.angle ?? 0)) return;
    a = { ...a, angle, crop: straightenCrop(a, angle) };
    aspect = null;
  }

  function apply() {
    onapply({ orient: a.orient, flip: a.flip, crop: crop as Crop | null, angle: a.angle ?? 0 });
  }

  const sameAspect = (x: number | "original" | null) =>
    x === aspect || (typeof x === "number" && typeof aspect === "number" && Math.abs(x - aspect) < 1e-9);
</script>

<svelte:window onkeydown={(e) => e.key === "Enter" && !e.isComposing && (e.preventDefault(), apply())} />

<Modal title="Crop and rotate" {onclose} width={Math.max(560, box[0] + 40)}>
  <div class="bar" role="toolbar" aria-label="Crop and rotate">
    <span class="small muted">Aspect</span>
    {#each ASPECTS as p (p.label)}
      <button class:on={sameAspect(p.ratio)} onclick={() => setAspect(p.ratio)}>{p.label}</button>
    {/each}
    <span class="gap"></span>
    <button title="Rotate left" aria-label="Rotate left" onclick={() => turn((x) => rotate(x, -1))}>⟲</button>
    <button title="Rotate right" aria-label="Rotate right" onclick={() => turn((x) => rotate(x, 1))}>⟳</button>
    <button title="Flip" aria-label="Flip" onclick={() => turn(flip)}>⇋</button>
  </div>
  <div class="bar straighten">
    <label for="crop-angle" class="small muted">Straighten</label>
    <input
      id="crop-angle"
      type="range"
      min="-45"
      max="45"
      step="0.1"
      value={pending ?? a.angle ?? 0}
      oninput={(e) => (pending = Number((e.currentTarget as HTMLInputElement).value))}
      onchange={(e) => straighten(Number((e.currentTarget as HTMLInputElement).value))}
    />
    <input
      class="deg"
      type="number"
      min="-45"
      max="45"
      step="0.1"
      aria-label="Angle in degrees"
      value={pending ?? a.angle ?? 0}
      onchange={(e) => straighten(Number((e.currentTarget as HTMLInputElement).value))}
    />°
    <button disabled={!a.angle} onclick={() => straighten(0)}>0°</button>
  </div>
  <div class="stage" style={pending != null ? `transform: rotate(${pending - (a.angle ?? 0)}deg)` : ""}>
    {#key url}
      <cropper-canvas background style="width: {box[0]}px; height: {box[1]}px">
        <cropper-image src={url} alt="" initial-fit="contain"></cropper-image>
        <cropper-shade theme-color="rgba(0, 0, 0, 0.55)"></cropper-shade>
        <cropper-handle action="select" plain></cropper-handle>
        <cropper-selection use:cropper movable resizable keyboard outlined>
          <cropper-grid role="grid" bordered covered></cropper-grid>
          <cropper-handle action="move" theme-color="rgba(255, 255, 255, 0.2)"></cropper-handle>
          <cropper-handle action="n-resize"></cropper-handle>
          <cropper-handle action="e-resize"></cropper-handle>
          <cropper-handle action="s-resize"></cropper-handle>
          <cropper-handle action="w-resize"></cropper-handle>
          <cropper-handle action="ne-resize"></cropper-handle>
          <cropper-handle action="nw-resize"></cropper-handle>
          <cropper-handle action="se-resize"></cropper-handle>
          <cropper-handle action="sw-resize"></cropper-handle>
        </cropper-selection>
      </cropper-canvas>
    {/key}
  </div>
  <p class="small muted">
    {size[0]} × {size[1]} px{crop ? ` of ${turned[0]} × ${turned[1]}` : " (all of it)"}. Drag the edges or corners;
    drag outside the box to draw a new one; arrow keys move it. The original stays as it is: cropping and turning are
    edits, undone with {keys("⌘Z")} or Reset.
  </p>
  {#snippet footer()}
    <button onclick={reset} title="Back to the image as stored, uncropped">Reset</button>
    <span class="gap"></span>
    <button onclick={onclose}>Cancel</button>
    <button class="primary" onclick={apply}>Apply</button>
  {/snippet}
</Modal>

<style>
  .bar { display: flex; flex-wrap: wrap; gap: 4px; align-items: center; margin-bottom: 10px; }
  .bar button { font-size: 12px; padding: 2px 8px; }
  .bar button.on { background: var(--accent); color: var(--accent-fg, white); border-color: var(--accent); }
  .gap { flex: 1; }
  .straighten input[type="range"] { flex: 1; max-width: 360px; }
  .straighten .deg { width: 64px; }
  .stage { display: grid; place-items: center; }
  cropper-canvas { display: block; }
</style>
