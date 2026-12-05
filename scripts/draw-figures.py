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

import math
import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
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

def i_section(f):
    """An I or H section: flanges, web, root fillets."""
    x0, x1, y0, y1, tf, tw, r = 27, 83, 15, 85, 8, 7, 3.5
    cx = (x0 + x1) / 2
    wl, wr = cx - tw / 2, cx + tw / 2
    pts = [(x0, y0), (x1, y0), (x1, y0 + tf)]
    pts += arc_points((wr + r, y0 + tf + r), r, 90, 180)
    pts += arc_points((wr + r, y1 - tf - r), r, 180, 270)
    pts += [(x1, y1 - tf), (x1, y1), (x0, y1), (x0, y1 - tf)]
    pts += arc_points((wl - r, y1 - tf - r), r, 270, 360)
    pts += arc_points((wl - r, y0 + tf + r), r, 0, 90)
    pts += [(x0, y0 + tf)]
    f.poly(pts)
    f.axes(cx, 50, 18, 92, 6, 94)
    en = f.en()
    f.dim((x1, y0), (x1, y1), 10, *(["h"] if en else ["d", "h"]))
    f.dim((x0, y0), (x1, y0), 7, "bf", "b_f", "b")
    f.dim((x0, y0 + tf), (x0, y0), 6, "tf", "t_f")
    f.leader((wr, 66), (wr + 12, 66), "tw", "t_w")
    if en:
        f.dim((wl - 9, y0 + tf), (wl - 9, y1 - tf), 0, "hi")
        f.dim((wl - 20, y0 + tf + r), (wl - 20, y1 - tf - r), 0, "d")
    else:
        f.dim((x0, y1), (x0, y1 - tf - r), 6, "kdes", "k")
    f.leader((wl - r * 0.3, y0 + tf + r * 0.3), (wl - 12, y0 + tf + 9), "r", "R", "r1", "R1")
    return "I-section"


def channel(f):
    """A channel: web on the left, flanges to the right."""
    x0, x1, y0, y1, tf, tw, r = 34, 76, 15, 85, 8, 7, 3.5
    wr = x0 + tw
    pts = [(x0, y0), (x1, y0), (x1, y0 + tf)]
    pts += arc_points((wr + r, y0 + tf + r), r, 90, 180)
    pts += arc_points((wr + r, y1 - tf - r), r, 180, 270)
    pts += [(x1, y1 - tf), (x1, y1), (x0, y1)]
    f.poly(pts)
    xc = x0 + 12
    f.axes(xc, 50, 22, 92, 6, 94)
    en = f.en()
    f.dim((x1, y0), (x1, y1), 15, *(["h"] if en else ["d", "h"]))
    f.dim((x0, y0), (x1, y0), 7, "bf", "b_f", "b")
    f.dim((x1, y0), (x1, y0 + tf), 5, "tf", "t_f")
    f.leader((wr, 60), (wr + 14, 60), "tw", "t_w")
    if en:
        f.dim((wr + 18, y0 + tf), (wr + 18, y1 - tf), 0, "hi")
        f.dim((wr + 30, y0 + tf + r), (wr + 30, y1 - tf - r), 0, "d")
    f.dim((x0, 92), (xc, 92), 0, "x", "ys", "y_s")
    f.marker((x0 - 9, 50), "eo", "e_o")
    f.leader((wr + r * 0.3, y1 - tf - r * 0.3), (wr + 18, y1 - tf - 10), "r", "R", "r1", "R1")
    return "channel"


