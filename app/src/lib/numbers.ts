// SPDX-License-Identifier: GPL-3.0-or-later
// How results show numbers (ADR-0034): the separator styles and decimal places the settings
// offer, as the engine names them (Hurmet's decimal formats and precision codes).

/** App-wide (preferences) or a document's effective setting. */
export interface NumberFormat {
  /** Hurmet's separator style, e.g. "1,000,000." or "1.000.000,". */
  separators: string;
  /** Hurmet's precision code: "h15" (Automatic) or "fN" (N places, always shown). */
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

/** Automatic, or 0–8 places. */
export const FORMATS: { value: string; label: string }[] = [
  { value: "h15", label: "Automatic (up to 15 significant digits)" },
  ...Array.from({ length: 9 }, (_, n) => ({ value: `f${n}`, label: n === 0 ? "0 (whole numbers)" : `${n} (${(1234.5).toFixed(n)})` })),
];

export const separatorLabel = (v: string) => SEPARATORS.find((s) => s.value === v)?.label ?? v;
export const formatLabel = (v: string) => FORMATS.find((f) => f.value === v)?.label ?? v;

/** A document's setting over the app's. */
export function effectiveNumbers(app: NumberFormat | undefined, doc: DocumentNumbers | undefined): NumberFormat {
  const a = { ...DEFAULT_NUMBERS, ...app };
  return { separators: doc?.separators ?? a.separators, format: doc?.format ?? a.format };
}
