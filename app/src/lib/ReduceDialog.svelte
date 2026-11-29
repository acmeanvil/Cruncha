<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!--
  Reduce stored size… (ADR-0031 §3): the one edit that writes a new file. The image as shown
  (turned, mirrored, cropped: the cropped-away pixels go) at a longest edge, PNG or JPEG. The
  saving is shown before anything is stored; Apply stores the new image and points the block at
  it (one undo). The old file stays while any kept version uses it.
-->
<script lang="ts">
  import Modal from "./Modal.svelte";
  import { api, type ImageView, type ReduceFormat } from "./api";
  import { shownSize, type ImageAttrs } from "./editor/imageEdit";

  let {
    doc,
    attrs,
    storedBytes,
    bytes,
    onapply,
    onclose,
  }: {
    doc: string;
    attrs: ImageAttrs;
    /** Bytes the current file takes. */
    storedBytes: number | null;
    bytes: (n: number) => string;
    onapply: (v: ImageView) => void;
    onclose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  const [w0, h0] = shownSize(attrs);
  const longest = Math.max(w0, h0);
  const EDGES = [800, 1200, 1600, 2400, 3200, 4000].filter((e) => e < longest);
  let edge = $state(Math.min(longest, 2400));
  // svelte-ignore state_referenced_locally
  let format = $state<ReduceFormat>(attrs.mime === "image/png" ? "png" : "jpeg");
  let quality = $state(85);
  let preview = $state<ImageView | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);

  const view = $derived({ asset: attrs.asset, orient: attrs.orient, flip: attrs.flip, crop: attrs.crop, angle: attrs.angle, adjust: attrs.adjust });
  const changes = $derived(!!attrs.crop || attrs.orient !== 0 || attrs.flip || !!attrs.angle || !!attrs.adjust);

  // The size it would store, recomputed (debounced) as the choices change.
  $effect(() => {
    const args = [edge, format, quality] as const;
    error = null;
    const t = setTimeout(async () => {
      try {
        const p = await api.reduceImage(doc, view, args[0], args[1], args[2], false);
        if (edge === args[0] && format === args[1] && quality === args[2]) preview = p;
      } catch (e) {
        error = String(e);
      }
    }, 250);
    return () => clearTimeout(t);
  });

  async function apply() {
    busy = true;
    try {
      onapply(await api.reduceImage(doc, view, edge, format, quality, true));
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }
</script>

<Modal title="Reduce stored size" {onclose} width={500}>
  <div class="grid">
    <label for="reduce-edge">Longest edge</label>
    <div>
      <select id="reduce-edge" bind:value={edge}>
        {#each EDGES as e (e)}<option value={e}>{e} px</option>{/each}
        <option value={longest}>{longest} px (as now)</option>
      </select>
    </div>
    <span>Format</span>
    <div class="row" role="radiogroup" aria-label="Format">
      <label><input type="radio" bind:group={format} value="png" /> PNG (lossless: plots, tables, screenshots)</label>
      <label><input type="radio" bind:group={format} value="jpeg" /> JPEG (photos, contour plots)</label>
    </div>
    {#if format === "jpeg"}
      <label for="reduce-q">Quality</label>
      <div class="row"><input id="reduce-q" type="range" min="50" max="95" step="5" bind:value={quality} /> {quality}</div>
    {/if}
  </div>
  <p class="saving" aria-live="polite">
    {#if error}
      <span class="err">{error}</span>
    {:else if preview}
      {w0} × {h0} px{storedBytes != null ? `, ${bytes(storedBytes)}` : ""} → <strong>{preview.px[0]} × {preview.px[1]} px, {bytes(preview.bytes)}</strong>
      {#if storedBytes != null && preview.bytes >= storedBytes}<br /><span class="muted">That's no smaller than now.</span>{/if}
    {:else}
      <span class="muted">Working out the size…</span>
    {/if}
  </p>
  <p class="small muted">
    {changes ? "The crop, turns, mirror and adjustments are applied to the new file, so the cropped-away pixels are dropped. " : ""}
    The old file stays while any version you keep uses it; trimming history removes it after that.
  </p>
  {#snippet footer()}
    <button onclick={onclose}>Cancel</button>
    <button class="primary" onclick={apply} disabled={busy || !!error}>{busy ? "Reducing…" : "Reduce"}</button>
  {/snippet}
</Modal>

<style>
  .grid { display: grid; grid-template-columns: auto 1fr; gap: 8px 12px; align-items: center; }
  .row { display: flex; flex-direction: column; gap: 2px; }
  .row:has(input[type="range"]) { flex-direction: row; align-items: center; gap: 8px; }
  .saving { margin: 14px 0 6px; }
  .err { color: var(--danger, #c0392b); }
</style>
