// SPDX-License-Identifier: GPL-3.0-or-later
// Editor views made by a test are destroyed after it. A live view keeps ProseMirror's DOM
// observer, which schedules a 20 ms flush whenever it stops with mutations pending (after
// `view.focus()` once a node view has redrawn, for one); if that fires after the file's jsdom
// environment is torn down it reads `document` and fails the run ("ReferenceError: document is
// not defined", ADR-0032 package 15 follow-up). A destroyed view's flush returns at once.
import { afterEach } from "vitest";
import { EditorView, type DirectEditorProps } from "prosemirror-view";

const live = new Set<EditorView>();

/** `new EditorView(…)`, destroyed after the test. */
export function editorView(place: ConstructorParameters<typeof EditorView>[0], props: DirectEditorProps): EditorView {
  const view = new EditorView(place, props);
  live.add(view);
  return view;
}

afterEach(() => {
  for (const v of live) v.destroy();
  live.clear();
});