def angle(f):
    """An angle: the long leg vertical, the short leg along the bottom; the centroid."""
    x0, y1, d, b, t, r = 32, 85, 70, 50, 8, 3.5
    pts = [(x0, y1 - d), (x0 + t, y1 - d)]
    pts += arc_points((x0 + t + r, y1 - t - r), r, 180, 270)
    pts += [(x0 + b, y1 - t), (x0 + b, y1), (x0, y1)]
    f.poly(pts)
    xc, yc = x0 + 14, y1 - 22
    f.axes(xc, yc, 22, 92, 8, 94)
    f.dim((x0, y1), (x0, y1 - d), -8, "d", "h")
    f.dim((x0, y1), (x0 + b, y1), -7, "b")
    f.dim((x0 + b, y1 - t), (x0 + b, y1), 6, "t")
    f.dim((x0 + t, y1 - d + 6), (xc, y1 - d + 6), 0, "x", "ys", "y_s")
    f.dim((x0 + b + 14, y1), (x0 + b + 14, yc), 0, "y", "zs", "z_s")
    f.leader((x0 + t + r * 0.3, y1 - t - r * 0.3), (x0 + t + 16, y1 - t - 14), "r", "R", "r1", "R1")
    return "angle"


def tee(f):
    """A tee: the flange on top, the stem down; the centroid below the flange face."""
    x0, x1, y0, y1, tf, tw, r = 27, 83, 15, 85, 8, 7, 3.5
    cx = (x0 + x1) / 2
    wl, wr = cx - tw / 2, cx + tw / 2
    pts = [(x0, y0), (x1, y0), (x1, y0 + tf)]
    pts += arc_points((wr + r, y0 + tf + r), r, 90, 180)
    pts += [(wr, y1), (wl, y1)]
    pts += arc_points((wl - r, y0 + tf + r), r, 0, 90)
    pts += [(x0, y0 + tf)]
    f.poly(pts)
    yc = y0 + 20
    f.axes(cx, yc, 18, 92, 6, 94)
    f.dim((x1, y0), (x1, y1), 10, "d", "h")
    f.dim((x0, y0), (x1, y0), 7, "bf", "b_f", "b")
    f.dim((x0, y0 + tf), (x0, y0), 6, "tf", "t_f", "t1", "t_1")
    f.leader((wr, 66), (wr + 12, 66), "tw", "t_w")
    f.dim((x0 - 17, y0), (x0 - 17, yc), 0, "y")
    return "tee"


def double_angle(f):
    """Two angles back to back, long legs vertical."""
    gap, d, b, t, y1 = 4, 70, 34, 7, 85
    for side in (-1, 1):
        x0 = 55 + side * gap / 2
        pts = [(x0, y1 - d), (x0 + side * t, y1 - d), (x0 + side * t, y1 - t), (x0 + side * b, y1 - t), (x0 + side * b, y1), (x0, y1)]
        f.poly(pts)
    f.axes(55, y1 - 22, 12, 98, 6, 94)
    f.dim((55 + gap / 2 + 0.01, y1 - d), (55 + gap / 2 + 0.01, y1), 0, "d")
    f.dim((55 + gap / 2, y1), (55 + gap / 2 + b, y1), -7, "b")
    f.dim((55 - gap / 2 - b, y1), (55 - gap / 2 - b, y1 - t), 6, "t")
    f.dim((55 - gap / 2 - b - 12, y1), (55 - gap / 2 - b - 12, y1 - 22), 0, "y")
    return "double angle"


def rect_tube(f):
    """A rectangular or square tube with rounded corners."""
    x0, x1, y0, y1, t, ro = 30, 80, 15, 85, 6, 7
    def rounded(a0, b0, a1, b1, r):
        p = []
        p += arc_points((a1 - r, b0 + r), r, 0, 90)
        p += arc_points((a0 + r, b0 + r), r, 90, 180)
        p += arc_points((a0 + r, b1 - r), r, 180, 270)
        p += arc_points((a1 - r, b1 - r), r, 270, 360)
        return p
    f.poly(rounded(x0, y0, x1, y1, ro), hole=[pt(p) for p in rounded(x0 + t, y0 + t, x1 - t, y1 - t, ro - t / 2)])
    f.axes(55, 50, 20, 90, 6, 94)
    f.dim((x1, y0), (x1, y1), 9, "Ht", "d", "h")
    f.dim((x0, y0), (x1, y0), 7, "B", "b")
    f.leader((x0 + t / 2, 72), (x0 - 10, 78), "tdes", "t", "tnom")
    return "rectangular tube"


