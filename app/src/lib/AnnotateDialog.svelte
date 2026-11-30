<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!--
  Annotate (ADR-0031 §11, item 10): arrows, lines, boxes, ellipses, text and leaders drawn over
  the image as shown (turned and cropped), stored as the block's `overlay`, never in its pixels.
  The drawing is the same SVG the editor and the report use (overlay.ts); on top of it sit
  invisible hit targets and the selected shape's handles. Nothing changes until Apply, which is
  one edit (one undo); ⌘Z undoes inside the dialog.
-->
<script lang="ts">
  import Modal from "./Modal.svelte";
  import { keys } from "./keys";
  import { imageUrl } from "./api";
  import { shownSize, type ImageAttrs } from "./editor/imageEdit";
  import { COLORS, SIZES, WIDTHS, labelsTooLarge, normalize, overlaySvg, shapesOf, type Shape, type ShapeType } from "./editor/overlay";

  let {
    doc,
    attrs,
    onapply,
    onclose,
  }: {
    doc: string;
    attrs: ImageAttrs;
    onapply: (overlay: Shape[]) => void;
    onclose: () => void;
  } = $props();

  type Tool = "select" | ShapeType;
  const TOOLS: { id: Tool; label: string; key: string; title: string }[] = [
    { id: "select", label: "Select", key: "v", title: "Select, move and resize (V)" },
    { id: "arrow", label: "→ Arrow", key: "a", title: "Arrow (A)" },
    { id: "line", label: "╱ Line", key: "l", title: "Line (L)" },
    { id: "rect", label: "▭ Box", key: "b", title: "Box (B)" },
    { id: "ellipse", label: "◯ Ellipse", key: "e", title: "Ellipse (E)" },
    { id: "text", label: "T Text", key: "t", title: "Text (T)" },
    { id: "leader", label: "↖ Leader", key: "k", title: "Leader: an arrow to a point, with a label (K)" },
  ];

  // svelte-ignore state_referenced_locally
  let shapes = $state<Shape[]>(shapesOf(attrs.overlay));
  let undoStack: string[] = [];
  let tool = $state<Tool>("arrow");
  let selected = $state<string | null>(null);
  let color = $state(COLORS[0]);
  let width = $state(WIDTHS[1].value);
  let size = $state(SIZES[1].value);
  let textInput = $state<HTMLInputElement | null>(null);

  // svelte-ignore state_referenced_locally
  const [W, H] = shownSize(attrs);
  const box = $derived.by((): [number, number] => {
    const maxH = Math.max(240, Math.min(560, window.innerHeight - 320));
    const k = Math.min(760 / W, maxH / H);
    return [Math.max(1, Math.round(W * k)), Math.max(1, Math.round(H * k))];
  });
  // svelte-ignore state_referenced_locally
  const url = imageUrl(doc, attrs.asset, { orient: attrs.orient, flip: attrs.flip, crop: attrs.crop, angle: attrs.angle, adjust: attrs.adjust }, 760 * (window.devicePixelRatio || 1));
  const drawing = $derived(overlaySvg(shapes, W, H));
  /** Labels that can't fit the picture (REP-12): clipped, the same in the editor and in print. */
  const tooLarge = $derived(labelsTooLarge(shapes, W, H));
  const current = $derived(shapes.find((s) => s.id === selected) ?? null);
  /** viewBox units per screen pixel: handles and hit lines keep their screen size. */
  const px = $derived(W / box[0]);

  function snapshot() {
    undoStack.push(JSON.stringify(shapes));
    if (undoStack.length > 100) undoStack.shift();
  }
  function undo() {
    const prev = undoStack.pop();
    if (prev) {
      shapes = JSON.parse(prev);
      if (!shapes.some((s) => s.id === selected)) selected = null;
    }
  }
  const newId = () => `s${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
  const at = (e: PointerEvent, el: Element): [number, number] => {
    const r = el.getBoundingClientRect();
    return [Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)), Math.min(1, Math.max(0, (e.clientY - r.top) / r.height))];
  };
  function update(id: string, change: Partial<Shape>) {
    shapes = shapes.map((s) => (s.id === id ? normalize({ ...s, ...change }) : s));
  }

  // ---- Drawing and dragging ----

  let drag: { kind: "new" | "move" | "p1" | "p2"; id: string; from: [number, number]; start: Shape } | null = null;
  let stage: SVGSVGElement;

  function down(e: PointerEvent, hitId: string | null = null, handle: "p1" | "p2" | null = null) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const p = at(e, stage);
    if (handle && selected) {
      snapshot();
      drag = { kind: handle, id: selected, from: p, start: { ...current! } };
    } else if (tool === "select" || hitId) {
      selected = hitId;
      if (hitId) {
        snapshot();
        const s = shapes.find((x) => x.id === hitId)!;
        drag = { kind: "move", id: hitId, from: p, start: { ...s } };
        color = s.color;
        width = s.width;
        size = s.size;
      }
      if (hitId && tool !== "select") tool = "select";
    } else {
      snapshot();
      const s = normalize({ id: newId(), type: tool, x1: p[0], y1: p[1], x2: p[0], y2: p[1], color, width, size, text: "" });
      shapes = [...shapes, s];
      selected = s.id;
      drag = { kind: "new", id: s.id, from: p, start: s };
    }
    stage.setPointerCapture(e.pointerId);
  }

  function move(e: PointerEvent) {
    if (!drag) return;
    const p = at(e, stage);
    const s = drag.start;
    const [dx, dy] = [p[0] - drag.from[0], p[1] - drag.from[1]];
    if (drag.kind === "new" || drag.kind === "p2") update(drag.id, { x2: p[0], y2: p[1] });
    else if (drag.kind === "p1") update(drag.id, { x1: p[0], y1: p[1] });
    else update(drag.id, { x1: s.x1 + dx, y1: s.y1 + dy, x2: s.x2 + dx, y2: s.y2 + dy });
  }

  function up() {
    if (!drag) return;
    const d = drag;
    drag = null;
    const s = shapes.find((x) => x.id === d.id);
    if (!s || d.kind !== "new") return;
    const tiny = Math.hypot((s.x2 - s.x1) * W, (s.y2 - s.y1) * H) < 6 * px;
    if (s.type === "text") {
      queueMicrotask(() => textInput?.focus());
    } else if (tiny) {
      // A click with a drawing tool: a leader gets a default length; other shapes need a drag.
      if (s.type === "leader") {
        update(s.id, { x2: Math.min(0.98, s.x1 + 0.12), y2: Math.min(0.98, s.y1 + 0.1) });
      } else {
        shapes = shapes.filter((x) => x.id !== s.id);
        selected = null;
        undoStack.pop();
        return;
      }
    }
    if (s.type === "leader") queueMicrotask(() => textInput?.focus());
  }

  // ---- Style of the selected shape (and of the next one drawn) ----

  function style(change: Partial<Pick<Shape, "color" | "width" | "size">>) {
    if (change.color) color = change.color;
    if (change.width) width = change.width;
    if (change.size) size = change.size;
    if (current) {
      snapshot();
      update(current.id, change);
    }
  }

  function remove() {
    if (!current) return;
    snapshot();
    shapes = shapes.filter((s) => s.id !== current!.id);
    selected = null;
  }

  function key(e: KeyboardEvent) {
    const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement;
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "z" && !typing) {
      e.preventDefault();
      undo();
    } else if ((e.key === "Delete" || e.key === "Backspace") && !typing && current) {
      e.preventDefault();
      remove();
    } else if (!typing && !e.metaKey && !e.ctrlKey && !e.altKey) {
      const t = TOOLS.find((x) => x.key === e.key.toLowerCase());
      if (t) tool = t.id;
    }
  }

  /** Invisible targets for picking a shape: wide strokes along its outline. */
  function hitPath(s: Shape): string {
    const [x1, y1, x2, y2] = [s.x1 * W, s.y1 * H, s.x2 * W, s.y2 * H];
    if (s.type === "rect") return `M${x1},${y1}H${x2}V${y2}H${x1}Z`;
    if (s.type === "ellipse") {
      const [cx, cy, rx, ry] = [(x1 + x2) / 2, (y1 + y2) / 2, Math.abs(x2 - x1) / 2 || 1, Math.abs(y2 - y1) / 2 || 1];
      return `M${cx - rx},${cy}a${rx},${ry} 0 1,0 ${2 * rx},0a${rx},${ry} 0 1,0 ${-2 * rx},0`;
    }
    if (s.type === "text") {
      const lines = s.text.split("\n");
      const fs = s.size * W;
      const w = Math.max(fs * 2, Math.max(...lines.map((l) => l.length)) * fs * 0.58);
      const h = lines.length * fs * 1.2;
      return `M${x1},${y1 - h / 2}h${w}v${h}h${-w}Z`;
    }
    return `M${x1},${y1}L${x2},${y2}`;
  }
</script>

<svelte:window onkeydown={key} />

<Modal title="Annotate" {onclose} width={Math.max(620, box[0] + 40)}>
  <div class="bar" role="toolbar" aria-label="Annotation tools">
    {#each TOOLS as t (t.id)}
      <button class:on={tool === t.id} title={t.title} aria-pressed={tool === t.id} onclick={() => (tool = t.id)}>{t.label}</button>
    {/each}
  </div>
  <div class="bar" role="toolbar" aria-label="Style">
    {#each COLORS as c (c)}
      <button class="swatch" class:on={color === c} style="background: {c}" title={c} aria-label="Colour {c}" onclick={() => style({ color: c })}></button>
    {/each}
    <span class="sep"></span>
    {#each WIDTHS as w (w.value)}
      <button class:on={width === w.value} onclick={() => style({ width: w.value })}>{w.label}</button>
    {/each}
    <span class="sep"></span>
    <span class="small muted">Text</span>
    {#each SIZES as z (z.value)}
      <button class:on={size === z.value} onclick={() => style({ size: z.value })}>{z.label}</button>
    {/each}
  </div>
  <div class="stage" style="width: {box[0]}px; height: {box[1]}px">
    <img src={url} alt="" draggable="false" />
    <div class="drawn">{@html drawing}</div>
    <svg
      bind:this={stage}
      class="hits"
      class:drawing={tool !== "select"}
      viewBox="0 0 {W} {H}"
      role="application"
      aria-label="Annotation canvas: drag to draw"
      onpointerdown={(e) => down(e)}
      onpointermove={move}
      onpointerup={up}
      onpointercancel={up}
    >
      {#each shapes as s (s.id)}
        <path
          d={hitPath(s)}
          class="hit"
          stroke-width={14 * px}
          fill={s.type === "text" ? "transparent" : "none"}
          role="presentation"
          onpointerdown={(e) => down(e, s.id)}
        />
      {/each}
      {#if current}
        <path d={hitPath(current)} class="outline" stroke-width={1.5 * px} fill="none" stroke-dasharray="{4 * px} {3 * px}" />
        {#if current.type !== "text"}
          {#each [["p1", current.x1, current.y1], ["p2", current.x2, current.y2]] as const as [h, x, y] (h)}
            <circle
              cx={x * W}
              cy={y * H}
              r={6 * px}
              class="handle"
              stroke-width={1.5 * px}
              role="presentation"
              onpointerdown={(e) => down(e, null, h)}
            />
          {/each}
        {/if}
      {/if}
    </svg>
  </div>
  <div class="props">
    {#if current && (current.type === "text" || current.type === "leader")}
      <label for="annot-text">Text</label>
      <input
        id="annot-text"
        bind:this={textInput}
        value={current.text}
        placeholder="Label"
        onfocus={snapshot}
        oninput={(e) => update(current!.id, { text: (e.currentTarget as HTMLInputElement).value })}
        onkeydown={(e) => e.key === "Enter" && (e.currentTarget as HTMLInputElement).blur()}
      />
    {/if}
    {#if current}
      <button onclick={remove}>Delete</button>
    {/if}
    {#if tooLarge.length}
      <span class="small warn" role="status">Too large for the picture, so cut off at its edge (here and in print): {tooLarge.map((t) => `“${t}”`).join(", ")}. Make the text smaller or shorter.</span>
    {/if}
    <span class="small muted grow">
      {shapes.length} annotation{shapes.length === 1 ? "" : "s"}. Drag to draw; click a shape to select it, drag it or its ends to move;
      Delete removes it; {keys("⌘Z")} undoes. They stay with the picture when it's cropped or turned, and print over it.
    </span>
  </div>
  {#snippet footer()}
    <button onclick={() => { snapshot(); shapes = []; selected = null; }} disabled={!shapes.length}>Remove all</button>
    <span class="grow"></span>
    <button onclick={onclose}>Cancel</button>
    <button class="primary" onclick={() => onapply($state.snapshot(shapes).map((s) => normalize(s)))}>Apply</button>
  {/snippet}
</Modal>

<style>
  .bar { display: flex; flex-wrap: wrap; gap: 4px; align-items: center; margin-bottom: 8px; }
  .bar button { font-size: 12px; padding: 2px 8px; }
  .bar button.on { background: var(--accent); color: var(--accent-fg, white); border-color: var(--accent); }
  .warn { color: var(--warn); flex-basis: 100%; }
  .swatch { width: 20px; height: 20px; padding: 0 !important; border-radius: 50%; border: 1px solid var(--border); }
  .swatch.on { outline: 2px solid var(--accent); outline-offset: 2px; background-clip: padding-box; }
  .sep { width: 1px; height: 18px; background: var(--border); margin: 0 4px; }
  .stage { position: relative; margin: 0 auto; background: rgb(127 127 127 / 0.1); user-select: none; }
  .stage img { position: absolute; inset: 0; width: 100%; height: 100%; display: block; }
  .drawn { position: absolute; inset: 0; pointer-events: none; }
  .drawn :global(svg) { width: 100%; height: 100%; display: block; }
  .hits { position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; }
  .hits.drawing { cursor: crosshair; }
  .hit { stroke: transparent; pointer-events: all; cursor: move; }
  .outline { stroke: var(--accent, #e8a33d); pointer-events: none; }
  .handle { fill: white; stroke: var(--accent, #e8a33d); cursor: grab; }
  .props { display: flex; gap: 8px; align-items: center; margin-top: 10px; min-height: 30px; }
  .props input { flex: 0 1 260px; }
  .grow { flex: 1; }
</style>
