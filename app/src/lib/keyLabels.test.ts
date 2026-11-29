// SPDX-License-Identifier: GPL-3.0-or-later
// Every shortcut label the UI shows goes through `keys()`, so Windows and Linux read Ctrl and
// Alt rather than Mac glyphs (ADR-0030 item 4; ADR-0032 PLAT-3).
import { expect, test } from "vitest";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { keys } from "./keys";

const SRC = join(__dirname, "..");
const GLYPH = /[⌘⌥⇧⌃]/;

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) return files(p);
    return /\.(ts|svelte)$/.test(name) && !/\.test\.ts$/.test(name) ? [p] : [];
  });
}

/** The text of a source file without its comments (lines kept, so line numbers hold). */
function withoutComments(text: string): string {
  const blank = (m: string) => m.replace(/[^\n]/g, " ");
  return text
    .replace(/<!--[\s\S]*?-->/g, blank)
    .replace(/\/\*[\s\S]*?\*\//g, blank)
    .replace(/(^|[^:"'`\\])\/\/[^\n]*/g, (m, pre: string) => pre + blank(m.slice(pre.length)));
}

test("PLAT-3: no Mac shortcut glyph is shown outside keys()", () => {
  const found: string[] = [];
  for (const f of files(SRC)) {
    if (f.endsWith(join("lib", "keys.ts"))) continue;
    withoutComments(readFileSync(f, "utf8"))
      .split("\n")
      .forEach((line, i) => {
        if (GLYPH.test(line) && !/keys\(|logAction\(/.test(line)) found.push(`${relative(SRC, f)}:${i + 1}: ${line.trim()}`);
      });
  }
  expect(found).toEqual([]);
});

test("a modifier alone is written out too", () => {
  expect(keys("Drag to set the printed width (⌥ to drag freely)", false)).toBe("Drag to set the printed width (Alt to drag freely)");
  expect(keys("undone with ⌘Z or Reset", false)).toBe("undone with Ctrl+Z or Reset");
});
