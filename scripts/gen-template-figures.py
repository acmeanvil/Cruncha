# SPDX-License-Identifier: GPL-3.0-or-later
"""Carry Lacewing Lab's sketches into the templates converted from its calculators (ADR-0049 §5).

    cd $LACEWING/apps/lacewing_lab
    FIGURES_OUT=/tmp/figures.json flutter test --no-pub $CRUNCHA/scripts/lacewing-figures/dump_test.dart
    python3 scripts/gen-template-figures.py /tmp/figures.json [--force] [--report]

($LACEWING is ~/Developer/Tension_Meter/App.) Each template whose `from` names a calculator
that draws a sketch gets that sketch as its `[figure]`, and becomes `cruncha-template = 2`.
A label becomes a checked `label` when it is one of the template's names, or Lacewing's
spelling of one (`ri` for r_i, `h0` for h₀, `F1` for F₁); anything else (words, `D/2`, a
symbol the template names otherwise) becomes plain `text`, and --report lists those for
review. Sketches drawn from values (labels like `bf 191 mm`) aren't carried: a template's
figure explains its names, and drawing to scale is a later step (ADR-0049 §6).

A template that already has a `[figure]` keeps it unless --force: a figure is edited by hand
after it is carried over.
"""

import glob
import json
import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
MARK = "# Carried from Lacewing Lab's {id} sketch by scripts/gen-template-figures.py (ADR-0049); edit freely."

# A label that is a value, not a name: the sketch is drawn from the calculator's inputs.
VALUE = re.compile(r"\d\s*(mm|µm|in|m|kN|N|MPa|ksi|psi|kg|s)\b|=\s*-?\d|\d\.\d{2,}")
SUBSCRIPT_DIGITS = str.maketrans("0123456789", "₀₁₂₃₄₅₆₇₈₉")
FROM_SUBSCRIPT = str.maketrans("₀₁₂₃₄₅₆₇₈₉", "0123456789")


def canon(name):
    """A name as the engine compares it: `x_1` is `x₁` (check_for_numeric_subscript)."""
    return re.sub(r"_([0-9]+)(?=′|$)", lambda m: m.group(1).translate(SUBSCRIPT_DIGITS), name, count=1)


def spellings(label):
    """The template names a Lacewing label may stand for, most likely first."""
    out = [label]
    plain = label.translate(FROM_SUBSCRIPT)
    if plain != label:
        out.append(re.sub(r"^(\D+?)(\d+)$", r"\1_\2", plain))
    m = re.fullmatch(r"([A-Za-zα-ωΑ-Ω])([A-Za-z0-9]{1,4})", label)
    if m:
        out += [f"{m.group(1)}_{m.group(2)}", f"{m.group(1)}_({m.group(2)})"]
    return out


def symbol_like(label):
    """A label that reads as a variable's symbol, not words or an expression."""
    return " " not in label and len(label) <= 4 and re.match(r"[A-Za-zα-ωΑ-Ω]", label) and not re.search(r"[/=()]", label)


def match(label, names):
    by_canon = {canon(n): n for n in names}
    for c in spellings(label):
        if canon(c) in by_canon:
            return by_canon[canon(c)]
    return None


def num(x):
    x = round(float(x), 2)
    return str(int(x)) if x == int(x) else repr(x)


def pt(p):
    return f"[{num(p[0])}, {num(p[1])}]"


def shape(s, names, unmatched):
    """One Lacewing shape as a TOML inline table, or None to leave it out."""
    parts = []
    for kind in ("box", "line", "dimension"):
        if kind in s:
            parts.append(f"{kind} = [{pt(s[kind][0])}, {pt(s[kind][1])}]")
    for kind in ("disc", "note", "marker"):
        if kind in s:
            parts.append(f"{kind} = {pt(s[kind])}")
    if "poly" in s:
        parts.append("poly = [" + ", ".join(pt(p) for p in s["poly"]) + "]")
    if s.get("radius"):
        parts.append(f"radius = {num(s['radius'])}")
    if s.get("offset"):
        parts.append(f"offset = {num(s['offset'])}")
    label = (s.get("label") or "").strip()
    if label:
        name = match(label, names)
        if name:
            parts.append(f"label = {json.dumps(name, ensure_ascii=False)}")
        else:
            parts.append(f"text = {json.dumps(label, ensure_ascii=False)}")
            if symbol_like(label):
                unmatched.append(label)
    elif "note" in s or "marker" in s:
        return None
    if s.get("fill") is False:
        parts.append("fill = false")
    for flag in ("accent", "dashed", "open"):
        if s.get(flag):
            parts.append(f"{flag} = true")
    return "{ " + ", ".join(parts) + " }"