def round_tube(f):
    """A round tube or pipe."""
    c, ro, ri = (55, 50), 34, 28
    f.add(disc=pt(c), radius=ro, inner=ri)
    f.axes(55, 50, 14, 96, 8, 92)
    f.dim((c[0] - ro, c[1] + ro), (c[0] + ro, c[1] + ro), -7, "OD", "D", "d")
    f.dim((c[0] - ri, 62), (c[0] + ri, 62), 0, "ID")
    wall = (c[0] + (ri + ro) / 2 * 0.71, c[1] - (ri + ro) / 2 * 0.71)
    f.leader(wall, (wall[0] + 12, wall[1] - 8), "tdes", "t", "tnom")
    return "round tube"


def zee(f):
    """A zee: top flange to the right, bottom flange to the left."""
    y0, y1, tf, tw, b = 15, 85, 7, 7, 32
    wl, wr = 55 - tw / 2, 55 + tw / 2
    f.poly([(wl, y0), (wl + b, y0), (wl + b, y0 + tf), (wr, y0 + tf), (wr, y1), (wr - b, y1), (wr - b, y1 - tf), (wl, y1 - tf)])
    f.axes(55, 50, 16, 94, 6, 94)
    f.dim((wl + b, y0), (wl + b, y1), 10, "d")
    f.dim((wl, y0), (wl + b, y0), 7, "b")
    f.dim((wr - b, y1), (wr - b, y1 - tf), 6, "t")
    return "zee"


def lipped_channel(f):
    """A cold-formed stud or track: a channel with lips (none for a track)."""
    lips = "track" not in f.title.lower() and "u-channel" not in f.title.lower()
    x0, x1, y0, y1, t, lip = 40, 72, 15, 85, 3, 10
    pts = [(x1, y0 + (lip if lips else 0))]
    pts += [(x1, y0), (x0, y0), (x0, y1), (x1, y1)]
    if lips:
        pts += [(x1, y1 - lip)]
    f.poly(pts, open=True)
    f.add(dimension=[pt((x0, y1)), pt((x0, y0))], text="web depth", offset=8)
    f.add(dimension=[pt((x0, y0)), pt((x1, y0))], text="flange", offset=7)
    f.leader((x0, 62), (x0 + 14, 62), "t")
    return "cold-formed channel"


def hat(f):
    """A hat (furring) channel."""
    f.poly([(15, 80), (32, 80), (38, 25), (72, 25), (78, 80), (95, 80)], open=True)
    f.add(dimension=[pt((95, 80)), pt((95, 25))], text="depth", offset=-7)
    f.leader((55, 25), (55 + 8, 38), "t")
    return "hat channel"



def hexagon(c, rc):
    """A hexagon with corners left and right (across corners 2 rc, across flats √3 rc)."""
    return [(c[0] + rc * math.cos(math.radians(a)), c[1] - rc * math.sin(math.radians(a))) for a in range(0, 360, 60)]


def hex_end_view(f, c, rc, flats, corners, hole=None):
    if hole:
        f.poly(hexagon(c, rc), hole=[pt(p) for p in arc_points(c, hole, 0, 360, 24)[:-1]])
    else:
        f.poly(hexagon(c, rc))
    h = rc * math.sqrt(3) / 2
    f.dim((c[0] + rc / 2, c[1] - h), (c[0] + rc / 2, c[1] + h), rc / 2 + 6, *flats)
    f.dim((c[0] - rc, c[1]), (c[0] + rc, c[1]), -(h + 8), *corners)


