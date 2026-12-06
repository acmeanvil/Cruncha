// SPDX-License-Identifier: GPL-3.0-or-later
// Typed wrappers around the backend's Tauri commands (app/src-tauri/src/lib.rs).
import { invoke } from "@tauri-apps/api/core";
import { logWarn, textClass } from "./log";

/** A history-retention policy (ADR-0011). No limits set means "keep everything". */
export interface Retention {
  saves?: number | null;
  size_bytes?: number | null;
  activity_days?: number | null;
  floor: number;
}

export const KEEP_EVERYTHING: Retention = { floor: 100 };

import type { DocumentNumbers, NumberFormat } from "./numbers";

export interface Prefs {
  defaultRetention: Retention;
  /** Recently opened documents, most recent first (kept by the backend). */
  recent?: string[];
  /** Editor type sizes in CSS pixels (the backend fills in defaults). */
  textSizes?: TextSizes;
  /** The office's report style. */
  reportStyle?: ReportStyle;
  /** Agents: default, per-agent model and connection, provider accounts (keys are in the Keychain). */
  agents?: AgentSettings;
  /** Ids of documents trusted to run Python (kept by the backend), and where each was last opened. */
  trusted?: string[];
  trustedPaths?: Record<string, string>;
  /** Settings → Trusted documents (ADR-0042 §2): ▶ Run code also runs (and approves) new or
   *  changed code without asking. Off by default; insecure when on. This computer only. */
  runCodeRunsNewCode?: boolean;
  /** "Insert the figure" unticked in the Templates and Tables tabs (ADR-0049 §4). */
  leaveOutTemplateFigures?: boolean;
  /** The open tabs (paths, in order) and the active one, reopened at launch (kept by the backend). */
  openTabs?: string[];
  activeTab?: string | null;
  /** The user's template library folder (null: the default) and hidden built-in templates (kept by the backend). */
  libraryDir?: string | null;
  hiddenTemplates?: string[];
  /** Settings → Images (ADR-0031; the backend fills in defaults). */
  images?: ImagePrefs;
  /** Settings → New documents → Numbers (ADR-0034; the backend fills in defaults). */
  numbers?: NumberFormat;
}

/** Settings → Images: what a large import does, and the rendition cache (ADR-0031 §3, §4). */
export interface ImagePrefs {
  onLarge: "reduce" | "ask" | "keep";
  /** Large: a longest edge over this many pixels, or a file over this many MB. */
  largePx: number;
  largeMb: number;
  /** A reduced image's longest edge. */
  reduceToPx: number;
  cacheMb: number;
}

export const DEFAULT_IMAGE_PREFS: ImagePrefs = { onLarge: "reduce", largePx: 4000, largeMb: 8, reduceToPx: 2400, cacheMb: 500 };

/** An image stored in a document: what a new image block starts from. */
export interface ImageView {
  asset: string;
  mime: string;
  px: [number, number];
  orient: number;
  flip: boolean;
  reduced: [number, number] | null;
  origin: string;
  bytes: number;
}

/** A stored image's size and own orientation (the info strip, Reset edits). */
export interface ImageFacts {
  bytes: number;
  orient: number;
  flip: boolean;
  /** The file it was imported from, when this computer knows it (Reload from file). */
  source: string | null;
}

/** What Reload from file did: nothing (the file is as it was), or a new image to point at. */
export type ReloadOutcome = { state: "unchanged" } | { state: "reloaded"; image: ImageView };

/** The stored format "Reduce stored size…" writes. */
export type ReduceFormat = "png" | "jpeg";

/** What importing one image did: stored, waiting for "reduce?" (answer with `decideImages`),
 *  or refused with a reason. */
export type ImportOutcome =
  | { state: "stored"; image: ImageView }
  | { state: "ask"; token: string; name: string; px: [number, number]; bytes: number; reducedPx: [number, number]; reducedBytes: number }
  | { state: "failed"; name: string; reason: string };

/** How an image block is shown: its orientation and crop at a width in device pixels. */
export interface ImageViewParams {
  orient: number;
  flip: boolean;
  crop: [number, number, number, number] | null;
  /** Free rotation, degrees clockwise (ADR-0031 item 12). */
  angle?: number;
  /** Brightness and contrast, −1 to 1. */
  adjust?: { brightness: number; contrast: number } | null;
}

/** Rendition widths are rounded up to this, as the backend does, so a resize reuses them. */
export const IMAGE_WIDTH_STEP = 128;

/** The address of an image's rendition (the `cruncha-image` scheme, ADR-0031 §4). */
export function imageUrl(doc: string, asset: string, v: ImageViewParams, widthPx: number): string {
  const w = Math.max(IMAGE_WIDTH_STEP, Math.ceil(widthPx / IMAGE_WIDTH_STEP) * IMAGE_WIDTH_STEP);
  const q = [
    `o=${v.orient}`,
    `f=${v.flip ? 1 : 0}`,
    ...(v.angle ? [`a=${Math.round(v.angle * 100) / 100}`] : []),
    ...(v.crop ? [`c=${v.crop.join(",")}`] : []),
    ...(v.adjust && (v.adjust.brightness || v.adjust.contrast) ? [`adj=${v.adjust.brightness},${v.adjust.contrast}`] : []),
    `w=${w}`,
  ].join("&");
  const base = /Windows/.test(navigator.userAgent) ? "http://cruncha-image.localhost" : "cruncha-image://localhost";
  return `${base}/${encodeURIComponent(doc)}/${asset}?${q}`;
}

/** A template or snippet as the Templates tab lists it (ADR-0014 §5). */
export interface TemplateSummary {
  /** `builtin:<path>` or `user:<path>`. */
  key: string;
  library: "builtin" | "user";
  path: string;
  id: string;
  version: string;
  title: string;
  summary: string | null;
  category: string[];
  tags: string[];
  inputs: string[];
  outputs: string[];
  hidden: boolean;
  /** A table template (ADR-0027): the user picks a row to insert. */
  isTable: boolean;
  /** A set of constants (ADR-0043): the Constants tab lists its rows. */
  isConstants: boolean;
  /** The names its figure labels (ADR-0049); empty: none. */
  figureLabels: string[];
  /** Why the file doesn't read. */
  error: string | null;
}

