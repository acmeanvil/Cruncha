<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!--
  Brightness and contrast (ADR-0031 §11, item 12): the block's `adjust`, applied to every
  rendition (screen, report, view_image, Copy image) and never to the stored pixels. The preview
  is a rendition of the image as shown, made as the sliders settle. Apply is one edit.
-->
<script lang="ts">
  import Modal from "./Modal.svelte";
  import { imageUrl } from "./api";
  import { shownSize, type Adjust, type ImageAttrs } from "./editor/imageEdit";

  let {
    doc,
    attrs,
    onapply,
    onclose,
  }: {
    doc: string;
    attrs: ImageAttrs;
    onapply: (adjust: Adjust | null) => void;
    onclose: () => void;
  } = $props();

  // Percent, as the sliders show them.
  // svelte-ignore state_referenced_locally
  let brightness = $state(Math.round((attrs.adjust?.brightness ?? 0) * 100));
  // svelte-ignore state_referenced_locally
  let contrast = $state(Math.round((attrs.adjust?.contrast ?? 0) * 100));
  /** The values the preview shows: they follow the sliders once they rest. */
  let shown = $state({ b: 0, c: 0 });
  $effect(() => {
    const next = { b: brightness, c: contrast };
    const t = setTimeout(() => (shown = next), 150);
    return () => clearTimeout(t);
  });

  // svelte-ignore state_referenced_locally
  const [W, H] = shownSize(attrs);
  const box = $derived.by((): [number, number] => {
    const k = Math.min(640 / W, Math.max(200, Math.min(460, window.innerHeight - 320)) / H);
    return [Math.max(1, Math.round(W * k)), Math.max(1, Math.round(H * k))];
  });
  const url = $derived(
    imageUrl(
      doc,
      attrs.asset,
      { orient: attrs.orient, flip: attrs.flip, crop: attrs.crop, angle: attrs.angle, adjust: { brightness: shown.b / 100, contrast: shown.c / 100 } },
      box[0] * (window.devicePixelRatio || 1),
    ),
  );

  function apply() {
    onapply(brightness || contrast ? { brightness: brightness / 100, contrast: contrast / 100 } : null);
  }
</script>

<Modal title="Brightness and contrast" {onclose} width={Math.max(520, box[0] + 40)}>
  <div class="stage" style="width: {box[0]}px; height: {box[1]}px">
    <img src={url} alt="Preview" />
  </div>
  <div class="grid">
    <label for="adj-b">Brightness</label>
    <input id="adj-b" type="range" min="-50" max="50" step="1" bind:value={brightness} />
    <span class="val">{brightness > 0 ? "+" : ""}{brightness} %</span>
    <label for="adj-c">Contrast</label>
    <input id="adj-c" type="range" min="-50" max="50" step="1" bind:value={contrast} />
    <span class="val">{contrast > 0 ? "+" : ""}{contrast} %</span>
  </div>
  <p class="small muted">
    For a dark scan or a washed-out screenshot. The stored image stays as it is: the change applies wherever the image is
    shown or printed, and Reset undoes it.
  </p>
  {#snippet footer()}
    <button onclick={() => ((brightness = 0), (contrast = 0))} disabled={!brightness && !contrast}>Reset</button>
    <span class="grow"></span>
    <button onclick={onclose}>Cancel</button>
    <button class="primary" onclick={apply}>Apply</button>
  {/snippet}
</Modal>

<style>
  .stage { margin: 0 auto 12px; background: rgb(127 127 127 / 0.1); }
  .stage img { width: 100%; height: 100%; display: block; }
  .grid { display: grid; grid-template-columns: auto 1fr 60px; gap: 6px 12px; align-items: center; }
  .val { text-align: right; font-variant-numeric: tabular-nums; }
  .grow { flex: 1; }
</style>
