<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- Rename a variable (ADR-0045 §3), from the variable browser. The new name is checked as an
     insert's names are, as it is typed: a name the document already uses is refused with a
     free one, a name a calc can't define or code can't spell with the reason. The dialog says
     what will change (definitions, uses, code cells to run again) before anything does; the
     rename changes every definition and use or nothing. Words aren't names: afterwards it
     offers to review the old name where it appears in text. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import Modal from "./Modal.svelte";
  import type { RenamePlan } from "./api";
  import { logAction } from "./log";

  let {
    name,
    plan,
    apply,
    onreview,
    onclose,
  }: {
    name: string;
    /** What the rename would change, or a rejection that says why not. */
    plan: (to: string) => Promise<RenamePlan>;
    /** Make the rename; resolves to how many times the old name still appears in text. */
    apply: (to: string) => Promise<{ plan: RenamePlan; inText: number }>;
    /** Open Replace on the old name in text. */
    onreview: (to: string) => void;
    onclose: () => void;
  } = $props();

  let to = $state(untrack(() => name));
  let checked = $state<{ to: string; plan: RenamePlan | null; error: string | null } | null>(null);
  let busy = $state(false);
  let failed = $state<string | null>(null);
  let done = $state<{ to: string; plan: RenamePlan; inText: number } | null>(null);
  let input: HTMLInputElement | undefined = $state();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let asked = 0;

  onMount(() => {
    input?.focus();
    input?.select();
    return () => clearTimeout(timer);
  });

  const same = $derived(to.trim() === "" || to.trim() === name);
  const ready = $derived(!same && checked?.to === to.trim() && !!checked.plan);
  /** "A free name: M2" in a refusal: offered as a button. */
  const free = $derived(checked?.error?.match(/A free name: (.+)$/)?.[1] ?? null);

  function check() {
    clearTimeout(timer);
    failed = null;
    const want = to.trim();
    if (!want || want === name) return void (checked = null);
    timer = setTimeout(async () => {
      const n = ++asked;
      try {
        const p = await plan(want);
        if (n === asked) checked = { to: want, plan: p, error: null };
      } catch (e) {
        if (n === asked) checked = { to: want, plan: null, error: String(e) };
      }
    }, 150);
  }

  async function rename() {
    if (!ready || busy) return;
    busy = true;
    failed = null;
    try {
      const want = to.trim();
      logAction("Rename a variable");
      const r = await apply(want);
      done = { to: want, ...r };
    } catch (e) {
      failed = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
</script>

<Modal title="Rename {name}" onclose={onclose} width={480}>
  {#if done}
    <p><code>{name}</code> is now <code>{done.to}</code>: {count(done.plan.definitions, "definition", "definitions")}, {count(done.plan.uses, "use", "uses")}.</p>
    {#if done.plan.codeCells}
      <p class="small note">{count(done.plan.codeCells, "code cell changed and waits", "code cells changed and wait")} for Run.</p>
    {/if}
    {#if done.inText}
      <p>
        <code>{name}</code> also appears {count(done.inText, "time", "times")} in text, descriptions or captions. A rename doesn't change words.
      </p>
    {/if}
  {:else}
    <label class="row">
      <span class="small muted">New name</span>
      <input bind:this={input} type="text" spellcheck="false" autocomplete="off" aria-label="New name for {name}" bind:value={to} oninput={check}
        onkeydown={(e) => e.key === "Enter" && (e.preventDefault(), void rename())} />
    </label>
    {#if checked?.error && checked.to === to.trim()}
      <p class="small err">
        {free ? checked.error.replace(/ A free name: .+$/, "") : checked.error}
        {#if free}<button class="link" onclick={() => ((to = free!), check())}>Use {free}</button>{/if}
      </p>
    {:else if ready && checked?.plan}
      <p class="small">
        Changes {count(checked.plan.definitions, "definition", "definitions")} and {count(checked.plan.uses, "cell that uses it", "cells that use it")},
        in one step you can undo.
      </p>
      {#if checked.plan.codeCells}
        <p class="small note">{count(checked.plan.codeCells, "Python or Rust cell changes and will need", "Python or Rust cells change and will need")} Run again.</p>
      {/if}
      {#each checked.plan.warnings as w (w)}<p class="small note">{w}</p>{/each}
    {:else}
      <p class="small muted">Every definition and use is renamed together, in calcs, Python and Rust, or nothing is. Words in text are left as they are.</p>
    {/if}
    {#if failed}<p class="small err">{failed}</p>{/if}
  {/if}
  {#snippet footer()}
    {#if done}
      {#if done.inText}<button onclick={() => (onreview(done!.to), onclose())}>Review in text…</button>{/if}
      <button class="primary" onclick={onclose}>Done</button>
    {:else}
      <button onclick={onclose} disabled={busy}>Cancel</button>
      <button class="primary" onclick={() => void rename()} disabled={!ready || busy}>{busy ? "Renaming…" : "Rename"}</button>
    {/if}
  {/snippet}
</Modal>

<style>
  .row { display: grid; gap: 4px; margin-bottom: 8px; }
  .row input { font: 14px var(--mono); }
  p { margin: 6px 0; }
  code { font: 13px var(--mono); }
  .err { color: var(--danger); }
  .note { background: var(--warn-bg); padding: 3px 8px; border-radius: 4px; }
  .link { border: none; background: none; padding: 0; margin-left: 6px; color: var(--accent); cursor: pointer; font-size: inherit; }
</style>
