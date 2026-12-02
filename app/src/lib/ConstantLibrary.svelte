<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- The Constants tab of the reference panel (ADR-0043): a published set of physical constants
     (CODATA), searchable. A constant isn't a built-in name: ticked ones are inserted as calcs,
     `G = 6.67430e-11 m³/(kg·s²)`, each described by its name, edition and uncertainty, so the
     value and its source are in the document. The editor checks the names first, as it does
     for a template (ADR-0014 §3). Double-click a constant to insert it at once. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { api, type TemplateDetail, type TemplateSummary } from "./api";
  import { findConstants } from "./templateRef";
  import { logAction } from "./log";

  let {
    editable,
    oninsert,
  }: {
    editable: boolean;
    /** Insert the picked constants' calcs, as a template's cells. */
    oninsert: (t: TemplateDetail, suffix?: string) => Promise<void> | void;
  } = $props();

  let sets = $state<TemplateSummary[]>([]);
  let detail = $state<TemplateDetail | null>(null);
  let failed = $state<string | null>(null);
  let error = $state<string | null>(null);
  let query = $state("");
  /** Ticked constants, by the set's names, in the order ticked. */
  let picked = $state<string[]>([]);
  let busy = $state(false);
  let search: HTMLInputElement | undefined = $state();

  async function show(key: string) {
    detail = await api.template(key);
    picked = [];
  }
  onMount(async () => {
    search?.focus();
    try {
      sets = (await api.templates()).filter((t) => t.isConstants && !t.error && !t.hidden);
      // The current edition first: a superseded set stays for the documents that used it.
      for (const s of sets) {
        const d = await api.template(s.key);
        if (!detail || (detail.constants?.superseded && !d.constants?.superseded)) detail = d;
      }
      if (!detail) failed = "The library has no set of constants.";
    } catch (e) {
      failed = String(e);
    }
  });

  const set = $derived(detail?.constants ?? null);
  const found = $derived(set ? findConstants(set.rows, query) : []);
  const searching = $derived(query.trim() !== "");
  const common = $derived(searching ? [] : found.filter((c) => c.common));
  const pickedSet = $derived(new Set(picked));

  function toggle(name: string) {
    picked = pickedSet.has(name) ? picked.filter((n) => n !== name) : [...picked, name];
  }
  async function insert(names = picked) {
    if (!detail || !editable || busy || names.length === 0) return;
    busy = true;
    error = null;
    try {
      const t = await api.templateConstants(detail.key, names);
      logAction(`Insert constants from ${t.id} ${t.version} (${names.length})`);
      await oninsert(t);
      picked = [];
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
  const keep = (e: MouseEvent) => e.preventDefault();
</script>

{#snippet row(c: NonNullable<typeof set>["rows"][number])}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="entry" class:on={pickedSet.has(c.name)} onmousedown={keep} onclick={() => toggle(c.name)} ondblclick={() => insert([c.name])}
    title={editable ? "Click to tick, double-click to insert" : "Open the latest version to insert"}>
    <input type="checkbox" checked={pickedSet.has(c.name)} aria-label="Insert {c.title}" onclick={(e) => e.stopPropagation()} onchange={() => toggle(c.name)} />
    <div class="what">
      <div class="name"><code>{c.var}</code> <span>{c.title}</span></div>
      <div class="value"><code>{c.value}{c.unit ? ` ${c.unit}` : ""}</code> <span class="small muted">{c.certainty}</span></div>
    </div>
  </div>
{/snippet}

<div class="tools">
  <input bind:this={search} type="search" placeholder="Find a constant: gravity, Boltzmann, k_B, J/K…" aria-label="Find a constant" bind:value={query} />
  {#if set && detail}
    <div class="row small muted">
      {#if sets.length > 1}
        <select aria-label="Edition" value={detail.key} onchange={(e) => void show(e.currentTarget.value)}>
          {#each sets as s (s.key)}<option value={s.key}>{s.title}</option>{/each}
        </select>
      {:else}
        <span>{set.edition}{set.superseded ? " (superseded)" : ""}</span>
      {/if}
      <span class="spacer"></span>
      <span>{found.length} of {set.rows.length}</span>
    </div>
  {/if}
</div>
<div class="list">
  {#if failed}
    <p class="small err">The constants didn't load: {failed}</p>
  {:else if !set}
    <p class="small muted">Loading…</p>
  {:else}
    {#if detail?.problems.length}
      <p class="small err">This set doesn't validate: {detail.problems.slice(0, 3).join("; ")}</p>
    {/if}
    {#if found.length === 0}
      <p class="small muted">No constant matches “{query}”.</p>
    {/if}
    {#if common.length}
      <h3>Common</h3>
      {#each common as c (c.name)}{@render row(c)}{/each}
      <h3>All</h3>
    {/if}
    {#each found as c (c.name)}{@render row(c)}{/each}
    {#if !searching}
      <ul class="notes small muted">
        {#each detail?.references ?? [] as r}<li>{r.work}{r.locator ? `, ${r.locator}` : ""}</li>{/each}
        {#each set.notes as n}<li>{n}</li>{/each}
      </ul>
    {/if}
  {/if}
</div>
<div class="go">
  {#if error}<p class="small err">{error}</p>{/if}
  <p class="small muted">
    A constant is inserted as a calc, with its source in the description: the value is in your document and stays as it is.
  </p>
  <div class="bar">
    {#if picked.length}<button class="link small" onmousedown={keep} onclick={() => (picked = [])}>Clear</button>{/if}
    <span class="spacer"></span>
    <button class="primary" disabled={!editable || busy || picked.length === 0 || !!detail?.problems.length} onmousedown={keep} onclick={() => insert()}
      title={editable ? "Insert the ticked constants as calcs after the current block (names are checked first)" : "Open the latest version to insert"}>
      {picked.length === 0 ? "Tick constants to insert" : picked.length === 1 ? "Insert 1 constant" : `Insert ${picked.length} constants`}
    </button>
  </div>
</div>

<style>
  .tools { padding: 8px 12px 6px; display: grid; gap: 6px; border-bottom: 1px solid var(--border); }
  .row, .bar { display: flex; gap: 8px; align-items: center; }
  .row select { min-width: 0; font-size: 12.5px; }
  .spacer { flex: 1; }
  .list { overflow: auto; padding: 4px 12px 12px; min-height: 0; }
  h3 { margin: 10px 0 2px; font-size: 11.5px; text-transform: uppercase; letter-spacing: 0.04em; color: var(--muted); font-weight: 600; }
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
  .notes { margin: 12px 0 0; padding-left: 18px; }
  .notes li { margin: 2px 0; }
  .go { padding: 6px 12px 10px; border-top: 1px solid var(--border); display: grid; gap: 4px; }
  .go p { margin: 0; }
  .go button.primary { font-size: 12.5px; padding: 3px 10px; }
  .link { border: none; background: none; padding: 0; color: var(--accent); cursor: pointer; }
  .err { color: var(--danger); }
</style>