/** What renaming a variable changes (ADR-0045 §3). */
export interface RenamePlan {
  old: string;
  new: string;
  /** The cells' sources with the name renamed, in the order given. */
  sources: string[];
  /** The cells (indices) whose source changes. */
  changed: number[];
  definitions: number;
  uses: number;
  /** Python and Rust cells that change: each waits for Run again. */
  codeCells: number;
  warnings: string[];
}

export interface TemplateCell {
  kind: string;
  source: string;
  attrs: Record<string, unknown>;
}

export interface TemplateDetail extends TemplateSummary {
  from: string | null;
  license: string | null;
  references: { work: string; edition: string | null; locator: string | null; url: string | null }[];
  tests: { name: string; source: string | null; passed: boolean; skipped: string | null; lines: string[] }[];
  problems: string[];
  cells: TemplateCell[];
  /** A table template's table; `cells` are then what follows a row's values. */
  table: TableView | null;
  /** The row `cells` insert, from `templateRow`; the constants' names, from `templateConstants`. */
  row: string | null;
  /** A set of constants (ADR-0043); `cells` are empty until `templateConstants` picks some. */
  constants: ConstantsView | null;
  /** Its figure (ADR-0049): the names it labels and where; the picture is `templateFigure`. */
  figure: FigureView | null;
  /** The editor's own: names the insert renamed so far (a suffix, a clash), old → new. */
  renames?: Record<string, string>;
}

/** A template's figure (ADR-0049 §3). */
export interface FigureView {
  /** The names it labels, each once. */
  labels: string[];
  /** Where each label is drawn, as fractions of the picture's width and height. */
  boxes: { label: string; x: number; y: number; w: number; h: number }[];
  /** Width over height. */
  aspect: number;
  /** The image block an insert puts before the cells. */
  cell: TemplateCell;
  /** The asset it shows (a table's figure goes in once per document). */
  asset: string;
}

/** A published set of constants (ADR-0043). */
export interface ConstantsView {
  /** "CODATA 2022". */
  edition: string;
  /** A newer edition is in the library. */
  superseded: boolean;
  notes: string[];
  rows: ConstantView[];
}

/** A materials library as the Materials tab lists it (ADR-0051). */
export interface MaterialLibraryView {
  /** `builtin`, or `user:<file name>`. */
  key: string;
  title: string;
  version: string;
  notes: string;
  /** In the app's data folder: built on or added to this computer. */
  onThisComputer: boolean;
  materials: MaterialSummary[];
  error: string | null;
}

export interface MaterialSummary {
  id: string;
  name: string;
  type: string;
  group: string;
  specification: string;
  properties: number;
  curves: number;
}

/** A material's page: what it can insert, each with its pick key. */
export interface MaterialView {
  library: string;
  libraryTitle: string;
  id: string;
  name: string;
  type: string;
  group: string;
  specification: string;
  notes: string;
  items: MaterialItem[];
}

export interface MaterialItem {
  /** What `materialInsert` takes: `p3`, `c0`, `f1`, `t2`. */
  pick: string;
  /** `model`: a stress–strain model (ADR-0053), its preview the true curve (strain, MPa). */
  kind: "property" | "curve" | "fit" | "fact" | "model";
  /** The calc name it inserts as (a curve's or fit's function), or a fact's label. */
  name: string;
  title: string;
  value: string;
  basis: string;
  source: string;
  reference: string;
  points: [number, number][];
  log: boolean;
  xUnit: string;
  yUnit: string;
}

export interface ConstantView {
  /** As the source names it: what `templateConstants` takes. */
  name: string;
  /** The name with its abbreviations written out. */
  title: string;
  var: string;
  value: string;
  /** `exact`, `exact, shown to 10 digits` or `standard uncertainty …`. */
  certainty: string;
  unit: string;
  common: boolean;
  /** The calc it inserts as. */
  calc: string;
}

/** A standard's size table (ADR-0027). */
export interface TableView {
  /** The length unit it prints, `in` or `mm`. */
  unit: string;
  rowLabel: string;
  /** "Hex cap screw". */
  part: string;
  /** Standard, table and page. */
  source: string;
  notes: string[];
  columns: { symbol: string; heading: string; description: string; unit: string | null; var: string; text: boolean }[];
  /** Each row: the designation, then a value per column (`""`: none given). */
  rows: string[][];
  rowNotes: Record<string, string>;
}

export interface SnippetDetails {
  title: string;
  summary: string | null;
  category: string[];
  tags: string[];
}

export interface LibraryInfo {
  dir: string;
  defaultDir: string;
  custom: boolean;
  builtinDir: string;
}

export interface KnownModel {
  value: string;
  name: string;
  group: string | null;
}

export interface AgentPref {
  model: string | null;
  connection: string | null;
  knownModels: KnownModel[];
}

/** A provider account. Its key is in the Keychain, never in the app's files or here. */
export interface Connection {
  id: string;
  provider: string;
  name: string;
  baseUrl: string;
}

export interface AgentSettings {
  defaultAgent: string | null;
  agents: Record<string, AgentPref>;
  connections: Connection[];
  /** Let adapter agents act outside the document (files, commands, the web) when the user
   *  allows each action; off, such requests are refused (ADR-0039). */
  allowOutside?: boolean;
}

export const NO_AGENT_SETTINGS: AgentSettings = { defaultAgent: null, agents: {}, connections: [], allowOutside: false };
export const NO_AGENT_PREF: AgentPref = { model: null, connection: null, knownModels: [] };

export interface ProviderView {
  id: string;
  label: string;
  /** The API key's environment variable; empty when no key is needed (local servers). */
  keyVar: string;
}

export type KeySource = "environment" | "keychain" | "missing" | "notneeded";

export interface PythonEnv {
  available: boolean;
  interpreter: string | null;
  label: string;
  base: string;
}

