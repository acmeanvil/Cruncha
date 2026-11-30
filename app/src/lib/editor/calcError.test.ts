// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// A calc that couldn't be prepared shows its source, the error and, for an implied product
// (ADR-0035), the calc written out with its operators on a line of its own.
import { expect, test } from "vitest";
import { renderMath } from "./calcView";

test("an implied product shows the error and the calc written out under it", () => {
  const el = document.createElement("div");
  renderMath(
    el,
    {
      tex: "",
      error: "Error. Cruncha has no implied multiplication: write w × L.",
      writtenOut: "M = w × L^2 / 8 = ?? kip·ft",
    },
    "M = w L^2 / 8 = ?? kip·ft",
  );
  expect(el.querySelector(".calc-source")?.textContent).toBe("M = w L^2 / 8 = ?? kip·ft");
  expect(el.querySelector(".calc-error")?.textContent).toBe("Error. Cruncha has no implied multiplication: write w × L.");
  expect(el.querySelector(".calc-written-out code")?.textContent).toBe("M = w × L^2 / 8 = ?? kip·ft");
});

test("another error has no written-out line", () => {
  const el = document.createElement("div");
  renderMath(el, { tex: "", error: "Error. Variable $q$ not found." }, "x = q = ?");
  expect(el.querySelector(".calc-written-out")).toBeNull();
});