def hex_bolt(f):
    """A hex head bolt: side view (head, washer face, shank, thread) and the head's end view."""
    f.width = 160
    cy, head0, head1, e2, d2 = 45, 12, 24, 20, 8
    f.poly([(head0, cy - e2), (head1, cy - e2), (head1, cy + e2), (head0, cy + e2)])
    f.add(box=[pt((head1, cy - 16)), pt((head1 + 1.5, cy + 16))], accent=True)
    f.poly([(head1 + 1.5, cy - d2), (100, cy - d2), (100, cy + d2), (head1 + 1.5, cy + d2)])
    for x in range(64, 100, 4):
        f.add(line=[pt((x, cy - d2)), pt((x + 2, cy + d2))])
    f.add(line=[pt((6, cy)), pt((106, cy))], dashed=True)
    f.dim((head0, cy - e2), (head1, cy - e2), 6, "k", "K")
    f.dim((100, cy - d2), (100, cy + d2), 6, "d")
    f.dim((64, cy + d2), (100, cy + d2), -(e2 - d2 + 6), "b")
    f.dim((44, cy - d2), (44, cy + d2), 0, "ds", "Ds", "d_s")
    f.leader((head1 + 0.75, cy - 14), (head1 + 10, cy - 26), "dw", "Dw", "d_w")
    f.leader((head1 + 0.75, cy + 14), (head1 + 10, cy + 27), "c", "C")
    hex_end_view(f, (136, cy), 18, ("s", "S"), ("e", "E"))
    return "hex bolt"


def hex_nut(f):
    """A hex nut: side view with its threaded hole, and its end view."""
    f.width = 130
    cy, x0, x1, e2, d2 = 45, 20, 38, 20, 8
    f.poly([(x0, cy - e2), (x1, cy - e2), (x1, cy + e2), (x0, cy + e2)])
    f.add(line=[pt((x0, cy - d2)), pt((x1, cy - d2))], dashed=True)
    f.add(line=[pt((x0, cy + d2)), pt((x1, cy + d2))], dashed=True)
    f.add(line=[pt((12, cy)), pt((46, cy))], dashed=True)
    f.dim((x0, cy - e2), (x1, cy - e2), 6, "m", "M")
    f.dim((x0, cy + d2), (x0, cy - d2), 8, "d")
    f.leader((x1, cy + 16), (x1 + 10, cy + 27), "c", "C", "dw", "Dw")
    hex_end_view(f, (95, cy), 18, ("s", "S"), ("e", "E"), hole=8)
    return "hex nut"


