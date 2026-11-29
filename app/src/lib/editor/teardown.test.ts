// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
// An editor view a test made must not run after the test (ADR-0032 package 15 follow-up). CI's
// "ReferenceError: document is not defined" after every test passed came from views left live
// in codeView.test.ts: each `mount` replaced the page's children, and the earlier, still live
// views' DOM observers then flushed (reading `view.root`, i.e. `document`) after the file's
// jsdom had gone. This test removes `document` as tearing jsdom down does, after a test that
// made a view and focused it, and requires that nothing fails.
import { expect, test } from "vitest";
import { EditorState } from "prosemirror-state";
import { editorView } from "../../test/views";
import { schema } from "./schema";

const doc = () => schema.node("doc", null, [schema.node("paragraph", null, [schema.text("x")])]);

test("a view, focused, with its DOM changed underneath (a node view redrawing)", () => {
  const host = document.createElement("div");
  document.body.replaceChildren(host);
  const view = editorView(host, { state: EditorState.create({ doc: doc() }) });
  view.dom.appendChild(document.createElement("span"));
  view.focus();
});

test("nothing of it runs once jsdom is gone", async () => {
  // The next test's page replaces the last one's, as codeView.test.ts's `mount` does.
  document.body.replaceChildren(document.createElement("div"));
  const errors: string[] = [];
  const onError = (e: unknown) => errors.push(String(e));
  process.on("uncaughtException", onError);
  const g = globalThis as { document?: Document };
  const kept = g.document;
  delete g.document;
  try {
    await new Promise((r) => setTimeout(r, 100)); // ProseMirror's flushes wait 20 ms
  } finally {
    g.document = kept;
    process.off("uncaughtException", onError);
  }
  expect(errors).toEqual([]);
});