/** A document's own settings, kept in its meta cell (versioned). */
export interface DocumentSettings {
  report: ReportSettings;
  /** This document's type sizes; null: the app's. */
  textSizes: TextSizes | null;
  /** How this document shows numbers (ADR-0034); an absent field is the app's. */
  numbers: DocumentNumbers;
}

/** The office's look for reports (Preferences; the same for every document here). */
export interface ReportStyle {
  company: string;
  /** A PNG, JPEG or SVG file for the page header. */
  logoPath: string | null;
  /** `#RRGGBB` */
  accent: string;
  paper: "us-letter" | "a4";
}

export const DEFAULT_REPORT_STYLE: ReportStyle = { company: "", logoPath: null, accent: "#1f4e79", paper: "us-letter" };

/** The cover page's title block (kept in the document, with history). */
export interface TitleBlock {
  title: string;
  subject: string;
  project: string;
  projectNumber: string;
  client: string;
  preparedBy: string;
  checkedBy: string;
  approvedBy: string;
}

export interface ReportOptions {
  showCode: boolean;
  checkSummary: boolean;
  tableOfContents: boolean;
  /** Resolution of printed images that don't set their own (ADR-0031 §5). */
  imageDpi: number;
}

export interface ReportSettings {
  title: TitleBlock;
  options: ReportOptions;
}

/** An agent the panel can start (ACP; Claude Code, Codex, …). */
export interface AgentDef {
  id: string;
  name: string;
  command: string;
  args: string[];
  note: string;
  /** What it can reach (ADR-0039): only the document's tools, or this computer too. */
  reach: "document" | "computer" | "";
  /** Said before it starts: in the picker and in Settings → Agents. */
  warning: string;
}

export type ToolOutput =
  | { Text: string }
  | { Diff: { path: string; old_text: string | null; new_text: string } }
  | { Terminal: string };

export type AgentEntry =
  | { type: "user"; text: string }
  | { type: "agent"; text: string }
  | { type: "thought"; text: string }
  | { type: "tool"; id: string; title: string; kind: string; status: "pending" | "running" | "done" | "failed"; output: ToolOutput[] }
  | { type: "notice"; text: string; error: boolean };

export interface PermissionView {
  id: number;
  toolCallId: string;
  title: string;
  options: { id: string; label: string; kind: "allowOnce" | "allowAlways" | "rejectOnce" | "rejectAlways" }[];
}

export interface ConfigOption {
  id: string;
  name: string;
  category: "Model" | "Mode" | "Other";
  current: string;
  choices: { value: string; name: string; description: string | null; group: string | null }[];
}

export interface PanelView {
  agentId: string | null;
  /** The document the conversation belongs to: the tab it started in (ADR-0024). */
  docId?: string | null;
  agentName: string | null;
  agentVersion: string | null;
  /** An agent process is running (starting, ready or busy). */
  running: boolean;
  ready: boolean;
  busy: boolean;
  entries: AgentEntry[];
  plan: { content: string; status: "Pending" | "Active" | "Done" }[];
  permissions: PermissionView[];
  options: ConfigOption[];
  used: number;
  size: number;
  totals: { model: string | null; input_tokens: number; output_tokens: number; cache_read_tokens: number; requests: number } | null;
  conversationId: string | null;
  /** Other open documents the agent asked to act on, waiting for the user (ADR-0039). */
  docRequests?: { id: string; name: string }[];
  /** Bumped by every view and patch the backend hands out (ADR-0032 PERF-2; panelPatch.ts). */
  seq: number;
}

export interface ConversationSummary {
  id: string;
  agent: string;
  startedMs: number;
  updatedMs: number;
  title: string;
  turns: number;
  version: number;
}

/** The MCP server agents on this computer connect to (while allowed). */
export interface AgentServerView {
  url: string;
  token: string;
  /** `claude mcp add …` */
  claudeCommand: string;
  /** An `mcpServers` JSON block for other agents. */
  configJson: string;
}

export interface ExportView {
  path: string;
  pages: number;
  bytes: number;
  ms: number;
  /** Failing checks, errors and cells not calculated. */
  problems: number;
  /** Python was still running when the wait ran out. */
  timedOut: boolean;
  /** Figures printed as FIGURE NOT RENDERED. */
  figuresMissing: number;
  /** Image blocks printed as IMAGE MISSING. */
  imagesMissing: number;
  /** Calcs printed as plain text (the report couldn't typeset their math). */
  mathAsText: number;
  /** Typesetting warnings, e.g. characters no font of the report has (printed as boxes). */
  warnings: string[];
  /** The report has Chinese, Japanese or Korean text and its font isn't downloaded (ADR-0041). */
  fontNeeded: FontNeed | null;
}

/** A font a report needs and this computer doesn't have (ADR-0041). */
export interface FontNeed {
  name: string;
  scripts: string;
  bytes: number;
}

/** The report fonts that are downloaded on first need (Settings → Reports). */
export interface FontStatus {
  name: string;
  installed: boolean;
  bytes: number;
}

/** The characters a report's warnings say no font has, e.g. `'钢' (U+94A2)` → "钢". */
export function missingCharacters(warnings: string[]): string[] {
  const out: string[] = [];
  for (const w of warnings) {
    if (!w.startsWith("no font in the report has")) continue;
    for (const m of w.matchAll(/'((?:[^'\\]|\\.)+)' \(U\+[0-9A-F]+\)/g)) out.push(m[1]);
  }
  return out;
}

/** Megabytes, for a download size. */
export const megabytes = (bytes: number) => `${Math.round(bytes / 1e6)} MB`;

/** Editor type sizes in CSS pixels. Headings scale with `text` (H1 2×, H2 1.5×, …). */
export interface TextSizes {
  text: number;
  calc: number;
  code: number;
}

export const DEFAULT_TEXT_SIZES: TextSizes = { text: 15, calc: 15, code: 13 };

export interface RefView {
  name: string;
  version: number;
  message: string;
  actor: string;
  createdAtMs: number;
  pinned: boolean;
}

