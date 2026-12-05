# SPDX-License-Identifier: GPL-3.0-or-later
"""Draw template figures by shape family (ADR-0049 §5), for templates Lacewing Lab drew no sketch
for. Each family (an I-section, a channel, an angle, a tube…) is drawn once here, so every
table and template of that shape looks the same; each dimension is drawn only when the template
has a name for it (a table's column symbol, or an input or output), and labelled with that name.

    python3 scripts/draw-figures.py [--force] [ids or folders…]

A template that already has a `[figure]` keeps it unless --force (figures are edited by hand,
and gen-template-figures.py carries Lacewing's). Check the drawings with
`cargo run -p cruncha-templates --example figure -- --out <dir> <files>`.
"""

import importlib
import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

from figures.base import Fig  # noqa: E402


def families():
    """Every module's families, in module order (base excluded)."""
    out = []
    for p in sorted((ROOT / "scripts/figures").glob("*.py")):
        if p.stem in ("__init__", "base"):
            continue
        out += importlib.import_module(f"figures.{p.stem}").FAMILIES
    return out


def names_of(m):
    names = list(m.get("inputs", [])) + list(m.get("outputs", []))
    for c in m.get("table", {}).get("columns", []):
        names += [c["symbol"], c["var"]]
    return set(names)


def main():
    force = "--force" in sys.argv
    picks = [a for a in sys.argv[1:] if not a.startswith("--")]
    paths = sorted(ROOT.glob("templates/**/*.cruncha.md"))
    fams = families()
    written = kept = 0
    for path in paths:
        rel = str(path.relative_to(ROOT))
        text = path.read_text()
        _, front, body = text.split("+++", 2)
        m = tomllib.loads(front)
        if picks and not any(p == m["id"] or rel.startswith(p) or rel.startswith("templates/" + p) for p in picks):
            continue
        draw = next((fn for pat, fn in fams if re.search(pat, m["id"])), None)
        if not draw:
            continue
        has = re.search(r"(?m)^\[figure\]$", front)
        if has and not force:
            kept += 1
            continue
        if has:
            front = re.sub(r"(?m)^(# .*\n)?\[figure\]\n(?:(?!\[).*\n?)*", "", front).rstrip() + "\n"
        f = Fig(names_of(m), var_of={c["symbol"]: c["var"] for c in m.get("table", {}).get("columns", [])})
        f.title = m.get("title", "")
        family = draw(f)
        front = re.sub(r"(?m)^cruncha-template = 1$", "cruncha-template = 2", front)
        at = re.search(r"(?m)^\[\[asset\]\]$", front)
        fig = f.toml(family)
        front = (front[: at.start()] + fig + "\n\n" + front[at.start():]) if at else (front.rstrip() + "\n\n" + fig + "\n")
        path.write_text("+++" + front + "+++" + body)
        written += 1
    print(f"{written} figures drawn, {kept} kept as they were")


if __name__ == "__main__":
    main()
