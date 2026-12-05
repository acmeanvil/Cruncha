# SPDX-License-Identifier: GPL-3.0-or-later
"""What every family of template figures draws with (ADR-0049 §5): points, arcs, and `Fig`,
the shapes being drawn with the template's names to label them."""

import math

MARK = "# Drawn by scripts/draw-figures.py ({family}; ADR-0049); edit freely."

def num(x):
    x = round(float(x), 2)
    return str(int(x)) if x == int(x) else repr(x)


def pt(p):
    return f"[{num(p[0])}, {num(p[1])}]"


def arc_points(c, r, a0, a1, n=5):
    """Points on a circle (degrees counterclockwise from the right, y down), a0 to a1."""
    return [(c[0] + r * math.cos(math.radians(a0 + (a1 - a0) * k / n)), c[1] - r * math.sin(math.radians(a0 + (a1 - a0) * k / n))) for k in range(n + 1)]


class Fig:
    """Shapes being drawn, and the template's names to label them with."""

    def __init__(self, names, width=110, var_of=None):
        self.names, self.width, self.shapes = names, width, []
        self.var_of = var_of or {}

    def name(self, *choices):
        """The first of `choices` the template names (exactly), else None; a table's column is
        labelled with the name it inserts as (`b_f` for the symbol `bf`)."""
        n = next((c for c in choices if c in self.names), None)
        return self.var_of.get(n, n)

    def add(self, **kw):
        self.shapes.append(kw)

    def poly(self, points, **kw):
        self.add(poly=[pt(p) for p in points], **kw)

    def axes(self, cx, cy, x0, x1, y0, y1):
        self.add(line=[pt((x0, cy)), pt((x1, cy))], dashed=True)
        self.add(line=[pt((cx, y0)), pt((cx, y1))], dashed=True)

    def dim(self, a, b, offset, *choices):
        """A dimension labelled with the first name the template has, if any."""
        n = self.name(*choices)
        if n:
            self.add(dimension=[pt(a), pt(b)], label=n, offset=offset)
        return n

    def leader(self, at, to, *choices):
        """A thin line from a point on the part to a label beside it."""
        n = self.name(*choices)
        if n:
            self.add(line=[pt(at), pt(to)])
            dx = 1 if to[0] >= at[0] else -1
            self.add(note=pt((to[0] + dx * 4, to[1])), label=n)
        return n

    def en(self):
        """EN tables name the depth h and the straight part of the web d."""
        return "h" in self.names and "d" in self.names

    def marker(self, at, *choices):
        n = self.name(*choices)
        if n:
            self.add(marker=pt(at), label=n)
        return n

    def toml(self, family):
        lines = [MARK.format(family=family), "[figure]"]
        if self.width != 100:
            lines.append(f"width = {num(self.width)}")
        lines.append("shapes = [")
        for s in self.shapes:
            parts = []
            for k, v in s.items():
                if isinstance(v, bool):
                    parts.append(f"{k} = {'true' if v else 'false'}")
                elif isinstance(v, str) and v.startswith("["):
                    parts.append(f"{k} = {v}")
                elif isinstance(v, list):
                    parts.append(f"{k} = [{', '.join(v)}]")
                elif isinstance(v, str):
                    parts.append(f'{k} = "{v}"')
                elif isinstance(v, (int, float)) and v == 0:
                    continue
                else:
                    parts.append(f"{k} = {num(v)}")
            lines.append("  { " + ", ".join(parts) + " },")
        lines.append("]")
        return "\n".join(lines)


# ---- Families. Design space: width × 100, y down; the section centred near (55, 50).


def hexagon(c, rc):
    """A hexagon with corners left and right (across corners 2 rc, across flats √3 rc)."""
    return [(c[0] + rc * math.cos(math.radians(a)), c[1] - rc * math.sin(math.radians(a))) for a in range(0, 360, 60)]
