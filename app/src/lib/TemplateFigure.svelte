<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- A template's figure (ADR-0049 §3): the backend draws it as PNG in the theme's colours with
     one label highlighted; the page never builds SVG from template data. Hover targets over the
     labels report the name under the pointer, so the variable it names is marked beside it. -->
<script lang="ts">
  import { onDestroy } from "svelte";
  import { api, type FigureView } from "./api";
  import { sameName } from "./templateRef";

  let {
    key,
    figure,
    lit,
    onhover,
  }: {
    key: string;
    figure: FigureView;
    /** The name highlighted (from the figure or the names beside it). */
    lit: string | null;
    onhover: (name: string | null) => void;
  } = $props();

  const media = typeof matchMedia === "function" ? matchMedia("(prefers-color-scheme: dark)") : null;
  let dark = $state(media?.matches ?? false);
  const follow = (e: MediaQueryListEvent) => (dark = e.matches);
  media?.addEventListener?.("change", follow);
  onDestroy(() => media?.removeEventListener?.("change", follow));

  /** Pictures already drawn, by template, theme and highlight. */
  const drawn = new Map<string, string>();
  let url = $state<string | null>(null);
  let failed = $state<string | null>(null);
  const scale = typeof devicePixelRatio === "number" ? Math.min(Math.max(devicePixelRatio, 1), 3) : 1;

  $effect(() => {
    const label = (lit && figure.labels.find((l) => sameName(l, lit))) || null;
    const k = `${key}|${dark}|${label ?? ""}`;
    const have = drawn.get(k);
    if (have) {
      url = have;
      return;
    }
    let live = true;
    api
      .templateFigure(key, dark, label, scale)
      .then((u) => {
        drawn.set(k, u);
        if (live) {
          url = u;
          failed = null;
        }
      })
      .catch((e) => {
        if (live) failed = String(e);
      });
    return () => {
      live = false;
    };
  });
</script>

{#if failed}
  <p class="small err">The figure didn't draw: {failed}</p>
{:else}
  <div class="figure" style="aspect-ratio: {figure.aspect}; max-width: {Math.round(220 * figure.aspect)}px">
    {#if url}<img src={url} alt="Figure: {figure.labels.join(', ')}" draggable="false" />{/if}
    {#each figure.boxes as b, i (i)}
      <span
        class="hit"
        class:on={!!lit && sameName(b.label, lit)}
        style="left: {b.x * 100}%; top: {b.y * 100}%; width: {b.w * 100}%; height: {b.h * 100}%"
        title={b.label}
        aria-hidden="true"
        onmouseenter={() => onhover(b.label)}
        onmouseleave={() => onhover(null)}
      ></span>
    {/each}
  </div>
{/if}

<style>
  .figure { position: relative; width: 100%; margin: 8px 0; }
  img { display: block; width: 100%; height: 100%; user-select: none; }
  .hit { position: absolute; border-radius: 3px; cursor: default; padding: 2px; margin: -2px; }
  .hit.on { outline: 1px solid color-mix(in srgb, var(--accent) 50%, transparent); }
  .err { color: var(--danger); }
</style>
