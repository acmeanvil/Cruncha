# ADR-0034: How results show numbers: decimal places and separators, set for the app and per document

**Status:** Accepted (2026-11-28, by the owner)
**Date:** 2026-11-28
**Deciders:** acmeanvil

## Context

Every result in Cruncha shows up to 15 significant digits with trailing zeros dropped (Hurmet's `h15`), and uses US separators (`1,234.56`). Neither can be changed in the app. Two things are needed:

- **Decimal places.** A calculation package usually shows results to a fixed number of places: 2.50 kN, not 2.5 kN or 2.4999999 kN.
- **Separators.** Engineers in most of Europe write `1.234,56`; ISO and French practice is `1 234,56`; Switzerland uses `1’234.56`.

The engine already has both, ported from Hurmet:

- `Options::formats.decimal_format` takes Hurmet's separator styles: `1,000,000.`, `1.000.000,`, `1 000 000.`, `1 000 000,`, `1’000’000.` and the Indian `1,00,000.`. They apply to results and to the numbers echoed in a calc's typeset line.
- The `format` variable takes a precision code. `h15` is the default; `fN` gives exactly N decimal places; `rN` gives N significant figures; `eN` is scientific. A calc can set it (`format = "f2"`), and it applies to the calcs after that one.

The owner asked for both settings app-wide, with a document's own setting taking precedence.

## Decision

### 1. Two settings

| Setting | Choices | Default |
| --- | --- | --- |
| Decimal places | Automatic (up to 15 significant digits, trailing zeros dropped: `h15`), or 0–8 places, always shown (`fN`: 2.50, 3.00) | Automatic |
| Separators | 1,234.56 · 1.234,56 · 1 234,56 · 1 234.56 · 1’234.56 · 1,23,456.78 | 1,234.56 |

"N places" always shows N digits; trailing zeros are kept (owner's decision, 2026-11-28).

### 2. Where they live, and which wins

- **App-wide:** Settings → Numbers, kept in `preferences.json` (`numbers: {separators, format}`).
- **Per document:** Document settings → Document → Numbers. Each setting is either "App default (…)" or a value. A value is kept in the meta cell's `attrs.numbers` (`{separators?, format?}`), so it is versioned like the document's other settings and travels with the file.
- **Precedence:** a `format = "…"` calc in the document applies from where it stands, as in Hurmet. Before any such calc, the document's setting applies, and the app's applies where the document has none.

### 3. Display only: numbers are always typed with a dot

The separators change how numbers are **shown**: results, the echoed inputs in a calc's typeset line, the variable table, reports and what agents read. A calc's source is always written with a dot for the decimal point and no thousands separators (`F = 1234.56 kN`), under every setting (owner's decision, 2026-11-28).

- A source means the same in every document and on every computer.
- Commas stay free for function arguments and matrices.
- This is also Hurmet's rule.

### 4. Every evaluation follows the version it evaluates

- The engine reads the document's setting from the meta cell of the cells it evaluates. A past version, a snapshot, a report of either, and an "if accepted" preview all use that version's own setting.
- The app-wide setting is what the session hands every open document's engine; changing it re-evaluates the open documents.
- A change of separators re-prepares the calcs, because their typeset lines include echoed numbers. A change of places is part of every calc's memo key, through the `format` variable, as a `format` calc already is.

### 5. Agents

- Agents read results as the document shows them.
- When a document doesn't use `1,234.56`, `read_doc`'s header names its style, so `1.234,56` isn't misread as about one.
- `propose_edit` sources still use a dot.
- `skills/cruncha-calc-authoring` and `skills/cruncha-core` say so.

## Options considered

- **Type numbers as displayed** (`1234,56` under the European setting). Rejected by the owner: a source's meaning would depend on a setting, and commas in arguments and matrices would need another separator (`;`), a parser change.
- **"At most N places"** (`2.5` under 2 places). Rejected for the default meaning of the setting; `format = "h…"` and `"r…"` calcs remain for other styles.
- **Only the in-document `format =` calc.** Already possible; it can't set separators, and an app-wide default can't be expressed in a cell.

## Consequences

- One more key in the meta cell (`attrs.numbers`): older documents without it use the app's setting. No container format change.
- Results computed under one setting and shown under another are re-evaluated, never re-formatted from text.
- Python cells' own printed output and tables keep Python's formatting. Values passed from Python to calcs are formatted by the engine like any other.

## Action items

1. [x] Engine: the effective setting from the meta cell over the app's; separators in `Options`, places as the initial `format`; memo and prepared statements follow a change. *(2026-11-28: `engine::NumberFormat` (`with_document`, `SEPARATORS`, `valid_format`), applied at the top of every evaluation; past-version engines carry it; `numbers_show_as_the_document_says_else_as_the_app_says`.)*
2. [x] Settings → Numbers (app) and Document settings → Numbers (document, "App default" or a value); `preferences.json` and `attrs.numbers`. *(2026-11-28: Settings → New documents → Numbers; Document settings → Document → Numbers ("The app's: …" or a value); `app/src/lib/numbers.ts`; a new app setting re-fetches the shown results.)*
3. [x] Reports, the variable table and `read_doc` follow it (with the header note); skills updated. *(2026-11-28: reports and the variable table show the engine's results, so they follow; `DocSnapshot::numbers` and the mirror's header comment; `skills/cruncha-calc-authoring` "How numbers show", `skills/cruncha-core`.)*