def socket_screw(f):
    """A socket screw: cap, button, flanged button, countersunk or low head; the socket."""
    f.width = 160
    t = f.title.lower()
    cy, d2, r_head = 45, 8, 18
    if "countersunk" in t or "flat" in t:
        head = [(12, cy - r_head), (12, cy + r_head), (28, cy + d2), (28, cy - d2)]
        bearing, kind = 28, "countersunk"
    elif "button" in t:
        head = arc_points((30, cy), 20, 116, 244, 8)
        bearing, kind = head[0][0], "button"
    else:
        k = 11 if "low" in t else 18
        head = [(12, cy - r_head), (12 + k, cy - r_head), (12 + k, cy + r_head), (12, cy + r_head)]
        bearing, kind = 12 + k, "cap"
    f.poly(head)
    x_shank = bearing
    if "collar" in t:
        f.add(box=[pt((bearing, cy - 21)), pt((bearing + 2.5, cy + 21))])
        x_shank = bearing + 2.5
        f.leader((bearing + 1.2, cy + 20), (bearing + 10, cy + 30), "c")
    f.poly([(x_shank, cy - d2), (105, cy - d2), (105, cy + d2), (x_shank, cy + d2)])
    for x in range(70, 105, 4):
        f.add(line=[pt((x, cy - d2)), pt((x + 2, cy + d2))])
    f.add(box=[pt((head[0][0] if kind != "button" else 10, cy - 6)), pt((head[0][0] + 7 if kind != "button" else 17, cy + 6))], fill=False, dashed=True)
    f.add(line=[pt((4, cy)), pt((110, cy))], dashed=True)
    left = min(p[0] for p in head)
    f.dim((left, cy - r_head - (2 if kind == "button" else 0)), (bearing, cy - r_head - (2 if kind == "button" else 0)), 6, "k")

    f.dim((105, cy - d2), (105, cy + d2), 6, "d")
    f.dim((70, cy + d2), (105, cy + d2), -(r_head - d2 + 6), "b")
    f.dim((52, cy - d2), (52, cy + d2), 0, "ds")
    if "collar" in t:
        f.leader((bearing + 1.2, cy - 19), (bearing + 12, cy - 27), "dc")
    f.leader((left + 5, cy + 4), (left + 14, cy + 32), "t")
    if kind == "countersunk" and f.name("α"):
        # The countersink's angle, about the cone's apex on the axis.
        apex = (12 + 16 * (r_head / (r_head - d2)), cy)
        f.add(arc=pt(apex), radius=apex[0] - 4, **{"from": 152, "to": 208}, label="α")
    # End view: the head and its hexagon socket.
    c = (140, cy)
    f.add(disc=pt(c), radius=r_head)
    f.dim((c[0] - r_head, c[1] + r_head), (c[0] + r_head, c[1] + r_head), -6, "dk")
    f.poly(hexagon(c, 7), fill=False)
    f.leader((c[0] + 6, c[1] - 2), (c[0] + 16, c[1] - 26), "s")
    return f"socket screw ({kind} head)"


def washer(f):
    """A plain washer: side view and face view."""
    f.width = 130
    cy = 50
    f.poly([(22, cy - 34), (28, cy - 34), (28, cy + 34), (22, cy + 34)])
    f.add(line=[pt((22, cy - 14)), pt((28, cy - 14))], dashed=True)
    f.add(line=[pt((22, cy + 14)), pt((28, cy + 14))], dashed=True)
    f.dim((22, cy - 34), (28, cy - 34), 6, "h")
    c = (90, cy)
    f.add(disc=pt(c), radius=34, inner=14)
    f.dim((c[0] - 34, c[1] + 34), (c[0] + 34, c[1] + 34), -7, "d2", "d_2")
    f.dim((c[0] - 14, c[1]), (c[0] + 14, c[1]), 0, "d1", "d_1")
    return "washer"


def bolted_joint(f):
    """A bolt through two plates with a nut: preload, loads, bearing and hole diameters."""
    f.width = 150
    cy = 50
    f.poly([(30, 20), (52, 20), (52, 80), (30, 80)])
    f.poly([(52, 20), (74, 20), (74, 80), (52, 80)])
    f.add(line=[pt((30, cy - 9)), pt((74, cy - 9))], dashed=True)
    f.add(line=[pt((30, cy + 9)), pt((74, cy + 9))], dashed=True)
    f.poly([(18, cy - 16), (30, cy - 16), (30, cy + 16), (18, cy + 16)])
    f.poly([(74, cy - 16), (86, cy - 16), (86, cy + 16), (74, cy + 16)])
    f.poly([(30, cy - 7), (98, cy - 7), (98, cy + 7), (30, cy + 7)], fill=False, dashed=True)
    for x in range(78, 98, 4):
        f.add(line=[pt((x, cy - 7)), pt((x + 2, cy + 7))])
    f.add(line=[pt((10, cy)), pt((104, cy))], dashed=True)
    f.dim((98, cy - 7), (98, cy + 7), 6, "d", "d_b")
    f.dim((78, cy + 7), (82, cy + 7), -(16 - 7 + 5), "P")
    f.dim((18, cy + 16), (18, cy - 16), 5, "d_W", "d_w")
    f.dim((52, cy - 9), (52, cy + 9), 0, "d_h", "d_ha")
    f.dim((30, 80), (74, 80), -7, "l_K", "l_k")
    if f.name("F_Amax", "F_A", "T_u", "P_tL"):
        f.add(arrow=[pt((2, cy)), pt((-14, cy))], label=f.name("F_Amax", "F_A", "T_u", "P_tL"))
        f.add(arrow=[pt((110, cy)), pt((126, cy))])
    if f.name("F_Q", "V_u"):
        f.add(arrow=[pt((41, 98)), pt((41, 84))], label=f.name("F_Q", "V_u"))
        f.add(arrow=[pt((63, 2)), pt((63, 16))])
    if f.name("F_M"):
        f.add(note=pt((52, 8)), label="F_M")
    return "bolted joint"