export interface DocInfo {
  path: string;
  name: string;
  id: string;
  version: number;
  earliestVersion: number;
  historyBytes: number;
  /** Of historyBytes, the images (ADR-0031), each stored once. */
  assetsBytes: number;
  /** Stored code-cell results, counted apart from history. */
  resultsBytes: number;
  retention: Retention | null;
  effectiveRetention: Retention;
  refs: RefView[];
}

export type CommitKind = "create" | "edit" | "restore" | "maintenance";

export interface VersionView {
  version: number;
  timestampMs: number;
  kind: CommitKind;
  actor: string;
  message: string;
  restoredFrom: number | null;
  prunedBefore: number | null;
}

export type Provenance =
  | { state: "human" }
  | { state: "ai_proposed"; session: string }
  | { state: "ai_accepted"; session: string; by: string }
  | { state: "imported"; source: string };

export interface Cell {
  id: string;
  kind: string;
  order_key: string;
  parent_id: string | null;
  source: string;
  attrs: unknown;
  defines: string[];
  reads: string[];
  provenance: Provenance;
  modified_by: string;
  modified_at_us: number;
}

/** Which state of the document is on screen. */
export type Selection =
  | { kind: "latest" }
  | { kind: "version"; version: number }
  | { kind: "ref"; name: string };

export interface Preview {
  earliestVersion: number;
  cutoff: number | null;
  cutoffTimestampMs: number | null;
  bytesFreed: number;
  refsToPin: string[];
  waitsForEdit: boolean;
}

/** What archiving the snapshot groups before `cutoff` would do (ADR-0023). */
export interface ArchivePreview {
  fromVersion: number;
  cutoff: number;
  saves: number;
  bytesFreed: number;
  /** Snapshots archived (kept and restorable), oldest first. */
  snapshots: string[];
}

/** One row of the save log: a save that archiving or trimming removed. */
export interface ArchivedSave {
  version: number;
  atMs: number;
  actor: string;
  message: string;
  kind: "create" | "edit" | "restore" | "proposal";
  snapshot: string | null;
  cells: string[];
}

export interface PruneResult {
  prunedBefore: number;
  pinned: string[];
  dataFilesDeleted: number;
  logFilesDeleted: number;
}

/** What a calc cell shows (app/src-tauri/src/engine.rs). */
export interface CellResult {
  /** The display line (echo and result) as TeX; empty if it never got to evaluation. */
  tex: string;
  error: string | null;
  /** The plain-text result line. */
  text?: string;
  /** Names the cell defines. */
  defines?: string[];
  /** Names the cell reads. */
  reads?: string[];
  /** The value of each name it defined, as evaluated. */
  values?: ValueView[];
  /** Lints: the cell runs, but something deserves a look. */
  warnings?: string[];
  /** Waiting for a Python cell upstream. */
  pending?: boolean;
  /** Python cells: run state and output. */
  python?: PyView | null;
  /** `@test` calcs that evaluated: whether the check holds. */
  check?: boolean | null;
  /** A calc with an implied product (ADR-0035): the calc written out with its operators. */
  writtenOut?: string;
  /** A `plot` calc's chart (ADR-0050), in its display units. */
  chart?: Chart;
}

/** A chart read at one x (ADR-0050 §4): each series' value there from the engine, with its
 *  slope and secant (in `slopeUnit`) and the plot's variable (in `varUnit`). */
export interface ChartProbe {
  x: number;
  series: { y: number | null; slope: number | null; secant: number | null; t: number | null }[];
  slopeUnit: string;
  varUnit: string;
}

/** A chart from a calc (ADR-0050): cruncha-chart's `Chart`. */
export interface Chart {
  x: ChartAxis;
  y: ChartAxis;
  series: ChartSeries[];
  fromZero: boolean;
  yRange: [number, number] | null;
  /** The plot's own variable (`x`, `σ`). */
  var: string;
}

export interface ChartAxis {
  label: string;
  unit: string;
  log: boolean;
}

export interface ChartSeries {
  label: string;
  /** In the axes' units; two points with one x are a jump. */
  points: [number, number][];
  markers: boolean;
  /** Its y as the calc wrote it, and a curve's x: for a probe kept as a calc. */
  source: string;
  xSource: string;
}

export type PyState =
  | "no_python" | "no_rust" | "past" | "untrusted" | "edited" | "blocked"
  | "queued" | "starting" | "running" | "done" | "error" | "interrupted";

export interface PyError {
  type: string;
  message: string;
  line: number | null;
  traceback: string;
}

export type OutputView =
  | { kind: "image"; src: string; width: number; height: number }
  | { kind: "table"; columns: string[]; rows: (string | null)[][]; totalRows: number }
  | { kind: "text"; text: string }
  /** An interactive figure (ADR-0017): a JSON spec, drawn in a sandboxed frame. */
  | { kind: "figure"; mime: string; spec: string; summary: string; ranges: unknown; staticSrc: string | null };

/** A figure a report needs drawn before export (ADR-0017 §4). */
export interface FigureJob {
  key: string;
  mime: string;
  spec: string;
  font: string;
}

export interface PyView {
  state: PyState;
  note: string | null;
  ms: number | null;
  stdout: string;
  stderr: string;
  outputs: OutputView[];
  error: PyError | null;
  /** Read from the document's stored results (ADR-0018), not run this session. */
  stored: StoredFrom | null;
}

export interface StoredFrom {
  /** `user:<name>@<host>`. */
  by: string;
  atUs: number;
  env: string;
  /** Computed on another computer: not reproduced here. */
  elsewhere: boolean;
  /** Computed with another Python environment (ADR-0019): shown because the cell can't run here. */
  otherEnv: boolean;
}

export interface PythonStatus {
  available: boolean;
  interpreter: string | null;
  trusted: boolean;
  /** Code cells whose code this computer hadn't approved for the document when it was
   *  opened, restored or took a proposal (ADR-0038): they wait for Run. */
  unvetted: string[];
  /** Python and Rust cells run in a sandbox here (macOS, Windows, Linux with Landlock). Where
   *  the system can't provide one, they don't run, and `sandboxError` says why (ADR-0040). */
  sandboxed: boolean;
  sandboxError: string | null;
  hasPython: boolean;
  /** Rust is set up (ADR-0006); the document has Rust cells. */
  rustAvailable: boolean;
  hasRust: boolean;
}

