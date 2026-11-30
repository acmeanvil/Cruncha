// SPDX-License-Identifier: GPL-3.0-or-later
// Diffs for the Proposals panel (ADR-0032 AGENT-5): what an agent's change does, marked, so a
// one-line edit in a forty-line cell is one marked line, not two near-identical blocks. Lines
// for code and calcs, words for prose. A longest common subsequence; cells are short.

export type DiffOp = "same" | "del" | "add";
export interface DiffPart {
  op: DiffOp;
  text: string;
}

/** The parts that turn `a` into `b`: kept, deleted and added tokens, in order (deletions
 *  before additions where both happen). */
export function diffTokens(a: string[], b: string[]): DiffPart[] {
  // Common prefix and suffix first: most edits touch a few lines.
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
    endA--;
    endB--;
  }
  const x = a.slice(start, endA);
  const y = b.slice(start, endB);
  // lcs[i][j]: the longest common subsequence of x[i..] and y[j..].
  const lcs: number[][] = Array.from({ length: x.length + 1 }, () => new Array<number>(y.length + 1).fill(0));
  for (let i = x.length - 1; i >= 0; i--)
    for (let j = y.length - 1; j >= 0; j--)
      lcs[i][j] = x[i] === y[j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1]);
  const mid: DiffPart[] = [];
  let i = 0;
  let j = 0;
  while (i < x.length || j < y.length) {
    if (i < x.length && j < y.length && x[i] === y[j]) {
      mid.push({ op: "same", text: x[i++] });
      j++;
    } else if (j >= y.length || (i < x.length && lcs[i + 1][j] >= lcs[i][j + 1])) mid.push({ op: "del", text: x[i++] });
    else mid.push({ op: "add", text: y[j++] });
  }
  return [
    ...a.slice(0, start).map((text) => ({ op: "same" as const, text })),
    ...mid,
    ...a.slice(endA).map((text) => ({ op: "same" as const, text })),
  ];
}

/** A line diff (code and calc cells). */
export function lineDiff(before: string, after: string): DiffPart[] {
  return diffTokens(before.split("\n"), after.split("\n"));
}

/** A word diff (prose): words and the spaces between them, neighbouring parts of one kind
 *  joined. */
export function wordDiff(before: string, after: string): DiffPart[] {
  const words = (s: string) => s.match(/\s+|[^\s]+/g) ?? [];
  const out: DiffPart[] = [];
  for (const p of diffTokens(words(before), words(after))) {
    const last = out[out.length - 1];
    if (last && last.op === p.op) last.text += p.text;
    else out.push({ ...p });
  }
  return out;
}
