<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- The find bar (ADR-0045 §1, §2). Find looks at everything written in the document and says
     how many matches are of each kind; Replace changes words only (prose, descriptions,
     captions), or only the code cell or calc the user was in, and the bar says what it leaves
     alone. A match in a calc, a description or a caption is quoted here, since typeset math
     and attributes have nowhere to show a highlight. The editor owns the search; this draws it. -->
<script lang="ts">
  import { keys } from "./keys";
  import { canReplace, countsByKind, type FindState, type Query } from "./editor/find";

  let {
    find,
    query = $bindable(),
    replacement = $bindable(),
    replaceOpen = $bindable(),
    editable,
    scopeLabel,
    busy,
    onsearch,
    onstep,
    onreplace,
    onreplaceall,
    onwiden,
    onclose,
  }: {
    find: FindState;
    query: Query;
    replacement: string;
    replaceOpen: boolean;
    /** False in a past version: find only. */
    editable: boolean;
    /** "In this Python cell" when the search is limited to one cell. */
    scopeLabel: string | null;
    busy: boolean;
    onsearch: () => void;
    onstep: (by: 1 | -1) => void;
    onreplace: () => void;
    onreplaceall: () => void;
    onwiden: () => void;
    /** Close, leaving the cursor at the current match (a calc opens at it). */
    onclose: () => void;
  } = $props();

  let input: HTMLInputElement | undefined = $state();
  let root: HTMLDivElement | undefined = $state();

  export function focus() {
    input?.focus();
    input?.select();
  }
  export function hasFocus(): boolean {
    return !!root && root.contains(document.activeElement);
  }

  const current = $derived(find.current >= 0 ? find.matches[find.current] : null);
  const reach = $derived(find.matches.filter((m) => canReplace(m, find.scope)));
  const left = $derived(find.matches.filter((m) => !canReplace(m, find.scope)));
  const KIND: Record<string, string> = { text: "Text", calc: "Calc", code: "Code", description: "Description", caption: "Caption", raw: "Source" };

  function toggle(key: "matchCase" | "wholeWord") {
    query = { ...query, [key]: !query[key] };
    onsearch();
  }
  function key(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    } else if (e.key === "Enter" && e.target === input) {
      e.preventDefault();
      onstep(e.shiftKey ? -1 : 1);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="find" role="search" aria-label="Find in the document" bind:this={root} onkeydown={key}>
  <div class="line">
    {#if editable}
      <button class="tog" aria-expanded={replaceOpen} aria-label="Replace" title={keys("Replace (⌥⌘F)")} onclick={() => (replaceOpen = !replaceOpen)}>{replaceOpen ? "▾" : "▸"}</button>
    {/if}
    <input bind:this={input} type="text" spellcheck="false" autocomplete="off" placeholder="Find" aria-label="Find"
      value={query.text} oninput={(e) => ((query = { ...query, text: e.currentTarget.value }), onsearch())} />
    <span class="count small muted" aria-live="polite">
      {#if !query.text}{:else if find.matches.length === 0}No matches{:else}{find.current + 1} of {find.matches.length}{/if}
    </span>
    <button class="opt" class:on={query.matchCase} aria-pressed={query.matchCase} title="Match case" onclick={() => toggle("matchCase")}>Aa</button>
    <button class="opt" class:on={query.wholeWord} aria-pressed={query.wholeWord} title="Whole words only" onclick={() => toggle("wholeWord")}><u>ab</u></button>
    <button class="opt" disabled={find.matches.length === 0} aria-label="Previous match" title={keys("Previous (⇧⌘G, or ⇧Enter)")} onclick={() => onstep(-1)}>↑</button>
    <button class="opt" disabled={find.matches.length === 0} aria-label="Next match" title={keys("Next (⌘G, or Enter)")} onclick={() => onstep(1)}>↓</button>
    <button class="opt x" aria-label="Close find" title="Close (Esc): the cursor goes to the match" onclick={onclose}>×</button>
  </div>
  {#if replaceOpen && editable}
    <div class="line">
      <span class="tog"></span>
      <input type="text" spellcheck="false" autocomplete="off" placeholder="Replace with" aria-label="Replace with" bind:value={replacement}
        onkeydown={(e) => e.key === "Enter" && (e.preventDefault(), onreplace())} />
      <button disabled={busy || !current || !canReplace(current, find.scope)} onclick={onreplace}
        title={current && !canReplace(current, find.scope) ? "This match isn't replaced from here: go to the next" : "Replace this match and go to the next"}>Replace</button>
      <button disabled={busy || reach.length === 0} onclick={onreplaceall} title="Replace every match that can be replaced, as one step you can undo">
        {reach.length ? `All ${reach.length}` : "All"}
      </button>
    </div>
  {/if}
  {#if scopeLabel}
    <p class="small scope">
      {scopeLabel} only.
      <button class="link" onclick={onwiden}>Search the whole document</button>
    </p>
  {/if}
  {#if find.matches.length}
    <p class="small muted">{countsByKind(find.matches)}</p>
    {#if replaceOpen && editable && left.length}
      <p class="small note">
        {countsByKind(left)} {left.length === 1 ? "is" : "are"} not replaced from here: rename a variable in Variables, or edit the cell.
      </p>
    {/if}
    {#if current && !current.range}
      <p class="quote small">
        <span class="kind">{KIND[current.kind]}</span>
        <code>{current.quote.text.slice(0, current.quote.start)}<mark>{current.quote.text.slice(current.quote.start, current.quote.end)}</mark>{current.quote.text.slice(current.quote.end)}</code>
        {#if editable && current.kind !== "raw"}<button class="link" onclick={onclose} title="Close find and go there (Esc)">Go there</button>{/if}
      </p>
    {/if}
  {/if}
</div>

<style>
  .find {
    display: grid; gap: 5px; padding: 8px 10px; background: var(--panel); border: 1px solid var(--border); border-radius: 8px;
    box-shadow: 0 6px 18px rgb(0 0 0 / 0.18); font-family: var(--sans);
  }
  .line { display: flex; gap: 5px; align-items: center; }
  .line input { flex: 1; min-width: 0; font-size: 13px; }
  .line button { padding: 2px 8px; font-size: 12.5px; white-space: nowrap; }
  .tog { width: 22px; flex: none; padding: 2px 0 !important; text-align: center; border: none; background: none; color: var(--muted); }
  .opt { min-width: 28px; padding: 2px 5px !important; }
  .opt.on { background: color-mix(in srgb, var(--accent) 22%, var(--panel)); border-color: var(--accent); }
  .x { border: none; background: none; color: var(--muted); font-size: 16px !important; line-height: 1; }
  .count { min-width: 64px; text-align: right; white-space: nowrap; }
  p { margin: 0; }
  .scope { color: var(--text); }
  .note { color: var(--warn, var(--muted)); background: var(--warn-bg); padding: 2px 6px; border-radius: 4px; }
  .quote { display: flex; gap: 6px; align-items: baseline; }
  .quote code { flex: 1; min-width: 0; font: 12px var(--mono); overflow-wrap: anywhere; }
  .quote mark { background: color-mix(in srgb, var(--accent) 45%, transparent); color: inherit; border-radius: 2px; }
  .kind { font-size: 11px; text-transform: uppercase; letter-spacing: 0.04em; color: var(--muted); }
  .link { border: none; background: none; padding: 0; color: var(--accent); cursor: pointer; font-size: inherit; }
</style>