/** `python-setup` events. */
export type SetupProgress =
  | { step: "installingUv" } | { step: "installingPython" } | { step: "installingPackages" }
  | { step: "done"; python: string };

/** `results` events: fresh results of the latest version, computed in the background. */
export interface ResultsEvent {
  docId: string;
  version: number;
  results: Record<string, CellResult>;
}

/** One variable's value (engine.rs `ValueView`). */
export interface ValueView {
  name: string;
  /** The value as TeX, as a later calc's echo shows it. */
  tex: string;
  /** "number", "matrix", "dataframe", "text", …, or "python" (calcs can't use it) */
  kind: string;
  /** Values from Python: what the object is. */
  summary?: string | null;
  /** Vectors, matrices, frames: their size ("3 × 4 matrix"), shown while collapsed. */
  shape?: string | null;
  /** The same: columns and the first and last rows, for the inspector. */
  preview?: Preview | null;
}

/** The calc language's functions, operators and constants (cruncha-eval reference/functions.json). */
export interface FunctionReference {
  categories: string[];
  entries: FunctionEntry[];
}

export interface FunctionEntry {
  name: string;
  category: string;
  signature: string;
  summary: string;
  /** Lines evaluated in turn; the last one's result is `result` (checked by a test). */
  example?: string[];
  result?: string;
  /** Works, but not as the name suggests. */
  caution?: string;
  /** false: parsed but not evaluated yet (`note` says what to use). */
  available?: boolean;
  note?: string;
  /** What Insert types (default: `name()` with the cursor inside). */
  insert?: string;
}

/** A name of the backslash completion and the Symbols palette (ADR-0052, `symbol_table`). */
export interface SymbolEntry {
  /** After the backslash: `alpha`, `^2`, `degC`. */
  name: string;
  /** What Tab puts in its place. */
  text: string;
  /** The palette's heading. */
  group: string;
  /** Calcs read it; otherwise it is for text (prose, descriptions, captions). */
  calc: boolean;
  note: string;
}

/** The units a calc can use (cruncha_units::catalog, `unit_catalog`). */
export interface UnitCatalog {
  /** In the order the palette groups by; `si` is the unit sizes are shown in. */
  quantities: { name: string; si: string }[];
  /** SI and binary prefixes, largest first; `symbol` is empty when only the word works. */
  prefixes: { symbol: string; word: string; factor: number }[];
  units: CatalogUnit[];
}

export interface CatalogUnit {
  name: string;
  aliases: string[];
  quantity: string;
  /** One of this unit in its quantity's SI unit. */
  siFactor: number;
  /** Non-zero for an offset scale (°C, °F, psig). */
  gauge: number;
  /** SI prefixes as symbols (kN) or words (kilonewton), or none. */
  prefixes: "symbol" | "word" | null;
  /** Needs exchange rates, which Cruncha doesn't have yet. */
  currency: string | null;
}

/** The start and end of a vector, matrix or data frame (engine.rs `Preview`). */
export interface Preview {
  rows: number;
  columns: { name: string; unit: string | null; dtype: "number" | "text"; missing: number }[];
  /** How many of `columns` the rows show (the first ones). */
  shownColumns: number;
  head: string[][];
  /** The last rows, when `head` doesn't reach them. */
  tail: string[][];
  rowNames: boolean;
}

export type Change = { op: "upsert"; cell: Cell } | { op: "delete"; id: string };

/** What "Make multiplication and function calls explicit" did (ADR-0035 §8, ADR-0042). */
export interface ExplicitView {
  /** Calcs rewritten, all in one commit. */
  changed: number;
  /** Calcs left with their error (`2h`, `12 500`), and why. */
  left: { id: string; note: string }[];
  commit: CommitView | null;
}

export interface CommitView {
  info: DocInfo;
  results: Record<string, CellResult>;
  /** What the user should know about the save (an image saved without its file, ADR-0032 UI-11). */
  notes?: string[];
}

/** A state of the document for `results`: the latest, a version, or a named version. */
export interface At {
  version?: number | null;
  ref?: string | null;
}

export type ProposalStatus = "open" | "accepted" | "rejected" | "withdrawn";

/** One change of an agent's proposal (ADR-0016). Sources are the cells' own (prose: ProseMirror JSON). */
export interface ProposalChange {
  op: "insert" | "modify" | "delete";
  id: string;
  kind: string;
  /** Inserts: the cell it goes after. */
  after: string | null;
  /** The cell's latest source (modify, delete). */
  before: string | null;
  /** The proposed source (insert, modify). */
  source: string | null;
  descriptionBefore: string | null;
  description: string | null;
  /** The cell changed since the agent read it. */
  stale: boolean;
}

/** A result the proposal would change: now and if accepted. */
export interface ProposalEffect {
  id: string;
  kind: string;
  before: CellResult | null;
  after: CellResult | null;
}

export interface ProposalView {
  id: string;
  status: ProposalStatus;
  proposedBy: string;
  message: string;
  baseVersion: number;
  createdAtMs: number;
  decidedBy: string | null;
  decidedAtMs: number | null;
  decisionNote: string | null;
  acceptedVersion: number | null;
  stale: boolean;
  changes: ProposalChange[];
  effects: ProposalEffect[];
}

/** The active tab's document (ADR-0024): document commands act on it unless they name one.
 *  Calls that must reach a particular document (the editor's saves and runs) pass `doc`. */