def bolt_group(f):
    """A bolt pattern: the bolts, the group's centroid, the load and its offsets."""
    f.width = 140
    xs, ys = (30, 55, 80), (30, 60)
    for x in xs:
        for y in ys:
            f.add(disc=pt((x, y)), radius=4)
    c = (55, 45)
    f.add(line=[pt((18, c[1])), pt((96, c[1]))], dashed=True)
    f.add(line=[pt((c[0], 18)), pt((c[0], 76))], dashed=True)
    f.add(marker=pt(c), text="centroid")
    f.leader((84, 30), (94, 22), "d_b")
    at = (120, 45)
    if f.name("F_y"):
        f.add(arrow=[pt((at[0], 20)), pt(at)], label="F_y")
        f.dim((c[0], 96), (at[0], 96), 0, "a_x")
    if f.name("F_x"):
        f.add(arrow=[pt((at[0] - 20, at[1] + 18)), pt((at[0], at[1] + 18))], label="F_x")
    if f.name("M_z"):
        f.add(arc=pt(c), radius=30, **{"from": 215, "to": 325}, head=True, label="M_z")
    if f.name("P_g"):
        f.add(marker=pt((at[0] - 15, 25)), label="P_g")
        f.dim((c[0], 92), (at[0] - 15, 92), -1, "p_x")
        f.dim((132, c[1]), (132, 25), 0, "p_y")
    f.dim((55, 10), (80, 10), 0, "x_b")
    f.dim((12, 45), (12, 30), 0, "y_b")
    return "bolt group"


def weld_group(f):
    """A weld group treated as lines: a rectangle's sides or a circle, the load and its offset."""
    f.width = 150
    if "circle" in f.title.lower():
        c = (55, 50)
        f.add(disc=pt(c), radius=28, fill=False, accent=True)
        f.dim((c[0] - 28, 90), (c[0] + 28, 90), 0, "d")
    else:
        x0, x1, y0, y1 = 30, 80, 20, 80
        f.add(box=[pt((x0, y0)), pt((x1, y1))], fill=False, dashed=True)
        for a, b in [((x0, y0), (x1, y0)), ((x0, y1), (x1, y1)), ((x0, y0), (x0, y1)), ((x1, y0), (x1, y1))]:
            f.add(line=[pt(a), pt(b)], accent=True)
        f.dim((x0, y0), (x1, y0), 7, "b")
        f.dim((x0, y1), (x0, y0), 8, "d")
        f.add(note=pt((55, y0 + 7)), text="top")
        f.add(note=pt((55, y1 - 7)), text="bottom")
    c = (55, 50)
    f.add(marker=pt(c), text="centroid")
    f.add(arrow=[pt((125, 18)), pt((125, 48))], label="V")
    f.dim((c[0], 96), (125, 96), 0, "e_V")
    f.leader((80 if "circle" not in f.title.lower() else 75, 30), (96, 24), "w")
    return "weld group"


