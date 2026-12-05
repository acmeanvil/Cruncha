# SPDX-License-Identifier: GPL-3.0-or-later
"""Regenerate the conversion status table in docs/research/02-lacewing-lab-inventory.md
(ADR-0014 item 7): every Lacewing Lab calculator in the inventory, by section, with the
built-in templates whose `from` names it, and how many of those have a figure (ADR-0049).

    python3 scripts/lacewing-status.py          # rewrite the table
    python3 scripts/lacewing-status.py --check  # fail if the table is out of date
"""

import pathlib
import re
import sys
from collections import defaultdict

ROOT = pathlib.Path(__file__).resolve().parent.parent
INVENTORY = ROOT / "docs/research/02-lacewing-lab-inventory.md"
TEMPLATES = ROOT / "templates"
# Calculators left out by the owner's decision: the GD&T symbol page is a reference page, not a
# calculation (2026-11-25, with ADR-0027, which made the size tables table templates).
NOT_TEMPLATES = {"mechanical.gdtSymbols"}
BEGIN = "<!-- status:begin (scripts/lacewing-status.py writes this table) -->"
END = "<!-- status:end -->"


def calculators(text):
    """(section, id) in inventory order, from section 2's headings and `(id)` mentions."""
    out, seen, section = [], set(), None
    for line in text.splitlines():
        if line.startswith("## 3"):
            break
        m = re.match(r"### ([A-Z][A-Z &]+?)\s*\(", line)
        if m:
            section = m.group(1).capitalize()
            continue
        for cid in re.findall(r"\(([a-z]+\.[A-Za-z0-9.]+)\)", line):
            if section and cid not in seen:
                seen.add(cid)
                out.append((section, cid))
    return out


def templates():
    """Calculator id -> the built-in template ids converted from it; and the ids with a figure."""
    by, drawn = defaultdict(list), set()
    for p in sorted(TEMPLATES.rglob("*.cruncha.md")):
        s = p.read_text()
        tid = re.search(r'^id = "([^"]+)"', s, re.M)
        src = re.search(r'^from = "lacewing:([^"]+)"', s, re.M)
        if tid and src:
            by[src.group(1)].append(tid.group(1))
            if re.search(r"^\[figure\]$", s.split("+++")[1], re.M):
                drawn.add(tid.group(1))
    return by, drawn


def table(text):
    calcs = calculators(text)
    by, drawn = templates()
    known = {c for _, c in calcs}
    lines = [BEGIN, ""]
    unknown = sorted(set(by) - known)
    if unknown:
        sys.exit(f"templates name calculators the inventory doesn't list: {', '.join(unknown)}")
    counts = defaultdict(lambda: [0, 0, 0, 0])
    for section, cid in calcs:
        ts = by.get(cid, [])
        counts[section][0] += 1
        counts[section][1] += bool(ts)
        counts[section][2] += len(ts)
        counts[section][3] += sum(t in drawn for t in ts)
    done = sum(c[1] for c in counts.values())
    total = sum(len(v) for v in by.values())
    lines.append(f"{done} of {len(calcs)} calculators have at least one template "
                 f"({total} templates; {sum(c[3] for c in counts.values())} of them with a figure, ADR-0049).")
    lines.append("")
    lines.append("| Section | Calculators | With templates | Templates | With figures |")
    lines.append("|---|---|---|---|---|")
    for section, (n, k, t, f) in counts.items():
        lines.append(f"| {section} | {n} | {k} | {t} | {f} |")
    lines.append("")
    lines.append("| Section | Calculator | Status | Templates | Figures |")
    lines.append("|---|---|---|---|---|")
    for section, cid in calcs:
        ts = by.get(cid, [])
        status = "Templates" if ts else ("Reference page, not converted: owner's decision" if cid in NOT_TEMPLATES else "Not started")
        figs = f"{sum(t in drawn for t in ts)} of {len(ts)}" if ts else ""
        lines.append(f"| {section} | `{cid}` | {status} | {', '.join(f'`{t}`' for t in ts)} | {figs} |")
    lines.append("")
    lines.append(END)
    return "\n".join(lines)


def main():
    text = INVENTORY.read_text()
    new_table = table(text)
    if BEGIN in text:
        head, rest = text.split(BEGIN, 1)
        _, tail = rest.split(END, 1)
        new = head + new_table + tail
    else:
        new = text.rstrip("\n") + "\n\n## 5. Conversion status (ADR-0014 item 7)\n\n" \
            "A calculator has \"Templates\" once at least one built-in template names it in `from`; " \
            "what each template leaves out is in its own prose. Each converted template gets the owner's review.\n\n" \
            + new_table + "\n"
    if "--check" in sys.argv:
        if new != text:
            sys.exit("the status table is out of date: run python3 scripts/lacewing-status.py")
        return
    INVENTORY.write_text(new)


if __name__ == "__main__":
    main()
