# SPDX-License-Identifier: GPL-3.0-or-later
"""Sections (ADR-0049 §5, section 1): I-sections, channels, angles, tees, tubes, pipe, cold-formed."""

import math

from .base import Fig, arc_points, num, pt  # noqa: F401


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
]