def fillet_weld(f):
    """A fillet-welded T joint in section: the legs, the throat and the load."""
    f.poly([(10, 60), (100, 60), (100, 74), (10, 74)])
    f.poly([(46, 14), (56, 14), (56, 60), (46, 60)])
    f.poly([(46, 60), (34, 60), (46, 48)], accent=True)
    f.poly([(56, 60), (68, 60), (56, 48)], accent=True)
    f.dim((56, 60), (68, 60), -20, "w")
    f.add(line=[pt((56, 60)), pt((62, 54))])
    f.add(note=pt((82, 48)), text="throat")
    f.add(line=[pt((62, 54)), pt((74, 48))])
    f.leader((46, 30), (34, 24), "t_p", "t")
    load = f.name("F", "P_r", "F_a")
    if load:
        f.add(arrow=[pt((51, 12)), pt((51, -6))], label=load)
    if f.name("θ"):
        f.add(arc=pt((51, 14)), radius=12, **{"from": 90, "to": 50}, head=True, label="θ")
    if f.name("L", "l"):
        f.add(note=pt((25, 88)), text="weld length " + f.name("L", "l") + " along the joint")
    return "fillet weld"


def intermittent_weld(f):
    """Intermittent fillet welds along a joint: segment length and pitch."""
    f.width = 140
    f.add(box=[pt((8, 40)), pt((132, 60))])
    for x in (14, 54, 94):
        f.add(box=[pt((x, 36)), pt((x + 22, 40))], accent=True)
    f.dim((14, 36), (36, 36), 6, "l_i")
    f.dim((14, 60), (54, 60), -7, "p")
    return "intermittent weld"


def groove_weld(f):
    """A groove weld: a complete-penetration butt joint, or a flare groove against a round bar."""
    if "flare" in f.title.lower():
        f.add(box=[pt((10, 55)), pt((100, 70))])
        f.add(disc=pt((55, 34)), radius=20)
        f.poly([(35, 55), (42, 55), (37, 45)], accent=True)
        f.poly([(75, 55), (68, 55), (73, 45)], accent=True)
        f.leader((55 + 14, 34 - 14), (86, 14), "R")
        f.leader((38, 52), (20, 44), "u", "n_f")
    else:
        f.poly([(10, 40), (50, 40), (54, 60), (10, 60)])
        f.poly([(60, 40), (100, 40), (100, 60), (56, 60)])
        f.poly([(50, 40), (60, 40), (56, 60), (54, 60)], accent=True)
        f.dim((100, 40), (100, 60), 6, "t")
        f.add(note=pt((55, 30)), text="complete penetration")
    if f.name("P_r"):
        f.add(arrow=[pt((14, 85)), pt((-4, 85))], label="P_r")
        f.add(arrow=[pt((96, 85)), pt((114, 85))])
    return "groove weld"


def base_plate(f):
    """A column base plate in plan: the plate and the column's outline."""
    x0, x1, y0, y1 = 20, 90, 10, 90
    f.add(box=[pt((x0, y0)), pt((x1, y1))])
    cx, cy, d, bf, tf = 55, 50, 46, 34, 5
    f.poly([(cx - bf / 2, cy - d / 2), (cx + bf / 2, cy - d / 2), (cx + bf / 2, cy - d / 2 + tf), (cx + 2, cy - d / 2 + tf),
            (cx + 2, cy + d / 2 - tf), (cx + bf / 2, cy + d / 2 - tf), (cx + bf / 2, cy + d / 2), (cx - bf / 2, cy + d / 2),
            (cx - bf / 2, cy + d / 2 - tf), (cx - 2, cy + d / 2 - tf), (cx - 2, cy - d / 2 + tf), (cx - bf / 2, cy - d / 2 + tf)], accent=True)
    f.dim((x1, y0), (x1, y1), 8, "N")
    f.dim((x0, y0), (x1, y0), 6, "B")
    f.dim((cx - bf / 2, cy + d / 2), (cx - bf / 2, cy - d / 2), 6, "d")
    f.dim((cx - bf / 2, cy + d / 2), (cx + bf / 2, cy + d / 2), -6, "b_f")
    return "base plate"


