// SPDX-License-Identifier: GPL-3.0-or-later
// Conversion between store cells and editor blocks.
//
// A prose cell's `source` is the ProseMirror JSON of its block without the cell attributes
// (`{"type":"paragraph","content":[…]}`), as the store and sample documents already use.
import { Node } from "prosemirror-model";
import type { Cell } from "../api";
import { PROSE_TYPES, schema } from "./schema";

const CODE_KINDS = new Set(["python", "rust", "tex"]);

function textParagraph(text: string) {
  return { type: "paragraph", content: text ? [{ type: "text", text }] : [] };
}

/** Does `shown` hold everything `stored` says? Objects may gain keys (an attribute this build
 *  adds with its default), and a missing value is the same as null or an empty list; nothing
 *  stored may be dropped or changed. */
function keeps(stored: unknown, shown: unknown): boolean {
  if (stored === null || stored === undefined) return true;
  if (Array.isArray(stored)) {
    if (shown === undefined && stored.length === 0) return true;
    return Array.isArray(shown) && shown.length === stored.length && stored.every((s, i) => keeps(s, shown[i]));
  }
  if (typeof stored === "object") {
    if (typeof shown !== "object" || shown === null || Array.isArray(shown)) return false;
    const o = shown as Record<string, unknown>;
    return Object.entries(stored as Record<string, unknown>).every(([k, v]) => keeps(v, o[k]));
  }
  return stored === shown;
}

/** The editor block for a cell. Never throws, and never shows a prose cell as anything it
 *  isn't: one this build can't show exactly (a node type, mark or attribute it doesn't know,
 *  ADR-0032 UI-6) is a read-only `raw` block that keeps its source as it is. */
export function cellToNode(c: Cell): Node {
  const attrsJson = JSON.stringify(c.attrs ?? {});
  const cell = { id: c.id, key: c.order_key, cellAttrs: attrsJson };
  switch (c.kind) {
    case "prose": {
      let json: PMJson;
      try {
        json = JSON.parse(c.source);
      } catch {
        // Text that isn't JSON is a plain paragraph (as cruncha_prose::parse_json reads it).
        return Node.fromJSON(schema, { ...textParagraph(c.source), attrs: cell });
      }
      try {
        if (json && typeof json === "object" && PROSE_TYPES.has(json.type)) {
          const node = Node.fromJSON(schema, { ...json, attrs: { ...(json.attrs ?? {}), ...cell } });
          node.check();
          if (keeps(withoutCellAttrs(structuredClone(json)), withoutCellAttrs(node.toJSON()))) return node;
        }
      } catch {
        // shown as stored, below
      }
      return schema.nodes.raw.create({ ...cell, kind: "prose", source: c.source });
    }
    case "calc":
      return schema.nodes.calc.create({ ...cell, source: c.source, cellAttrs: attrsJson });
    default:
      if (CODE_KINDS.has(c.kind)) {
        return schema.nodes.code_block.create(
          { ...cell, lang: c.kind, cellAttrs: attrsJson },
          c.source ? schema.text(c.source) : null,
        );
      }
      return schema.nodes.raw.create({ ...cell, kind: c.kind, source: c.source, cellAttrs: attrsJson });
  }
}

/** The cell content of a block: everything the store keeps, except bookkeeping. */
export interface CellContent {
  id: string;
  kind: string;
  order_key: string;
  source: string;
  attrs: unknown;
  /** A pasted cell's origin (`document:<id>@v<n>`, ADR-0024): a new cell with one is
   *  committed as Imported. Not part of the stored cell. */
  from?: string | null;
}

function parseAttrs(json: string): unknown {
  try {
    return JSON.parse(json);
  } catch {
    return {};
  }
}

export function nodeToContent(n: Node): CellContent {
  const base = { id: n.attrs.id as string, order_key: n.attrs.key as string };
  const from = n.attrs.from ? { from: n.attrs.from as string } : {};
  switch (n.type.name) {
    case "paragraph":
    case "heading":
    case "bullet_list":
    case "ordered_list":
    case "blockquote":
    case "horizontal_rule":
    case "page_break":
    case "image":
    case "image_row":
      return { ...base, kind: "prose", source: JSON.stringify(withoutCellAttrs(n.toJSON())), attrs: parseAttrs(n.attrs.cellAttrs) };
    case "calc":
      return { ...base, kind: "calc", source: n.attrs.source, attrs: parseAttrs(n.attrs.cellAttrs), ...from };
    case "code_block":
      return { ...base, kind: n.attrs.lang, source: n.textContent, attrs: parseAttrs(n.attrs.cellAttrs), ...from };
    default:
      return { ...base, kind: n.attrs.kind, source: n.attrs.source, attrs: parseAttrs(n.attrs.cellAttrs), ...from };
  }
}

