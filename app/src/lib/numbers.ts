// SPDX-License-Identifier: GPL-3.0-or-later
// How results show numbers (ADR-0034): the separator styles and decimal places the settings
// offer, as the engine names them (Hurmet's decimal formats and precision codes).

/** App-wide (preferences) or a document's effective setting. */
export interface NumberFormat {
  /** Hurmet's separator style, e.g. "1,000,000." or "1.000.000,". */
  separators: string;
  /** Hurmet's precision code: "h15" (Automatic), "fN" (N decimal places) or "rN" (N significant digits). */
  format: string;
}

/** A document's own setting: each field, or absent for the app's. */
export interface DocumentNumbers {
  separators?: string;
  format?: string;
}

export const DEFAULT_NUMBERS: NumberFormat = { separators: "1,000,000.", format: "h15" };

/** The separator styles, shown as the number they make. */
export const SEPARATORS: { value: string; label: string }[] = [
  { value: "1,000,000.", label: "1,234,567.89" },
  { value: "1.000.000,", label: "1.234.567,89" },
  { value: "1 000 000,", label: "1 234 567,89" },
  { value: "1 000 000.", label: "1 234 567.89" },
  { value: "1’000’000.", label: "1’234’567.89" },
  { value: "1,00,000.", label: "12,34,567.89" },
];

/** The precision choices, grouped: Automatic; a fixed number of decimal places (`fN`: 1234.500);
 *  or a number of significant digits (`rN`: 1235, 0.003250, kept to N digits with their
 *  trailing zeros, so a column of results lines up). */
export const FORMAT_GROUPS: { label: string; options: { value: string; label: string }[] }[] = [
  { label: "Automatic", options: [{ value: "h15", label: "Automatic (up to 15 significant digits)" }] },
  {
    label: "Decimal places",
    options: Array.from({ length: 9 }, (_, n) => ({
      value: `f${n}`,
      label: n === 0 ? "0 decimal places (1235)" : `${n} decimal place${n === 1 ? "" : "s"} (${(1234.5).toFixed(n)})`,
    })),
  },
  {
    label: "Significant digits",
    options: Array.from({ length: 9 }, (_, i) => {
      const n = i + 2;
      return { value: `r${n}`, label: `${n} significant digits (${sig(1234.5, n)}, ${sig(0.00325, n)})` };
    }),
  },
];

export const FORMATS: { value: string; label: string }[] = FORMAT_GROUPS.flatMap((g) => g.options);

/** `x` to `n` significant digits, as the engine's `rN` shows it (trailing zeros kept). */
function sig(x: number, n: number): string {
  const s = x.toPrecision(n);
  return s.includes("e") ? String(Number(s)) : s;
}

export const separatorLabel = (v: string) => SEPARATORS.find((s) => s.value === v)?.label ?? v;
export const formatLabel = (v: string) => FORMATS.find((f) => f.value === v)?.label ?? v;

/** A document's setting over the app's. */
export function effectiveNumbers(app: NumberFormat | undefined, doc: DocumentNumbers | undefined): NumberFormat {
  const a = { ...DEFAULT_NUMBERS, ...app };
  return { separators: doc?.separators ?? a.separators, format: doc?.format ?? a.format };
}