def bolted_plate(f):
    """A plate in tension bolted in rows: spacing, gauge, end and edge distances."""
    f.width = 140
    f.add(box=[pt((10, 20)), pt((110, 80))])
    for x in (40, 65, 90):
        for y in (38, 62):
            f.add(disc=pt((x, y)), radius=4)
    f.dim((40, 20), (65, 20), 6, "s")
    f.dim((90, 20), (110, 20), 6, "l_e")
    f.dim((110, 62), (110, 38), -6, "g")
    f.dim((110, 80), (110, 62), -6, "e_g")
    f.leader((43, 62), (30, 92), "d_b")
    f.add(arrow=[pt((118, 50)), pt((136, 50))], label="P_r")
    return "bolted plate"


FAMILIES = [
    (r"\.aisc\.(w|m|s|hp)$|\.en\.(hd|he.*|hl|hp|ipe.*|ipn|ub|uc)$|\.adm\.table(8|9|11|12|13)$|geometry\.sections\.iSection$", i_section),
    (r"\.aisc\.(c|mc)$|\.en\.(pfc|upe|upn)$|\.adm\.table[4-7]$", channel),
    (r"\.aisc\.l$|\.en\.(l|lu)$|\.adm\.table1[4-7]$", angle),
    (r"\.aisc\.(wt|mt|st)$|\.adm\.table18$", tee),
    (r"\.aisc\.2l$", double_angle),
    (r"\.aisc\.hss$|\.adm\.table2[34]$|geometry\.sections\.rectangularTube$", rect_tube),
    (r"\.aisc\.(hssRound|pipe)$|\.adm\.table2[12]$", round_tube),
    (r"\.adm\.table20$", zee),
    (r"\.sfia\.(structuralStuds|nonStructuralStuds|tracks|uChannels)$", lipped_channel),
    (r"\.sfia\.hatFurringChannels$", hat),
    (r"\.tables\.pipe\.", round_tube),
    (r"\.tables\.iso\.(hexBolt|heavyHexBolt)$", hex_bolt),
    (r"\.tables\.iso\.(hexNut|thinNut|heavyHexNut)$", hex_nut),
    (r"\.tables\.(iso|din)\.\w*(CapScrew)$", socket_screw),
    (r"\.tables\.iso\.washer", washer),
    (r"mechanical\.(boltTorque\.simple|vdi2230\.preloadChecks)$|structural\.bolts\.shearTension$", bolted_joint),
    (r"mechanical\.boltGroups\.", bolt_group),
    (r"mechanical\.weldGroup\.", weld_group),
    (r"mechanical\.weldCapacity\.|structural\.welds\.filletStrength$", fillet_weld),
    (r"mechanical\.intermittentWelds\.", intermittent_weld),
    (r"structural\.grooveWelds\.", groove_weld),
    (r"structural\.basePlates\.", base_plate),
    (r"structural\.boltedPlate\.", bolted_plate),
]


def names_of(m):
    names = list(m.get("inputs", [])) + list(m.get("outputs", []))
    for c in m.get("table", {}).get("columns", []):
        names += [c["symbol"], c["var"]]
    return set(names)


def main():
    force = "--force" in sys.argv
    picks = [a for a in sys.argv[1:] if not a.startswith("--")]
    paths = sorted(ROOT.glob("templates/**/*.cruncha.md"))
    written = kept = 0
    for path in paths:
        rel = str(path.relative_to(ROOT))
        text = path.read_text()
        _, front, body = text.split("+++", 2)
        m = tomllib.loads(front)
        if picks and not any(p == m["id"] or rel.startswith(p) or rel.startswith("templates/" + p) for p in picks):
            continue
        draw = next((fn for pat, fn in FAMILIES if re.search(pat, m["id"])), None)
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