interface PMJson {
  type: string;
  attrs?: Record<string, unknown>;
  content?: PMJson[];
  [k: string]: unknown;
}

/** ProseMirror JSON without the cell attributes (`id`, `key`, `cellAttrs`), at every depth: a
 *  paragraph inside a list carries them too, as defaults. */
function withoutCellAttrs(json: PMJson): PMJson {
  if (json.attrs) {
    const { id: _i, key: _k, cellAttrs: _a, ...rest } = json.attrs;
    if (Object.keys(rest).length) json.attrs = rest;
    else delete json.attrs;
  }
  if (json.content) json.content = json.content.map(withoutCellAttrs);
  return json;
}

/** A prose cell's source as short text, Markdown-like (`## Title`, `- item`), for lists of
 *  changes such as proposals. A link is its text and its address, `text (https://…)`, so a
 *  reviewer sees where it goes (ADR-0032 UI-13). Other text is returned as it is. */
export function proseText(source: string): string {
  let json: PMJson;
  try {
    json = JSON.parse(source);
  } catch {
    return source;
  }
  const href = (c: PMJson): string | null => {
    const m = Array.isArray(c.marks) ? (c.marks as PMJson[]).find((k) => k.type === "link") : undefined;
    return m ? String(m.attrs?.href ?? "") : null;
  };
  const inline = (n: PMJson): string => {
    let out = "";
    // Neighbouring text with the same link (bold inside a link splits it) is one link.
    let link: string | null = null;
    let linkText = "";
    const close = () => {
      if (link !== null) out += linkText.trim() === link ? linkText : `${linkText} (${link})`;
      link = null;
      linkText = "";
    };
    for (const c of n.content ?? []) {
      const h = typeof c.text === "string" ? href(c) : null;
      if (h !== link) close();
      if (c.type === "hard_break") out += "\n";
      else if (typeof c.text === "string") {
        if (h !== null) {
          link = h;
          linkText += c.text;
        } else out += c.text;
      } else out += inline(c);
    }
    close();
    return out;
  };
  const block = (n: PMJson): string => {
    switch (n.type) {
      case "heading":
        return `${"#".repeat(Number(n.attrs?.level ?? 1))} ${inline(n)}`;
      case "bullet_list":
      case "ordered_list": {
        const start = Number(n.attrs?.order ?? 1);
        return (n.content ?? [])
          .map((item, i) => {
            const marker = n.type === "bullet_list" ? "- " : `${start + i}. `;
            const body = (item.content ?? []).map(block).join("\n");
            return marker + body.replace(/\n/g, "\n" + " ".repeat(marker.length));
          })
          .join("\n");
      }
      case "blockquote":
        return (n.content ?? []).map(block).join("\n").replace(/^/gm, "> ");
      case "horizontal_rule":
        return "---";
      case "page_break":
        return "\\pagebreak";
      case "image":
        return `![${String(n.attrs?.caption ?? "")}](cruncha-asset:${String(n.attrs?.asset ?? "")})`;
      case "image_row":
        return (n.content ?? []).map(block).join(" ");
      default:
        return inline(n);
    }
  };
  return block(json);
}

/** A stable string for comparing a block with the committed cell. */
export function signature(c: CellContent): string {
  return JSON.stringify([c.kind, c.order_key, c.source, c.attrs]);
}

/** Store cells (document order) as an editor document; an empty document gets one paragraph. */
/** Is `c` a block in the editor? The `meta` cell (document settings: report title block,
 *  options) is edited in dialogs, not shown in the document. */
export const isBlock = (c: Cell) => c.parent_id == null && c.kind !== "meta";

export function docFromCells(cells: Cell[]): Node {
  const blocks = cells.filter(isBlock).map(cellToNode);
  if (blocks.length === 0) blocks.push(schema.nodes.paragraph.create());
  return schema.nodes.doc.create(null, blocks);
}

/** A calc's description (`attrs.description`): shown beside it and in the variable browser. */
export function descriptionOf(cellAttrs: string): string {
  const a = parseAttrs(cellAttrs) as { description?: unknown } | null;
  return typeof a?.description === "string" ? a.description : "";
}

/** `cellAttrs` JSON with the description set (an empty one is removed). */
export function withDescription(cellAttrs: string, description: string): string {
  const a = parseAttrs(cellAttrs);
  const obj: Record<string, unknown> = a && typeof a === "object" && !Array.isArray(a) ? { ...(a as object) } : {};
  const d = description.trim();
  if (d) obj.description = d;
  else delete obj.description;
  return JSON.stringify(obj);
}

/** Whether the document shows the image `asset` anywhere (an image block or one in a row). */
export function showsAsset(doc: Node, asset: string): boolean {
  let found = false;
  doc.descendants((n) => {
    if (found) return false;
    if (n.type.name === "image" && n.attrs.asset === asset) found = true;
    return !found;
  });
  return found;
}
