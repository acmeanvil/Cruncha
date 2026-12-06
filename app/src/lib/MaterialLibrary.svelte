<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- The Materials tab of the reference panel (ADR-0051): the materials libraries, filed by type
     and group and searchable. A material's page lists what it can insert: its properties (a calc
     each, described by its basis and source), its curves (a lerp function holding the points,
     then a chart of it), its fits and its facts. Tick some and Insert, or insert the whole
     record for a report's appendix. The editor checks the names first, as for a template. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { api, type MaterialItem, type MaterialLibraryView, type MaterialSummary, type MaterialView, type TemplateDetail } from "./api";
  import { findMaterials, headings, type Heading } from "./materials";
  import { logAction } from "./log";

  let {
    editable,
    oninsert,
  }: {
    editable: boolean;
    /** Insert the cells, as a template's (names checked, renames, provenance). */
    oninsert: (t: TemplateDetail, suffix?: string) => Promise<void> | void;
  } = $props();

  let libs = $state<MaterialLibraryView[]>([]);
  let failed = $state<string | null>(null);
  let error = $state<string | null>(null);
  let query = $state("");
  let page = $state<MaterialView | null>(null);
  let picked = $state<string[]>([]);
  let busy = $state(false);
  /** Headings toggled by hand, by path: a type heading starts open, the rest closed. */
  let opened = $state<Set<string>>(new Set());
  let search: HTMLInputElement | undefined = $state();

  async function load() {
    try {
      libs = await api.materialsList();
    } catch (e) {
      failed = String(e);
    }
  }
  onMount(() => {
    search?.focus();
    void load();
  });

  const searching = $derived(query.trim() !== "");
  const trees = $derived(
    libs.map((l) => {
      const found = findMaterials(l.materials, query);
      return { lib: l, found: found.length, tree: headings(found) };
    }),
  );
  const total = $derived(libs.reduce((n, l) => n + l.materials.length, 0));

  function toggle(path: string) {
    const s = new Set(opened);
    if (s.has(path)) s.delete(path);
    else s.add(path);
    opened = s;
  }
  const isOpen = (path: string, depth: number) => searching || opened.has(path) !== (depth === 0);

  async function show(lib: string, m: MaterialSummary) {
    error = null;
    try {
      page = await api.material(lib, m.id);
      picked = [];
      logAction(`Material ${m.id} (${page.items.length} items)`);
    } catch (e) {
      error = String(e);
    }
  }
  const pickedSet = $derived(new Set(picked));
  function tick(k: string) {
    picked = pickedSet.has(k) ? picked.filter((p) => p !== k) : [...picked, k];
  }
  async function insert(picks: string[] | null) {
    if (!page || !editable || busy) return;
    busy = true;
    error = null;
    try {
      const t = await api.materialInsert(page.library, page.id, picks);
      logAction(`Insert material ${t.id} ${t.version} (${picks ? picks.length : "whole record"})`);
      await oninsert(t);
      picked = [];
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
  async function addLibrary() {
    const path = await openDialog({ multiple: false, filters: [{ name: "Materials library, or a Lacewing Lab or Puzzle export", extensions: ["json"] }] });
    if (typeof path !== "string") return;
    try {
      await api.addMaterialsLibrary(path);
      logAction("Add a materials library");
      await load();
    } catch (e) {
      error = String(e);
    }
  }
  const keep = (e: MouseEvent) => e.preventDefault();

  const KINDS: [MaterialItem["kind"], string][] = [
    ["property", "Properties"],
    ["curve", "Curves"],
    ["fit", "Fits"],
    ["model", "Stress–strain"],
    ["fact", "Other data"],
  ];

  /** A curve's small picture: its points as a line, on log scales when it is read so. */
  function preview(it: MaterialItem): string {
    const f = (v: number, log: boolean) => (log ? Math.log10(Math.max(v, 1e-300)) : v);
    const xs = it.points.map((p) => f(p[0], it.log));
    const ys = it.points.map((p) => f(p[1], it.log));
    const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    const sx = (x: number) => 2 + ((x - x0) / (x1 - x0 || 1)) * 116;
    const sy = (y: number) => 34 - ((y - y0) / (y1 - y0 || 1)) * 32;
    return xs.map((x, i) => `${i ? "L" : "M"}${sx(x).toFixed(1)} ${sy(ys[i]).toFixed(1)}`).join("");
  }
</script>

{#snippet tree(lib: string, hs: Heading[], path: string, depth: number)}
  {#each hs as h (h.title)}
    {@const p = `${path}/${h.title}`}
    <button class="heading" style="padding-left: {depth * 12 + 2}px" onmousedown={keep} onclick={() => toggle(p)} aria-expanded={isOpen(p, depth)}>
      <span class="caret">{isOpen(p, depth) ? "▾" : "▸"}</span>{h.title} <span class="small muted">{h.count}</span>
    </button>
    {#if isOpen(p, depth)}
      {@render tree(lib, h.children, p, depth + 1)}
      {#each h.materials as m (m.id)}
        <button class="material" style="padding-left: {depth * 12 + 20}px" onmousedown={keep} onclick={() => void show(lib, m)} title={m.specification}>
          {m.name}
          <span class="small muted">{m.properties} values{m.curves ? `, ${m.curves} curves` : ""}</span>
        </button>
      {/each}
    {/if}
  {/each}
{/snippet}

{#if page}
  <div class="tools">
    <div class="row">
      <button class="link small" onmousedown={keep} onclick={() => (page = null)}>‹ All materials</button>
      <span class="spacer"></span>
      <span class="small muted">{page.libraryTitle}</span>
    </div>
    <div class="title">{page.name}</div>
    <div class="small muted">
      {[page.type, page.group].filter(Boolean).join(" · ")}{page.specification ? ` · ${page.specification}` : ""}
    </div>
    {#if page.notes}<div class="small muted notes">{page.notes}</div>{/if}
  </div>
  <div class="list">
    {#each KINDS as [kind, title] (kind)}
      {@const its = page.items.filter((i) => i.kind === kind)}
      {#if its.length}
        <h3>{title}</h3>
        {#each its as it (it.pick)}
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <div class="entry" class:on={pickedSet.has(it.pick)} onmousedown={keep} onclick={() => tick(it.pick)}
            title="{it.source}{it.reference ? `, ${it.reference}` : ''}">
            <input type="checkbox" checked={pickedSet.has(it.pick)} aria-label="Insert {it.title}" onclick={(e) => e.stopPropagation()} onchange={() => tick(it.pick)} />
            <div class="what">
              <div class="name">{#if kind !== "fact" && kind !== "model"}<code>{it.name}</code>{/if} <span>{it.title}</span></div>
              <div class="value"><code>{it.value}</code>{#if it.basis}<span class="small muted">{it.basis}</span>{/if}</div>
              {#if (kind === "curve" || kind === "model") && it.points.length > 1}
                <svg class="preview" viewBox="0 0 120 36" aria-hidden="true"><path d={preview(it)} /></svg>
              {/if}
              <div class="small muted src">{it.source}{it.reference ? `, ${it.reference}` : ""}</div>
            </div>
          </div>
        {/each}
      {/if}
    {/each}
  </div>
  <div class="go">
    {#if error}<p class="small err">{error}</p>{/if}
    <p class="small muted">Each value goes in as a calc with its source; a curve as a function you can read at any point, with its chart; a stress–strain model as the Annex 3-D curve with Ramberg–Osgood fitted beside it.</p>
    <div class="bar">
      <button disabled={!editable || busy} onmousedown={keep} onclick={() => insert(null)}
        title="A heading, its sources, every value and curve with its chart: for a report's appendix">Insert the whole record</button>
      <span class="spacer"></span>
      <button class="primary" disabled={!editable || busy || picked.length === 0} onmousedown={keep} onclick={() => insert(picked)}
        title={editable ? "Insert the ticked items after the current block (names are checked first)" : "Open the latest version to insert"}>
        {picked.length === 0 ? "Tick items to insert" : `Insert ${picked.length} item${picked.length === 1 ? "" : "s"}`}
      </button>
    </div>
  </div>
{:else}
  <div class="tools">
    <input bind:this={search} type="search" placeholder="Find a material: 6061, 316L, PEEK, Inconel…" aria-label="Find a material" bind:value={query} />
    <div class="row small muted">
      <span>{trees.reduce((n, t) => n + t.found, 0)} of {total}</span>
      <span class="spacer"></span>
      <button class="link small" onmousedown={keep} onclick={addLibrary} title="Add a materials library: a Cruncha library, or a Lacewing Lab (.cicada-materials.json) or Puzzle materials export, read into Cruncha's folder">Add library…</button>
    </div>
  </div>
  <div class="list">
    {#if failed}
      <p class="small err">The materials didn't load: {failed}</p>
    {:else if !libs.length}
      <p class="small muted">Loading…</p>
    {:else}
      {#if error}<p class="small err">{error}</p>{/if}
      {#each trees as t (t.lib.key)}
        <h3>
          {t.lib.title}{#if t.lib.onThisComputer}<span class="here" title="Built on or added to this computer; its sources may not be for sharing">on this computer</span>{/if}
        </h3>
        {#if t.lib.error}
          <p class="small err">{t.lib.error}</p>
        {:else if t.found === 0}
          <p class="small muted">{searching ? `No material matches “${query}”.` : "Empty."}</p>
        {:else}
          {@render tree(t.lib.key, t.tree, t.lib.key, 0)}
        {/if}
      {/each}
    {/if}
  </div>
{/if}

<style>
  .tools { padding: 8px 12px 6px; display: grid; gap: 6px; border-bottom: 1px solid var(--border); }
  .row, .bar { display: flex; gap: 8px; align-items: center; }
  .spacer { flex: 1; }
  .title { font-weight: 600; font-size: 14px; }
  .notes { overflow-wrap: anywhere; }
  .list { overflow: auto; padding: 4px 12px 12px; min-height: 0; }
  h3 { margin: 10px 0 2px; font-size: 11.5px; text-transform: uppercase; letter-spacing: 0.04em; color: var(--muted); font-weight: 600; }
  .here { margin-left: 6px; text-transform: none; letter-spacing: 0; font-weight: 500; color: var(--warn); }
  .heading, .material {
    display: block; width: 100%; text-align: left; border: none; background: none; cursor: pointer; padding: 3px 2px;
    font-size: 13px; color: var(--text);
  }
  .heading { font-weight: 600; }
  .heading:hover, .material:hover { background: var(--sunken); }
  .caret { display: inline-block; width: 14px; color: var(--muted); }
  .entry {
    display: grid; grid-template-columns: auto 1fr; gap: 8px; align-items: start; padding: 6px 4px; cursor: pointer;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
  }
  .entry:hover { background: var(--sunken); }
  .entry.on { background: color-mix(in srgb, var(--accent) 14%, var(--bg)); }
  .entry input { margin: 3px 0 0; }
  .what { min-width: 0; }
  .name { font-size: 13px; }
  .name code { font: 600 13px var(--mono); margin-right: 4px; }
  .value { margin-top: 2px; overflow-wrap: anywhere; }
  .value code { font: 12px var(--mono); color: var(--accent); margin-right: 6px; }
  .src { margin-top: 2px; overflow-wrap: anywhere; }
  .preview { display: block; width: 120px; height: 36px; margin-top: 4px; }
  .preview path { fill: none; stroke: var(--accent); stroke-width: 1.5; }
  .go { padding: 6px 12px 10px; border-top: 1px solid var(--border); display: grid; gap: 4px; }
  .go p { margin: 0; }
  .go button { font-size: 12.5px; padding: 3px 10px; }
  .link { border: none; background: none; padding: 0; color: var(--accent); cursor: pointer; }
  .err { color: var(--danger); }
</style>
