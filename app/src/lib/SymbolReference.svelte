<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- The Symbols tab of the reference panel (ADR-0052 §3): Greek letters, unit symbols,
     operators, scripts and arrows, each with its shortcut (\alpha then Tab), so the palette
     teaches the keyboard way. A click inserts the symbol where the cursor is: the calc being
     edited, its description, or prose (else a new calc). Buttons don't take focus. Recently
     used symbols stay at the top (this computer's local storage). -->
<script lang="ts">
  import { onMount } from "svelte";
  import type { SymbolEntry } from "./api";
  import { loadSymbols, symbolTable } from "./editor/symbols";
  import { findSymbols, grouped, recentSymbols, useSymbol } from "./symbolRef";
  import { logAction } from "./log";

  let {
    editable,
    oninsert,
  }: {
    editable: boolean;
    /** Type `text` where the cursor is (Editor.insertSymbol). */
    oninsert: (text: string) => void;
  } = $props();

  let table = $state<SymbolEntry[]>(symbolTable());
  let failed = $state(false);
  let query = $state("");
  let recent = $state<string[]>(recentSymbols());
  let copied = $state<string | null>(null);
  let search: HTMLInputElement | undefined = $state();

  onMount(() => {
    search?.focus();
    if (!table.length)
      void loadSymbols().then(() => {
        table = symbolTable();
        failed = !table.length;
      });
  });

  const groups = $derived(grouped(findSymbols(table, query)));
  const recentEntries = $derived(
    query.trim() ? [] : recent.map((t) => table.find((e) => e.text === t)).filter((e): e is SymbolEntry => !!e),
  );

  function insert(e: SymbolEntry) {
    if (!editable) return;
    oninsert(e.text);
    recent = useSymbol(e.text);
    logAction(`Insert symbol \\${e.name}`);
  }
  async function copy(e: SymbolEntry) {
    try {
      await navigator.clipboard.writeText(e.text);
      copied = e.text;
      recent = useSymbol(e.text);
      setTimeout(() => (copied = copied === e.text ? null : copied), 1200);
    } catch {
      /* no clipboard */
    }
  }
  const keep = (e: MouseEvent) => e.preventDefault();
  const tip = (names: SymbolEntry[]) =>
    `${names.map((n) => `\\${n.name}`).join(" or ")} then Tab${names[0].note ? `: ${names[0].note}` : ""}${names[0].calc ? "" : " (text only: calcs don't read it)"}`;
</script>

{#snippet cell(names: SymbolEntry[])}
  {@const e = names[0]}
  <div class="sym" class:text-only={!e.calc}>
    <button class="char" disabled={!editable} onmousedown={keep} onclick={() => insert(e)} title={tip(names)} aria-label="Insert {e.text} ({e.name})">{e.text}</button>
    <div class="what">
      <code>\{e.name}</code>
      <span class="small muted">{e.calc ? e.note : "text only"}</span>
    </div>
    <button class="small link" onmousedown={keep} onclick={() => copy(e)} title="Copy {e.text}">{copied === e.text ? "Copied" : "Copy"}</button>
  </div>
{/snippet}

<div class="tools">
  <input bind:this={search} type="search" placeholder="Find a symbol: alpha, deg, ohm, ≤, arrow…" aria-label="Find a symbol" bind:value={query} />
  <p class="small muted hint">
    Type <code>\alpha</code> then <kbd>Tab</kbd> for α in a calc, a description or prose; <code>\α</code> then <kbd>Tab</kbd> gives the name.
    Units also read <code>'degC'</code>, <code>'um'</code> and <code>'kohm'</code>, shown as °C, µm and kΩ.
  </p>
</div>
<div class="list">
  {#if failed}
    <p class="small err">The symbols didn't load.</p>
  {:else if !table.length}
    <p class="small muted">Loading…</p>
  {:else if !groups.length}
    <p class="small muted">No symbol matches “{query}”.</p>
  {/if}
  {#if recentEntries.length}
    <h4>Recently used</h4>
    <div class="recent">
      {#each recentEntries as e (e.text)}
        <button class="char" disabled={!editable} onmousedown={keep} onclick={() => insert(e)} title={tip([e])}>{e.text}</button>
      {/each}
    </div>
  {/if}
  {#each groups as g (g.group)}
    <h4>{g.group}</h4>
    {#each g.entries as names (names[0].text)}
      {@render cell(names)}
    {/each}
  {/each}
</div>

<style>
  .tools { padding: 8px 12px 6px; display: grid; gap: 6px; border-bottom: 1px solid var(--border); }
  .hint { margin: 0; }
  .list { overflow: auto; padding: 4px 12px 16px; min-height: 0; }
  h4 { font-size: 11px; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); margin: 14px 0 4px; }
  .sym {
    display: grid; grid-template-columns: 2.4em 1fr auto; gap: 8px; align-items: center; padding: 3px 0;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
  }
  .sym.text-only .char { color: var(--muted); }
  .char {
    font-size: 17px; line-height: 1.2; min-width: 2.2em; padding: 2px 4px; border-radius: 5px; cursor: pointer;
    border: 1px solid var(--border); background: var(--bg); color: var(--text);
  }
  .char:hover:not(:disabled) { background: var(--sunken); }
  .what { display: flex; gap: 8px; align-items: baseline; min-width: 0; }
  .what span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .recent { display: flex; flex-wrap: wrap; gap: 4px; }
  .link { border: none; background: none; padding: 0; color: var(--accent); cursor: pointer; }
  code, kbd { font: 12px var(--mono); }
  .err { color: var(--danger); }
</style>