def figure_text(calc_id, sketch, names, unmatched):
    shapes = [x for x in (shape(s, names, unmatched) for s in sketch["shapes"]) if x]
    lines = [MARK.format(id=calc_id), "[figure]"]
    if float(sketch["width"]) != 100:
        lines.append(f"width = {num(sketch['width'])}")
    lines.append("shapes = [")
    lines += [f"  {x}," for x in shapes]
    lines.append("]")
    return "\n".join(lines)


def names_of(m):
    names = list(m.get("inputs", [])) + list(m.get("outputs", []))
    for c in m.get("table", {}).get("columns", []):
        names += [c["symbol"], c["var"]]
    return names


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    force, report = "--force" in sys.argv, "--report" in sys.argv
    figs = json.load(open(args[0]))
    written = kept = skipped_values = matched = total = 0
    review = []
    misfits = []
    for path in sorted(glob.glob(str(ROOT / "templates/**/*.cruncha.md"), recursive=True)):
        text = pathlib.Path(path).read_text()
        _, front, body = text.split("+++", 2)
        m = tomllib.loads(front)
        calc = (m.get("from") or "").removeprefix("lacewing:")
        if calc not in figs:
            continue
        # The calculator's sketch that labels most of this template's names (a page may draw one
        # per standard, as the hex screws' ASME and ISO letters).
        names = names_of(m)
        sketch = max(figs[calc]["sketches"], key=lambda k: sum(1 for s in k["shapes"] if s.get("label") and match(s["label"], names)))
        labels = [s.get("label") or "" for s in sketch["shapes"]]
        if any(VALUE.search(l) for l in labels):
            skipped_values += 1
            continue
        # A sketch that names more symbols the template lacks than it has (ASME letters over an
        # ISO table) would mislead: left out, for a figure drawn for it.
        symbols = [l.strip() for l in labels if l.strip() and symbol_like(l.strip())]
        hits = sum(1 for l in symbols if match(l, names))
        if len(symbols) - hits > hits:
            misfits.append((pathlib.Path(path).relative_to(ROOT), sorted({l for l in symbols if not match(l, names)})))
            continue
        has = re.search(r"(?m)^\[figure\]$", front)
        if has and not force:
            kept += 1
            continue
        if has:
            front = re.sub(r"(?m)^(# .*\n)?\[figure\]\n(?:(?!\[).*\n?)*", "", front).rstrip() + "\n"
        unmatched = []
        fig = figure_text(calc, sketch, names, unmatched)
        front = re.sub(r"(?m)^cruncha-template = 1$", "cruncha-template = 2", front)
        # Last in the front matter, before the images (also last; they follow each other).
        at = re.search(r"(?m)^\[\[asset\]\]$", front)
        front = (front[: at.start()] + fig + "\n\n" + front[at.start():]) if at else (front.rstrip() + "\n\n" + fig + "\n")
        pathlib.Path(path).write_text("+++" + front + "+++" + body)
        written += 1
        matched += sum(1 for l in labels if l.strip() and match(l.strip(), names))
        total += sum(1 for l in labels if l.strip())
        if unmatched:
            review.append((pathlib.Path(path).relative_to(ROOT), sorted(set(unmatched))))
    print(f"{written} figures written ({matched} of {total} labels checked names, the rest text), {kept} kept as they were, "
          f"{skipped_values} sketches drawn from values left out")
    print(f"{len(misfits)} sketches name symbols their template lacks, left out")
    if report:
        for p, u in review:
            print(f"  {p}: as text: {', '.join(u)}")
        for p, u in misfits:
            print(f"  {p}: left out, names {', '.join(u)}")


if __name__ == "__main__":
    main()