let activeDoc: string | null = null;
export function setActiveDocument(id: string | null) {
  activeDoc = id;
}
const DOC_COMMANDS = new Set([
  "commit", "results", "snapshot", "restore", "preview_calc", "close_document", "document_info", "cells",
  "cells_at_ref", "history", "document_settings", "set_document_settings", "set_document_retention",
  "archive_preview", "archive_history", "archived_saves", "retention_preview", "python_status", "setup_python",
  "setup_rust", "trust_document", "run_python", "stop_python", "restart_python", "report_settings",
  "set_report_settings", "export_report", "figures_to_render", "proposals", "accept_proposal", "reject_proposal",
  "prune_now", "clear_results", "paste_clashes", "rename_cells", "import_image_files", "image_info",
  "template_save", "template_update_cells", "template_store_assets", "template_figure_cell", "chart_probe",
]);
function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return invoke<T>(cmd, DOC_COMMANDS.has(cmd) && !("doc" in args) ? { doc: activeDoc, ...args } : args).catch(
    (e: unknown) => {
      // A rejected command goes in the debug log (ADR-0029), by name and the class of its message (ADR-0032 AGENT-2: messages quote the document).
      if (!cmd.startsWith("log_")) logWarn("ui.cmd", `command ${cmd} failed (${textClass(e)})`);
      throw e;
    },
  );
}

/** A record in the debug log (ADR-0029). */
export interface LogRecord {
  seq: number;
  /** Local time to the millisecond, `2026-11-26T10:07:03.406`. */
  at: string;
  level: "error" | "warn" | "info" | "debug";
  category: string;
  message: string;
}

/** An open document, as the tab bar shows it. */
export interface OpenDocView {
  id: string;
  name: string;
  path: string;
  version: number;
  active: boolean;
}

