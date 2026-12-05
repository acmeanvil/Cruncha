// SPDX-License-Identifier: GPL-3.0-or-later
// The settings' precision choices (ADR-0034): Automatic, decimal places, significant digits,
// each named by the engine's precision code and labelled with what it shows.
import { expect, test } from "vitest";
import { FORMAT_GROUPS, FORMATS, formatLabel } from "./numbers";

test("precision is Automatic, decimal places or significant digits", () => {
  expect(FORMAT_GROUPS.map((g) => g.label)).toEqual(["Automatic", "Decimal places", "Significant digits"]);
  expect(FORMATS.map((f) => f.value)).toEqual([
    "h15",
    ...Array.from({ length: 9 }, (_, n) => `f${n}`),
    ...Array.from({ length: 9 }, (_, n) => `r${n + 2}`),
  ]);
  expect(formatLabel("f3")).toBe("3 decimal places (1234.500)");
  // The engine's r4 shows 1234.5 as 1235 and 0.00325 as 0.003250 (engine.rs
  // `a_samples_table_follows_the_documents_number_setting`).
  expect(formatLabel("r4")).toBe("4 significant digits (1235, 0.003250)");
  expect(formatLabel("r2")).toBe("2 significant digits (1200, 0.0032)");
});