export const api = {
  /** Import image files (the file dialog, a drop); `decision` answers "reduce?" for every large one. */
  importImageFiles: (paths: string[], decision?: boolean, doc?: string) =>
    call<ImportOutcome[]>("import_image_files", { paths, decision: decision ?? null, ...(doc ? { doc } : {}) }),
  /** Import a pasted image: the bytes go as the request body, not base64. */
  importImageBytes: (bytes: Uint8Array, name: string, decision?: boolean, doc?: string) => {
    const headers: Record<string, string> = { "x-cruncha-name": encodeURIComponent(name) };
    const d = doc ?? activeDoc;
    if (d) headers["x-cruncha-doc"] = d;
    if (decision !== undefined) headers["x-cruncha-decision"] = decision ? "reduce" : "keep";
    return invoke<ImportOutcome[]>("import_image_bytes", bytes, { headers }).catch((e: unknown) => {
      logWarn("ui.cmd", `command import_image_bytes failed (${textClass(e)})`);
      throw e;
    });
  },
  /** An image's stored size and own orientation (the info strip, Reset edits). */
  imageInfo: (asset: string, doc?: string) => call<ImageFacts>("image_info", { asset, ...(doc ? { doc } : {}) }),
  /** Reduce stored size…: what the image as shown would store at most `maxEdge` px in `format`
   *  (`apply` false: a preview, no asset), or stores it (`apply` true). */
  reduceImage: (doc: string, a: ImageViewParams & { asset: string }, maxEdge: number, format: ReduceFormat, quality: number, apply: boolean) =>
    call<ImageView>("reduce_image", {
      doc, asset: a.asset, orient: a.orient, flip: a.flip, crop: a.crop, maxEdge, format, quality, apply,
      angle: a.angle ?? 0, adjust: a.adjust ? [a.adjust.brightness, a.adjust.contrast] : null,
    }),
  /** The image as shown (turned, mirrored, cropped, at most `width` px wide) onto the system clipboard. */
  copyImage: (doc: string, asset: string, orient: number, flip: boolean, crop: [number, number, number, number] | null, width: number, overlay = "[]", extra: Pick<ImageViewParams, "angle" | "adjust"> = {}) =>
    call<void>("copy_image", {
      doc, asset, orient, flip, crop, width, overlay,
      angle: extra.angle ?? 0, adjust: extra.adjust ? [extra.adjust.brightness, extra.adjust.contrast] : null,
    }),
  /** Reload from file (ADR-0031 §8): re-import the file `asset` came from. */
  reloadImage: (asset: string, doc?: string) => call<ReloadOutcome>("reload_image", { asset, ...(doc ? { doc } : {}) }),
  decideImages: (tokens: string[], reduce: boolean) => call<ImportOutcome[]>("decide_images", { tokens, reduce }),
  imageCacheBytes: () => call<number>("image_cache_bytes"),
  clearImageCache: () => call<number>("clear_image_cache"),
  openDocument: (path: string) => call<DocInfo>("open_document", { path }),
  createDocument: (path: string) => call<DocInfo>("create_document", { path }),
  /** The editor's save: `to` is the document and version the edits were made in (ADR-0032
   *  UI-1), never the active tab; the backend refuses one its document didn't have. */
  commit: (changes: Change[], message: string, to: { doc: string; version: number }) =>
    call<CommitView>("commit", { changes, message, doc: to.doc, base: to.version }),
  results: (at: At) => call<Record<string, CellResult>>("results", { at }),
  previewCalc: (source: string, doc?: string) => call<CellResult>("preview_calc", { source, ...(doc ? { doc } : {}) }),
  /** Name the latest version as a known-good snapshot. */
  snapshot: (name: string, note: string) => call<DocInfo>("snapshot", { name, note }),
  /** Make a version or snapshot the latest again (a new version). */
  restore: (at: At) => call<CommitView>("restore", { at }),
  pythonStatus: () => call<PythonStatus | null>("python_status"),
  /** The page received a quit request: sent at once, so the backend doesn't quit on its own
   *  (it does when a request isn't acknowledged within a few seconds: a hung page). */
  quitAck: () => call<void>("quit_ack"),
  /** Set up the Python environment (progress as `python-setup` events). */
  setupPython: () => call<Record<string, CellResult>>("setup_python"),
  /** Set up Rust for Rust cells (progress as `rust-setup` events). */
  setupRust: () => call<Record<string, CellResult>>("setup_rust"),
  functionReference: () => call<FunctionReference>("function_reference"),
  unitCatalog: () => call<UnitCatalog>("unit_catalog"),
  symbolTable: () => call<SymbolEntry[]>("symbol_table"),
  /** Let the document run its code as it is now: `remember` ("Always trust this document")
   *  or only this session ("Run this time"; ADR-0038). */
  trustDocument: (remember: boolean) => call<Record<string, CellResult>>("trust_document", { remember }),
  /** Run these Python cells (all if omitted), even if nothing changed. */
  runPython: (ids?: string[], doc?: string) =>
    call<Record<string, CellResult>>("run_python", { ids: ids ?? null, ...(doc ? { doc } : {}) }),
  stopPython: (doc?: string) => call<void>("stop_python", doc ? { doc } : {}),
  restartPython: () => call<Record<string, CellResult>>("restart_python"),
  createSampleDocument: (path: string) => call<DocInfo>("create_sample_document", { path }),
  closeDocument: (doc?: string) => call<PruneResult | null>("close_document", doc ? { doc } : {}),
  /** Names pasted cells define that the document already defines, with a free name for each. */
  pasteClashes: (cells: { kind: string; source: string }[], doc?: string) =>
    call<{ name: string; cells: number[]; suggestion: string; others: string[] }[]>("paste_clashes", { cells, ...(doc ? { doc } : {}) }),
  /** The cells' sources with names renamed (old → new), each checked; refused if unsafe. */
  /** Where a regular expression matches in each of `texts` (UTF-16 offsets), and what each
   *  match becomes when a replacement is given (`$1`, `$0`). Rejects, in one line, when the
   *  pattern doesn't read. Matched in the backend: linear time, so no pattern hangs the page. */
  findRegex: (pattern: string, matchCase: boolean, wholeWord: boolean, texts: string[], replacement: string | null) =>
    call<{ matches: { start: number; end: number; replacement: string | null }[][]; truncated: boolean }>("find_regex", {
      pattern, matchCase, wholeWord, texts, replacement,
    }),
  /** What renaming a variable changes in these calc and code cells, checked as an insert's
   *  renames are; rejects with the reason when it can't be done (ADR-0045 §3). */
  renameVariable: (cells: { kind: string; source: string }[], old: string, to: string, doc?: string) =>
    call<RenamePlan>("rename_variable", { cells, old, new: to, doc }),
  renameCells: (cells: { kind: string; source: string }[], names: Record<string, string>, doc?: string) =>
    call<string[]>("rename_cells", { cells, names, ...(doc ? { doc } : {}) }),
  /** The renames (old → new) that add `suffix` to every name the cells define: `S_y` → `S_(y,bolt1)`. */
  suffixNames: (cells: { kind: string; source: string }[], suffix: string, doc?: string) =>
    call<Record<string, string>>("suffix_names", { cells, suffix, ...(doc ? { doc } : {}) }),
  /** The open documents, in tab order. */
  openDocuments: () => call<OpenDocView[]>("open_documents"),
  /** Switch to a tab. */
  activateDocument: (doc: string) => call<DocInfo>("activate_document", { doc }),
  documentInfo: () => call<DocInfo | null>("document_info"),
  cells: (version: number | null) => call<Cell[]>("cells", { version }),
  cellsAtRef: (name: string) => call<Cell[]>("cells_at_ref", { name }),
  history: () => call<VersionView[]>("history"),
  getPrefs: () => call<Prefs>("get_prefs"),
  setPrefs: (prefs: Prefs) => call<void>("set_prefs", { prefs }),
  reportSettings: () => call<ReportSettings>("report_settings"),
  setReportSettings: (settings: ReportSettings) => call<CommitView>("set_report_settings", { settings }),
  /** The latest version, or (with `at`) a past version or snapshot from its stored results. */
  exportReport: (path: string, at?: At) => call<ExportView>("export_report", { path, at: at ?? null }),
  /** The report fonts that download on first need (ADR-0041). */
  reportFontsStatus: () => call<FontStatus>("report_fonts_status"),
  /** Download them (progress as `report-fonts` events, `[done, total]` bytes). */
  downloadReportFonts: () => call<FontStatus>("download_report_fonts"),
  openPath: (path: string) => call<void>("open_path", { path }),
  /** Open an http, https or mailto link in the system's browser or mail app. */
  openUrl: (url: string) => call<void>("open_url", { url }),
  /** Markdown as cells (cruncha-prose): prose blocks as ProseMirror JSON, fenced calc lines
   *  and python/rust/tex blocks as their cells. */
  markdownCells: (markdown: string) =>
    call<{ kind: string; source: string; attrs: Record<string, unknown> }[]>("markdown_cells", { markdown }),
  templates: () => call<TemplateSummary[]>("templates"),
  template: (key: string) => call<TemplateDetail>("template", { key }),
  /** A table template with the cells `row` inserts: its values of `columns` (all when omitted). */
  /** A template's figure as a PNG data URL: the theme's colours, `highlight` marked. */
  templateFigure: (key: string, dark: boolean, highlight: string | null, scale: number) =>
    call<string>("template_figure", { key, dark, highlight, scale }),
  /** The figure relabelled with an insert's renames, stored in the document: its block. */
  templateFigureCell: (key: string, renames: Record<string, string>, doc?: string) =>
    call<{ cell: TemplateCell; asset: string }>("template_figure_cell", { key, renames, ...(doc ? { doc } : {}) }),
  /** A chart read at `x` by the engine (ADR-0050 §4). */
  chartProbe: (source: string, x: number, doc?: string) => call<ChartProbe>("chart_probe", { source, x, ...(doc ? { doc } : {}) }),
  templateRow: (key: string, row: string, columns?: string[]) => call<TemplateDetail>("template_row", { key, row, columns }),
  /** A set of constants with the cells the named constants insert (ADR-0043). */
  templateConstants: (key: string, names: string[]) => call<TemplateDetail>("template_constants", { key, names }),
  /** Materials libraries (ADR-0051). */
  materialsList: () => call<MaterialLibraryView[]>("materials_list"),
  material: (library: string, id: string) => call<MaterialView>("material", { library, id }),
  /** The cells the picks insert, or the whole record when `picks` is null, as a template's. */
  materialInsert: (library: string, id: string, picks: string[] | null) => call<TemplateDetail>("material_insert", { library, id, picks }),
  addMaterialsLibrary: (path: string) => call<string>("add_materials_library", { path }),
  templateSave: (details: SnippetDetails, cells: TemplateCell[]) => call<string>("template_save", { details, cells }),
  templateUpdateCells: (key: string, cells: TemplateCell[]) => call<string>("template_update_cells", { key, cells }),
  /** Store a template's images in the document before its cells go in (ADR-0031 item 13). */
  templateStoreAssets: (key: string, doc?: string) => call<number>("template_store_assets", { key, ...(doc ? { doc } : {}) }),
  templateUpdateDetails: (key: string, details: SnippetDetails) => call<string>("template_update_details", { key, details }),
  templateDuplicate: (key: string) => call<string>("template_duplicate", { key }),
  templateDelete: (key: string) => call<void>("template_delete", { key }),
  templateHide: (id: string, hidden: boolean) => call<void>("template_hide", { id, hidden }),
  templateTrash: () => call<{ name: string; title: string; id: string | null }[]>("template_trash"),
  templateRestore: (name: string) => call<string>("template_restore", { name }),
  templateEmptyTrash: () => call<void>("template_empty_trash"),
  templateImport: (paths: string[]) => call<string[]>("template_import", { paths }),
  templateExport: (key: string, dest: string) => call<void>("template_export", { key, dest }),
  libraryInfo: () => call<LibraryInfo>("library_info"),
  setLibraryDir: (dir: string | null) => call<LibraryInfo>("set_library_dir", { dir }),
  libraryReveal: () => call<void>("library_reveal"),
  agentServerStatus: () => call<AgentServerView | null>("agent_server_status"),
  agentServerStart: () => call<AgentServerView>("agent_server_start"),
  agentServerStop: () => call<void>("agent_server_stop"),
  agentCatalog: () => call<AgentDef[]>("agent_catalog"),
  agentPanelView: () => call<PanelView>("agent_panel_view"),
  agentStart: (agentId: string) => call<PanelView>("agent_start", { agentId }),
  agentPrompt: (text: string) => call<PanelView>("agent_prompt", { text }),
  agentCancel: () => call<PanelView>("agent_cancel"),
  agentStop: () => call<PanelView>("agent_stop"),
  agentSetOption: (id: string, value: string) => call<void>("agent_set_option", { id, value }),
  agentPermission: (id: number, option: string | null) => call<PanelView>("agent_permission", { id, option }),
  agentAllowDocument: (id: string, allow: boolean) => call<PanelView>("agent_allow_document", { id, allow }),
  agentDeleteConversation: (id: string) => call<void>("agent_delete_conversation", { id }),
  agentConversations: () => call<ConversationSummary[]>("agent_conversations"),
  agentConversation: (id: string) => call<{ summary: ConversationSummary; entries: AgentEntry[] }>("agent_conversation", { id }),
  forgetRecent: (path: string) => call<void>("forget_recent", { path }),
  forgetTrusted: (id: string) => call<Prefs>("forget_trusted", { id }),
  pythonEnv: () => call<PythonEnv>("python_env"),
  providers: () => call<ProviderView[]>("providers"),
  /** Where each connection's key comes from (reads the Keychain). */
  connectionKeys: () => call<Record<string, KeySource>>("connection_keys"),
  connectionAdd: (provider: string, name: string, baseUrl: string, key: string) =>
    call<Prefs>("connection_add", { provider, name, baseUrl, key }),
  connectionSetKey: (id: string, key: string) => call<void>("connection_set_key", { id, key }),
  connectionRemove: (id: string) => call<Prefs>("connection_remove", { id }),
  /** Start an agent briefly to list its models; they are remembered in the prefs returned. */
  agentModels: (agentId: string) => call<Prefs>("agent_models", { agentId }),
  documentSettings: () => call<DocumentSettings>("document_settings"),
  setDocumentSettings: (settings: DocumentSettings) => call<CommitView>("set_document_settings", { settings }),
  setDocumentRetention: (policy: Retention | null) =>
    call<DocInfo>("set_document_retention", { policy }),
  retentionPreview: (policy: Retention | null) => call<Preview>("retention_preview", { policy }),
  pruneNow: () => call<PruneResult | null>("prune_now"),
  archivePreview: (cutoff: number) => call<ArchivePreview>("archive_preview", { cutoff }),
  /** Archive every version before `cutoff` (a snapshot's version): irreversible. */
  archiveHistory: (cutoff: number) => call<DocInfo>("archive_history", { cutoff }),
  archivedSaves: (cell: string | null = null) => call<ArchivedSave[]>("archived_saves", { cell }),
  clearResults: () => call<DocInfo>("clear_results"),
  figuresToRender: (at?: At) => call<FigureJob[]>("figures_to_render", { at: at ?? null }),
  putFigure: (key: string, svg: string) => call<void>("put_figure", { key, svg }),
  /** The open document's proposals, newest first (open ones with "if accepted" results). */
  proposals: () => call<ProposalView[]>("proposals"),
  acceptProposal: (id: string, force: boolean) => call<CommitView>("accept_proposal", { id, force }),
  /** Rewrite every calc with an implied product so its operators are written (ADR-0035 §8): one commit. */
  makeProductsExplicit: () => call<ExplicitView>("make_products_explicit"),
  rejectProposal: (id: string, note: string) => call<ProposalView>("reject_proposal", { id, note }),
  /** The debug log's records in memory after `since` (0: all). */
  logRecords: (since = 0) => call<LogRecord[]>("log_records", { since }),
  /** The log file's path and its last `bytes` (default 400 kB): Earlier sessions. */
  logFile: (bytes?: number) => call<[string, string]>("log_file", { bytes: bytes ?? null }),
  /** Show the log file in Finder. */
  logReveal: () => call<void>("log_reveal"),
  /** Write the Log viewer's text to `path` (Save as…). */
  logSave: (path: string, text: string) => call<void>("log_save", { path, text }),
};
