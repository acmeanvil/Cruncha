# SPDX-License-Identifier: GPL-3.0-or-later
"""Structures (ADR-0049 §5): beams with their supports and loads, columns, unbraced segments,
plates in buckling, frames, built-up sections, tension members, building loads and wind."""

import math

from .base import Fig, arc_points, num, pt  # noqa: F401


# ---- Pieces


def load(f, tail, head, *choices, note_at=None):
    """A load arrow, its name beside the tail (an arrow's own label sits past its head, which
    is where the part is); drawn unlabelled when the template has no name for it."""
    f.add(arrow=[pt(tail), pt(head)])
    n = f.name(*choices) if choices else None
    if n:
        if note_at is None:
            dx, dy = tail[0] - head[0], tail[1] - head[1]
            d = math.hypot(dx, dy) or 1
            note_at = (tail[0] + dx / d * 4.5, tail[1] + dy / d * 4.5)
        f.add(note=pt(note_at), label=n)
    return n


def pin(f, x, y, down=True):
    """A pinned support under (or over) the point (x, y)."""
    s = 1 if down else -1
    f.poly([(x, y), (x - 5, y + 7 * s), (x + 5, y + 7 * s)])
    f.add(ground=[pt((x - 8, y + 7 * s)), pt((x + 8, y + 7 * s))], **({} if down else {"side": "above"}))


def roller(f, x, y):
    f.poly([(x, y), (x - 5, y + 6), (x + 5, y + 6)])
    for dx in (-3, 3):
        f.add(disc=pt((x + dx, y + 7.3)), radius=1.3, fill=False)
    f.add(ground=[pt((x - 8, y + 8.6)), pt((x + 8, y + 8.6))])


def wall(f, x, y0, y1, side):
    f.add(ground=[pt((x, y0)), pt((x, y1))], side=side)


def moment(f, c, r, a0, a1, *choices):
    n = f.name(*choices) if choices else None
    kw = {"label": n} if n else {}
    f.add(arc=pt(c), radius=r, **{"from": a0, "to": a1}, head=True, **kw)
    return n


def curve(f, fn, x0, x1, n=24, **kw):
    """A dashed curve y = fn(x) (a deflected shape or a diagram)."""
    f.poly([(x0 + (x1 - x0) * k / n, fn(x0 + (x1 - x0) * k / n)) for k in range(n + 1)], open=True, **kw)


def i_small(f, cx, cy, h, b, tf, tw, bb=None, tfb=None):
    """A small I-section (unequal flanges when bb, tfb are given)."""
    bb, tfb = bb or b, tfb or tf
    y0, y1 = cy - h / 2, cy + h / 2
    f.poly([(cx - b / 2, y0), (cx + b / 2, y0), (cx + b / 2, y0 + tf), (cx + tw / 2, y0 + tf), (cx + tw / 2, y1 - tfb),
            (cx + bb / 2, y1 - tfb), (cx + bb / 2, y1), (cx - bb / 2, y1), (cx - bb / 2, y1 - tfb), (cx - tw / 2, y1 - tfb),
            (cx - tw / 2, y0 + tf), (cx - b / 2, y0 + tf)])


# ---- Beams


def beam(f, kind, loading):
    """A beam on its supports (cantilever, simple, propped, fixed or two spans) with its load,
    reactions, end moments and the deflected shape."""
    f.width = 160
    xa, xb, y = 20, 140, 50
    two = kind == "two"
    xm_ = 80
    f.add(box=[pt((xa, y - 2)), pt((xb, y + 2))])
    # Supports.
    if kind == "cantilever":
        wall(f, xa, y - 12, y + 12, "left")
    elif kind == "fixed":
        wall(f, xa, y - 12, y + 12, "left")
        wall(f, xb, y - 12, y + 12, "right")
    elif kind == "propped":
        pin(f, xa, y + 2)
        wall(f, xb, y - 12, y + 12, "right")
    else:
        pin(f, xa, y + 2)
        if two:
            roller(f, xm_, y + 2)
        roller(f, xb, y + 2)
    # Loads.
    point = loading == "point"
    top = 16
    if point:
        xp = xa + (80 if kind == "cantilever" else 42)
        load(f, (xp, 24), (xp, y - 2.5), "P", note_at=(xp + 5, 26))
        f.dim((xa, top), (xp, top), 0, "a")
    elif loading == "triangular":
        f.add(line=[pt((xa, y - 2)), pt((xb, 26))])
        for k in range(1, 7):
            x = xa + (xb - xa) * k / 6
            f.add(arrow=[pt((x, y - 2 - (y - 2 - 26) * k / 6)), pt((x, y - 2.5))])
        f.add(note=pt((xb + 6, 26)), label="w")
    else:
        f.add(line=[pt((xa, 30)), pt((xb, 30))])
        for k in range(0, 9):
            x = xa + 2 + (xb - xa - 4) * k / 8
            f.add(arrow=[pt((x, 30)), pt((x, y - 2.5))])
        f.add(note=pt(((xa + xb) / 2, 25)), label="w")
    if two:
        f.dim((xa, 8), (xm_, 8), 0, "L")
        f.dim((xm_, 8), (xb, 8), 0, "L")
    else:
        f.dim((xa, 8), (xb, 8), 0, "L")
    # Reactions: upward, below the supports.
    ry0, ry1 = 86, 64
    if kind == "cantilever":
        load(f, (xa + 1.5, ry0), (xa + 1.5, y + 2.5), "R_A", "R", note_at=(xa + 8, 82))
        moment(f, (xa, y), 13, -62, -10, "M_A")
    else:
        load(f, (xa, ry0), (xa, ry1 if kind != "fixed" else y + 2.5), "R_A", "R", note_at=(xa + 7, 82))
        load(f, (xb, ry0), (xb, ry1 if kind == "simple" or two else y + 2.5), *(("R_A",) if two else ("R_B", "R")), note_at=(xb - 7, 82))
        if two:
            load(f, (xm_, ry0), (xm_, ry1), "R_B", note_at=(xm_ + 7, 82))
            # The outer reactions are both R_A.
        if kind == "fixed":
            moment(f, (xa, y), 13, -62, -10, "M_A")
        if kind in ("fixed", "propped"):
            moment(f, (xb, y), 12, 260, 195, "M_B")
    # The deflected shape and where the deflection is largest.
    L = xb - xa
    if kind == "cantilever":
        def dy(x):
            s = (x - xa) / L
            return y + 14 * s * s * (3 - s) / 2
        xm, ym = xb, dy(xb)
        curve(f, dy, xa, xb, dashed=True)
        if point and f.name("y_P"):
            f.marker((xp, dy(xp)), "y_P")
        f.marker((xm, ym), "y_tip", "y_max")
    elif two:
        def dy(x):
            s = ((x - xa) % 60) / 60
            s = s if x < xm_ else 1 - s
            return y + 16 * 27 / 4 * s * (1 - s) * (1 - s)
        curve(f, dy, xa, xm_, 16, dashed=True)
        curve(f, dy, xm_, xb, 16, dashed=True)
        xm = xa + 60 * 0.42
        ym = dy(xm)
        f.marker((xm, ym), "y_max")
    else:
        def dy(x):
            s = (x - xa) / L
            shape = {"simple": 4 * s * (1 - s), "propped": 27 / 4 * s * (1 - s) ** 2, "fixed": 16 * (s * (1 - s)) ** 2}[kind]
            return y + 16 * shape
        curve(f, dy, xa, xb, dashed=True)
        xs = [xa + L * k / 200 for k in range(201)]
        xm = max(xs, key=dy)
        ym = dy(xm)
        if point and f.name("y_P") and abs(xp - xm) > 20:
            f.marker((xp, dy(xp)), "y_P")
        f.marker((xm, ym), "y_max")
    if f.name("x_m") and xm - xa > 12 and xm < xb - 1:
        f.add(line=[pt((xm, ym + 2)), pt((xm, 95))], dashed=True)
        f.dim((xa, 93), (xm, 93), 0, "x_m")
    return f"beam ({kind})"


# ---- Columns


def column(f, i):
    """A pin-ended column under its axial load, its effective lengths, and its section."""
    f.width = 130
    cx, y0, y1 = 45, 22, 84
    secant = i == "secant"
    f.add(box=[pt((cx - 3, y0)), pt((cx + 3, y1))])
    f.add(line=[pt((cx, 14)), pt((cx, 94))], dashed=True)
    pin(f, cx, y1)
    if secant:
        f.add(box=[pt((cx - 8, y0 - 3)), pt((cx + 12, y0))])
        e = 9
        load(f, (cx + e, 0), (cx + e, y0 - 3.5), "P", note_at=(cx + e + 6, 4))
        f.dim((cx, 10), (cx + e, 10), 0, "e_P")
        f.poly([(cx + 9 * math.sin(math.pi * k / 20), y0 + (y1 - y0) * k / 20) for k in range(21)], open=True, dashed=True)
        f.dim((cx - 3, y1), (cx - 3, y0), 12, "L_e")
        # The section, bending about the vertical axis: c to the compressed face.
        sx, sy = 98, 50
        f.add(box=[pt((sx - 12, sy - 16)), pt((sx + 12, sy + 16))])
        f.add(line=[pt((sx, sy - 22)), pt((sx, sy + 22))], dashed=True)
        f.dim((sx, sy + 16), (sx + 12, sy + 16), -6, "c")
        f.add(note=pt((sx, 14)), text="section")
        return "column (eccentric load)"
    load(f, (cx, 0), (cx, y0 - 0.5), "P", "P_u", note_at=(cx + 6, 4))
    f.add(disc=pt((cx, y0)), radius=1.6, fill=False)
    f.dim((cx + 3, y0), (cx + 3, y1), 10, "L_cx", "L", "l_e", "L_e")
    f.dim((cx - 3, y1), (cx - 3, y0), 10, "L_cy")
    if i == "plain":
        f.width = 90
    sx, sy = 100, 50
    if "IBeam" in i:
        i_small(f, sx, sy, 36, 26, 4, 3)
        f.axes(sx, sy, sx - 20, sx + 20, sy - 24, sy + 24)
        f.leader((sx + 10, sy - 18 + 2), (sx + 16, sy - 28), "t_f")
        f.leader((sx + 1.5, sy + 8), (sx + 14, sy + 8), "t_w")
    elif "RoundTube" in i:
        f.add(disc=pt((sx, sy)), radius=16, inner=13)
        f.axes(sx, sy, sx - 22, sx + 22, sy - 22, sy + 22)
    elif "RectHSS" in i:
        f.poly([(sx - 13, sy - 18), (sx + 13, sy - 18), (sx + 13, sy + 18), (sx - 13, sy + 18)],
               hole=[pt(p) for p in [(sx - 10, sy - 15), (sx + 10, sy - 15), (sx + 10, sy + 15), (sx - 10, sy + 15)]])
        f.axes(sx, sy, sx - 20, sx + 20, sy - 24, sy + 24)
        f.leader((sx + 11.5, sy + 10), (sx + 18, sy + 30), "t")
    return "column"


def alignment(f):
    """A column between two joints, A at the top and B at the bottom, with the beams and
    columns framing into each: the ratios G_A and G_B."""
    f.width = 120
    for yj in (25, 75):
        f.add(box=[pt((20, yj - 2)), pt((100, yj + 2))])
    f.add(box=[pt((57, 25)), pt((63, 75))])
    f.add(box=[pt((57, 5)), pt((63, 23))], dashed=True, fill=False)
    f.add(box=[pt((57, 77)), pt((63, 95))], dashed=True, fill=False)
    f.leader((60, 25), (78, 12), "G_A")
    f.leader((60, 75), (78, 88), "G_B")
    f.add(note=pt((78, 50)), text="column")
    f.add(note=pt((32, 32)), text="beam")
    return "column joints"


# ---- Unbraced segments in bending


def segment(f, i):
    """An unbraced length of a beam bent by end moments, braced at each end, and its section."""
    web_only = i == "web"
    sx, sy = (55, 50) if web_only else (165, 50)
    f.width = 110 if web_only else 190
    if not web_only:
        x0, x1 = 25, 125
        f.add(box=[pt((x0, 40)), pt((x1, 60))])
        if i != "bar":
            f.add(line=[pt((x0, 44)), pt((x1, 44))])
            f.add(line=[pt((x0, 56)), pt((x1, 56))])
        for x in (x0, x1):
            pin(f, x, 60)
        f.dim((x0, 84), (x1, 84), 0, "L_b")
        m = ("M_cr", "M_u", "M_r")
        moment(f, (x0, 50), 12, 240, 120, *m)
        moment(f, (x1, 50), 12, -60, 60)
    if i == "bar":
        f.add(box=[pt((sx - 5, sy - 22)), pt((sx + 5, sy + 22))])
        f.dim((sx + 5, sy - 22), (sx + 5, sy + 22), 7, "d")
        f.dim((sx - 5, sy + 22), (sx + 5, sy + 22), -6, "t")
        return "unbraced segment (bar)"
    h, b, tf, tw = 44, 26, 4, 3
    i_small(f, sx, sy, h, b, tf, tw)
    f.add(line=[pt((sx - b / 2 - 4, sy)), pt((sx + (2 if f.name("g_0") else b / 2 + 4), sy))], dashed=True)
    f.dim((sx + b / 2, sy - h / 2), (sx + b / 2, sy + h / 2), 6, "d")
    f.dim((sx + b / 2, sy - h / 2 + tf / 2), (sx + b / 2, sy + h / 2 - tf / 2), 6, "h_o")
    f.leader((sx + 10, sy - h / 2 + 2), (sx + 18, sy - h / 2 - 8), "t_f")
    f.leader((sx + 1.5, sy + 10), (sx + 12, sy + 10), "t_w")
    if f.name("g_0"):
        f.add(arrow=[pt((sx, 4)), pt((sx, sy - h / 2 - 0.5))])
        f.add(marker=pt((sx, sy)), text="shear centre")
        f.dim((sx - b / 2 - 6, sy), (sx - b / 2 - 6, sy - h / 2), 0, "g_0")
    if web_only:
        load(f, (20, 30), (20, 70), "V_u", note_at=(20, 25))
        f.add(note=pt((55, 92)), text="shear in the web")
    return "unbraced segment"


def moment_gradient(f):
    """A braced segment and its moment diagram: the moments at the quarter points and the largest."""
    f.width = 160
    x0, x1, base = 20, 130, 88
    f.add(box=[pt((x0, 18)), pt((x1, 22))])
    for x in (x0, x1):
        pin(f, x, 22)
    def m(x):
        s = (x - x0) / (x1 - x0)
        return 2.4 * s * (1 - s) + 0.8 * s
    peak = max(m(x0 + (x1 - x0) * k / 300) for k in range(301))
    sc = 44 / peak
    ycur = lambda x: base - sc * m(x)  # noqa: E731
    f.add(line=[pt((x0, base)), pt((x1, base))])
    curve(f, ycur, x0, x1, 30)
    f.add(line=[pt((x1, base)), pt((x1, ycur(x1)))])
    for k, n in ((1, "M_A"), (2, "M_B"), (3, "M_C")):
        x = x0 + (x1 - x0) * k / 4
        f.dim((x, base), (x, ycur(x)), 0, n)
    xp = max((x0 + (x1 - x0) * k / 300 for k in range(301)), key=m)
    f.add(line=[pt((xp, ycur(xp))), pt((x1 + 14, ycur(xp)))], dashed=True)
    f.add(line=[pt((x1, base)), pt((x1 + 14, base))], dashed=True)
    f.dim((x1 + 12, ycur(xp)), (x1 + 12, base), 0, "M_max")
    return "moment gradient"


# ---- Plates


def plate(f, mode):
    shear = mode == "shear"
    """A rectangular plate a × b under compression on its loaded edges, or shear on all four."""
    f.width = 150
    x0, x1, y0, y1 = 40, 120, 25, 75
    f.add(box=[pt((x0, y0)), pt((x1, y1))])
    if shear:
        f.add(arrow=[pt((55, 18)), pt((105, 18))])
        f.add(arrow=[pt((105, 82)), pt((55, 82))])
        f.add(arrow=[pt((127, 68)), pt((127, 32))])
        f.add(arrow=[pt((33, 32)), pt((33, 68))])
        if f.name("τ_cr"):
            f.add(note=pt((80, 13)), label="τ_cr")
        f.dim((x0, y1), (x0, y0), 16, "b")
        f.dim((x0, y1), (x1, y1), -14, "a")
    else:
        for yy in (30, 40, 50, 60, 70):
            f.add(arrow=[pt((22, yy)), pt((x0 - 1, yy))])
            f.add(arrow=[pt((x1 + 18, yy)), pt((x1 + 1, yy))])
        if f.name("σ_cr"):
            f.add(note=pt((x1 + 10, 81)), label="σ_cr")
        f.dim((x0, y0), (x1, y0), 7, "a")
        f.dim((14, y1), (14, y0), 0, "b")
        if mode == "ss":
            f.add(note=pt((80, 96)), text="all four edges simply supported")
    if shear:
        f.leader((x1 - 4, y0), (x1 + 4, 10), "t")
    else:
        f.leader((x0 + 14, y1), (x0 + 6, 86), "t")
    return "plate"


# ---- Frames and sections


def portal(f, fixed):
    """A one-bay portal frame with fixed or pinned bases: the load on the beam, the lateral load,
    the reactions, the corner moments and the drift."""
    f.width = 175
    xa, xd, yb, base = 40, 130, 24, 83
    col_bot = base if fixed else base - 7
    f.add(box=[pt((xa - 2, yb - 2)), pt((xd + 2, yb + 2))])
    f.add(box=[pt((xa - 2, yb - 2)), pt((xa + 2, col_bot))])
    f.add(box=[pt((xd - 2, yb - 2)), pt((xd + 2, col_bot))])
    for x in (xa, xd):
        if fixed:
            f.add(ground=[pt((x - 9, base)), pt((x + 9, base))])
        else:
            pin(f, x, col_bot)
    f.add(line=[pt((xa, 9)), pt((xd, 9))])
    for k in range(9):
        x = xa + 3 + (xd - xa - 6) * k / 8
        f.add(arrow=[pt((x, 9)), pt((x, yb - 2.5))])
    f.add(note=pt(((xa + xd) / 2, 4.5)), label="w")
    load(f, (10, yb), (xa - 2.5, yb), "P", note_at=(6, yb))
    f.add(line=[pt((xd, base)), pt((xd + 10, yb))], dashed=True)
    f.dim((xd, 14), (xd + 10, 14), 0, "Δ")
    f.dim((xa, 52), (xd, 52), 0, "L")
    f.dim((xd, yb), (xd, base), 35, "h")
    load(f, (xa, 100), (xa, base + 4), "V_A", note_at=(xa + 7, 97))
    load(f, (xd, 100), (xd, base + 4), "V_D", note_at=(xd + 7, 97))
    load(f, (xa + 16, base - 4), (xa + 2.5, base - 4), "H_A", note_at=(xa + 21, base - 4))
    load(f, (xd + 18, base - 4), (xd + 2.5, base - 4), "H_D", note_at=(xd + 23, base - 4))
    if fixed:
        moment(f, (xa, base), 10, 100, 165, "M_A")
        moment(f, (xd, base), 10, 80, 15, "M_D")
    for c, a0, a1, n in (((xa, yb), 0, -90, "M_B"), ((xd, yb), 180, 270, "M_C")):
        if f.name(n):
            f.add(arc=pt(c), radius=9, **{"from": a0, "to": a1}, label=n)
    f.leader(((xa + xd) / 2, yb + 2), ((xa + xd) / 2 - 6, 36), "M_mid")
    f.leader((100, yb + 2), (100, 40), "I_b")
    f.leader((xd - 2, 66), (xd - 12, 66), "I_c")
    return "portal frame"


def built_up(f):
    """A section built from rectangles, each placed by its centre's x and y from a datum."""
    f.width = 115
    f.add(line=[pt((16, 92)), pt((104, 92))])
    f.add(line=[pt((16, 92)), pt((16, 8))])
    f.add(note=pt((24, 96)), text="datum")
    f.add(box=[pt((30, 15)), pt((90, 20))])
    f.add(box=[pt((58, 20)), pt((62, 82))])
    f.add(box=[pt((30, 82)), pt((90, 87))])
    f.dim((30, 15), (90, 15), 6, "b")
    f.dim((62, 20), (62, 82), 10, "h")
    f.dim((16, 40), (60, 40), 0, "x")
    f.add(line=[pt((90, 17.5)), pt((102, 17.5))], dashed=True)
    f.dim((100, 92), (100, 17.5), 0, "y")
    if f.name("y_c"):
        yc = 51.5
        f.add(line=[pt((22, yc)), pt((57, yc))], dashed=True)
        f.dim((24, 92), (24, yc), 0, "y_c")
    return "built-up section"


def unequal_i(f):
    """An I-section with a wider top flange: its dimensions and centroid."""
    f.width = 125
    cx, y0, y1 = 62, 15, 85
    bt, tt, bb, tb, tw = 64, 6, 38, 8, 4
    i_small(f, cx, (y0 + y1) / 2, y1 - y0, bt, tt, tw, bb, tb)
    yc = 40
    f.add(line=[pt((cx - bt / 2 - 4, yc)), pt((cx + bt / 2 + 6, yc))], dashed=True)
    f.add(line=[pt((cx, y0 - 6)), pt((cx, y1 + 6))], dashed=True)
    f.dim((cx + bt / 2, y0), (cx + bt / 2, y1), 9, "d")
    f.dim((cx - bt / 2, y0), (cx + bt / 2, y0), 6, "b_ft")
    f.dim((cx - bt / 2, y0 + tt), (cx - bt / 2, y0), 6, "t_ft")
    f.dim((cx - bb / 2, y1), (cx + bb / 2, y1), -6, "b_fb")
    f.dim((cx - bb / 2, y1), (cx - bb / 2, y1 - tb), 6, "t_fb")
    f.leader((cx + tw / 2, 62), (cx + 14, 62), "t_w")
    f.dim((cx - bt / 2 - 12, y1), (cx - bt / 2 - 12, yc), 0, "y_c")
    f.add(line=[pt((cx - bt / 2 - 14, y1)), pt((cx - bb / 2, y1))], dashed=True)
    return "I-section, unequal flanges"


# ---- Tension members


def tension(f, i):
    """A bar, rod or cable in tension between its ends: its length, the tension, the elongation
    or the first mode of vibration."""
    f.width = 160
    if i == "elongation":
        x0, x1 = 20, 112
        wall(f, x0, 36, 64, "left")
        f.add(box=[pt((x0, 46)), pt((x1, 54))])
        f.add(box=[pt((x1, 46)), pt((x1 + 10, 54))], dashed=True, fill=False)
        f.dim((x0, 46), (x1, 46), 8, "L")
        f.dim((x1, 54), (x1 + 10, 54), -7, "δ")
        f.add(arrow=[pt((x1 + 13, 50)), pt((x1 + 32, 50))], label="T")
        return "tension bar"
    clamped = i == "clamped"
    x0, x1, y = 25, 125, 50
    if clamped:
        wall(f, x0, 38, 62, "left")
        wall(f, x1, 38, 62, "right")
        shape = lambda s: 1 - math.cos(2 * math.pi * s)  # noqa: E731
    else:
        pin(f, x0, y)
        pin(f, x1, y)
        shape = lambda s: 2 * math.sin(math.pi * s)  # noqa: E731
    f.add(line=[pt((x0, y)), pt((x1, y))])
    f.poly([(x0 + (x1 - x0) * k / 30, y - 7 * shape(k / 30)) for k in range(31)], open=True, dashed=True)
    f.add(note=pt((75, 30)), text="first mode")
    if not clamped:
        f.add(arrow=[pt((x0 - 2, y - 8)), pt((x0 - 18, y - 8))])
    t = f.name("T", "T_c")
    if clamped:
        f.leader((x1 - 20, y), (x1 - 10, y + 10), "T_c")
    else:
        f.add(arrow=[pt((x1 + 2, y - 8)), pt((x1 + 20, y - 8))], **({"label": t} if t else {}))
    f.dim((x0, 74), (x1, 74), 0, "L")
    return "tensioned member"


# ---- Building loads


def building(f, x0, x1, top, ground, floors=0):
    f.add(box=[pt((x0, top)), pt((x1, ground))], fill=False)
    for k in range(1, floors):
        yy = ground - (ground - top) * k / floors
        f.add(line=[pt((x0, yy)), pt((x1, yy))])
    f.add(ground=[pt((x0 - 14, ground)), pt((x1 + 14, ground))])


def seismic(f, base_shear):
    """A building's lateral forces: the base shear, and the forces at each level."""
    f.width = 140
    x0, x1, top, g = 45, 95, 18, 80
    floors = 4
    building(f, x0, x1, top, g, floors)
    if base_shear:
        f.dim((x0, g), (x0, top), 10, "h_n")
        f.leader((x1, 30), (x1 + 10, 24), "W")
        f.add(arrow=[pt((x0 + 5, 91)), pt((x1 - 5, 91))], label="V")
        return "building (base shear)"
    for k in range(1, floors + 1):
        yy = g - (g - top) * k / floors
        f.add(arrow=[pt((x0 - 24, yy)), pt((x0 - 0.5, yy))])
    yl = g - (g - top) * 3 / floors
    f.add(note=pt((x0 - 29, yl)), label="F_x")
    f.add(line=[pt((x1, yl)), pt((x1 + 14, yl))], dashed=True)
    f.dim((x1 + 12, g), (x1 + 12, yl), 0, "h_x")
    f.marker((x0 + 10, yl), "w_x")
    f.add(arrow=[pt((x1 - 5, 91)), pt((x0 + 5, 91))], label="V")
    return "building (storey forces)"


def snow_roof(f):
    """A gable roof with its snow: the slope, the eave to ridge distance, roof and ground snow."""
    f.width = 150
    x0, x1, eave, ridge, g = 35, 125, 58, 30, 84
    xr = (x0 + x1) / 2
    f.poly([(x0, g), (x0, eave), (xr, ridge), (x1, eave), (x1, g)], open=True)
    f.add(ground=[pt((5, g)), pt((145, g))])
    f.poly([(x0, eave), (xr, ridge), (x1, eave), (x1 + 2, eave - 4), (xr, ridge - 5), (x0 - 2, eave - 4)], accent=True)
    f.add(box=[pt((8, g - 3)), pt((x0 - 4, g))], accent=True)
    f.add(line=[pt((x0, eave)), pt((x0 + 26, eave))], dashed=True)
    ang = math.degrees(math.atan2(eave - ridge, xr - x0))
    f.add(arc=pt((x0, eave)), radius=20, **{"from": 0, "to": ang}, label="θ")
    f.add(line=[pt((xr, ridge)), pt((xr, 96))], dashed=True)
    f.dim((x0, 94), (xr, 94), 0, "W_(eave)")
    f.leader((xr + 22, ridge + 22 * (eave - ridge) / (xr - x0) - 4.5), (xr + 30, 24), "p_s")
    f.leader((15, g - 3), (12, 70), "p_g")
    return "gable roof with snow"


def step_drift(f):
    """A roof step: the lower roof's balanced snow and the drift against the upper roof."""
    f.width = 170
    xw, low, up, g = 95, 62, 22, 96
    f.poly([(8, g), (8, low), (xw, low), (xw, up), (160, up), (160, g)], open=True)
    hb, hd, wd = 4, 22, 42
    f.add(box=[pt((8, low - hb)), pt((xw, low))], accent=True)
    f.poly([(xw, low - hb), (xw, low - hb - hd), (xw - wd, low - hb)], accent=True)
    f.add(line=[pt((xw, low)), pt((xw + 14, low))], dashed=True)
    f.dim((xw + 8, up), (xw + 8, low), 0, "h")
    f.add(line=[pt((xw, low - hb - hd)), pt((xw + 27, low - hb - hd))], dashed=True)
    f.add(line=[pt((xw + 27, low - hb)), pt((xw + 45, low - hb))], dashed=True)
    f.dim((xw + 25, low - hb - hd), (xw + 25, low - hb), 0, "h_d")
    f.dim((xw + 43, up), (xw + 43, low - hb), 0, "h_c")
    f.dim((xw - wd, low), (xw, low), -8, "w_d")
    f.dim((8, low), (xw, low), -20, "l_(u,low)")
    f.dim((xw, up), (160, up), 8, "l_(u,up)")
    f.leader((20, low - hb / 2), (24, low - 14), "h_b")
    f.leader((xw - 8, low - 9), (xw - 22, up + 2), "p_d")
    f.add(arrow=[pt((70, 10)), pt((40, 10))], text="wind")
    return "roof step with drift"


# ---- Wind


def wind_profile(f):
    """A building in the wind: the speed profile, the height z and the mean roof height h."""
    f.width = 150
    x0, x1, top, g = 70, 110, 35, 90
    building(f, x0, x1, top, g)
    pts = []
    for k in range(0, 9):
        yy = g - (g - 8) * k / 8
        z = (g - yy) / (g - 8)
        xx = 14 + 40 * z ** (1 / 4) if z > 0 else 14
        pts.append((xx, yy))
        if k:
            f.add(arrow=[pt((14, yy)), pt((xx, yy))])
    f.poly(pts, open=True)
    f.add(line=[pt((14, 8)), pt((14, g))])
    if f.name("V"):
        f.add(note=pt((60, 30)), label="V")
    f.dim((x1, g), (x1, top), -24, "h")
    zy = 62
    f.add(line=[pt((x0, zy)), pt((x1 + 12, zy))], dashed=True)
    f.dim((x1 + 10, g), (x1 + 10, zy), 0, "z")
    return "wind profile"


def topography(f):
    """An escarpment: its height, the half-height distance, and the site downwind."""
    f.width = 170
    g0, crest_y, xc = 82, 42, 95
    xh = xc - 22  # where the ground is H/2 below the crest
    f.poly([(4, g0), (xc - 44, g0), (xc, crest_y), (166, crest_y), (166, 98), (4, 98)])
    f.add(line=[pt((xc, crest_y)), pt((40, crest_y))], dashed=True)
    f.dim((44, g0), (44, crest_y), 0, "H")
    f.add(line=[pt((xh, (g0 + crest_y) / 2)), pt((xh, 8))], dashed=True)
    f.add(line=[pt((xc, crest_y)), pt((xc, 8))], dashed=True)
    f.dim((xh, 10), (xc, 10), 0, "L_h")
    xs = 135
    f.dim((xc, 10), (xs, 10), 0, "x")
    f.add(line=[pt((xs, crest_y)), pt((xs, 8))], dashed=True)
    f.dim((xs, crest_y), (xs, 20), 0, "z")
    f.add(marker=pt((xs, 20)), text="site")
    f.add(arrow=[pt((4, 58)), pt((18, 58))], text="wind")
    return "escarpment"


def sign(f):
    """A solid sign on posts: its height, size, and where the resultant force acts."""
    f.width = 140
    x0, x1, top, bot, g = 30, 100, 18, 44, 90
    f.add(box=[pt((x0, top)), pt((x1, bot))], fill=False)
    for x in (45, 85):
        f.add(box=[pt((x - 2, bot)), pt((x + 2, g))])
    f.add(ground=[pt((15, g)), pt((115, g))])
    f.dim((x0, top), (x1, top), 7, "B")
    f.dim((x0, bot), (x0, top), 8, "s")
    f.dim((x1, g), (x1, top), -26, "h")
    xr, yr = 79, 31
    if f.name("F_sign"):
        f.marker((xr, yr), "F_sign")
    f.add(line=[pt((xr, yr)), pt((x1 + 16, yr))], dashed=True)
    f.dim((x1 + 14, g), (x1 + 14, yr), 0, "y_F")
    xc = (x0 + x1) / 2
    f.add(line=[pt((xc, bot)), pt((xc, 56))], dashed=True)
    f.add(line=[pt((xr, yr)), pt((xr, 56))], dashed=True)
    f.dim((xr, 54), (xc, 54), 0, "e_B")
    return "sign"


def tall_structure(f, tower):
    """A chimney, tank or tower segment standing from z_b to h, and the wind force on it."""
    f.width = 140
    g, zt, zb = 92, 18, 72
    x0, x1 = 64, 86
    f.add(ground=[pt((20, g)), pt((125, g))])
    if tower:
        f.poly([(x0, zb), (x0 + 4, zt), (x1 - 4, zt), (x1, zb)], fill=False)
        n = 4
        for k in range(n):
            ya, yb = zb - (zb - zt) * k / n, zb - (zb - zt) * (k + 1) / n
            xa_l, xb_l = x0 + 4 * k / n, x0 + 4 * (k + 1) / n
            xa_r, xb_r = x1 - 4 * k / n, x1 - 4 * (k + 1) / n
            f.add(line=[pt((xa_l, ya)), pt((xb_r, yb))])
            f.add(line=[pt((xa_r, ya)), pt((xb_l, yb))])
        f.poly([(x0, g), (x0, zb), (x1, zb), (x1, g)], open=True, dashed=True)
        zm, F, zn = (zb + zt) / 2, ("F_tower",), ("z_m",)
    else:
        f.add(box=[pt((x0, zt)), pt((x1, zb))])
        f.add(line=[pt((x0 + 3, zb)), pt((x0 - 2, g))])
        f.add(line=[pt((x1 - 3, zb)), pt((x1 + 2, g))])
        f.dim((x0, zt), (x1, zt), 6, "D")
        zm, F, zn = (zb + zt) / 2, ("F_struct",), ("z_c",)
    load(f, (x1 + 28, zm), (x1 + 1, zm), *F, note_at=(x1 + 40, zm))
    f.add(line=[pt((x0, zm)), pt((36, zm))], dashed=True)
    f.add(line=[pt((x0, zb)), pt((48, zb))], dashed=True)
    f.add(line=[pt((x0 + (4 if tower else 0), zt)), pt((24, zt))], dashed=True)
    f.dim((50, g), (50, zb), 0, "z_b")
    f.dim((38, g), (38, zm), 0, *zn)
    f.dim((26, g), (26, zt), 0, "h")
    return "tower segment" if tower else "chimney or tank"


def gust(f):
    """The face of a building normal to the wind: its height, width and equivalent height."""
    f.width = 130
    x0, x1, top, g = 40, 100, 24, 84
    building(f, x0, x1, top, g)
    f.dim((x0, top), (x1, top), 7, "B")
    f.dim((x1, g), (x1, top), -10, "h")
    zy = g - 0.6 * (g - top)
    f.add(line=[pt((x0, zy)), pt((24, zy))], dashed=True)
    f.dim((26, g), (26, zy), 0, "z̄")
    f.add(note=pt((70, 96)), text="face normal to the wind")
    return "building face"


def cladding(f):
    """A low-rise building in plan, its edge zones of width a, and in elevation its height."""
    f.width = 200
    x0, x1, y0, y1, a = 20, 120, 22, 78, 10
    f.add(box=[pt((x0, y0)), pt((x1, y1))])
    f.add(box=[pt((x0 + a, y0 + a)), pt((x1 - a, y1 - a))], dashed=True, fill=False)
    for cx, cy in ((x0, y0), (x1 - a, y0), (x0, y1 - a), (x1 - a, y1 - a)):
        f.add(box=[pt((cx, cy)), pt((cx + a, cy + a))], accent=True)
    f.dim((x0, y0), (x0 + a, y0), 6, "a")
    f.dim((x1, y0), (x1, y1), 8, "b_min")
    f.add(note=pt((70, 92)), text="plan")
    ex0, ex1, top, g = 150, 185, 40, 78
    building(f, ex0, ex1, top, g)
    f.dim((ex1, g), (ex1, top), -9, "h")
    f.add(note=pt((167, 92)), text="elevation")
    return "low-rise building"


def mwfrs(f):
    """A building in elevation with the design pressures on its walls and roof."""
    f.width = 170
    x0, x1, eave, ridge, g = 55, 115, 50, 30, 88
    xr = (x0 + x1) / 2
    f.poly([(x0, g), (x0, eave), (xr, ridge), (x1, eave), (x1, g)], fill=False)
    f.add(ground=[pt((10, g)), pt((160, g))])
    for yy in (58, 68, 78):
        f.add(arrow=[pt((x0 - 22, yy)), pt((x0 - 1, yy))])
        f.add(arrow=[pt((x1 + 1, yy)), pt((x1 + 20, yy))])
    if f.name("p_(ww,1)"):
        f.add(note=pt((x0 - 36, 68)), label="p_(ww,1)")
    if f.name("p_(lw,1)"):
        f.add(note=pt((x1 + 36, 68)), label="p_(lw,1)")
    # Roof suction, normal to each slope.
    for side, n in ((-1, "p_(r1,1)"), (1, "p_(r2,1)")):
        nx, ny = side * (eave - ridge), -(xr - x0)
        d = math.hypot(nx, ny)
        nx, ny = nx / d, ny / d
        for s in (0.3, 0.7):
            bx = x0 + s * (xr - x0) if side < 0 else xr + s * (x1 - xr)
            by = eave + (ridge - eave) * (s if side < 0 else 1 - s)
            f.add(arrow=[pt((bx + nx * 1, by + ny * 1)), pt((bx + nx * 15, by + ny * 15))])
        if f.name(n):
            f.add(note=pt((xr + side * 26, 16)), label=n)
    f.add(arrow=[pt((8, 30)), pt((30, 30))], text="wind")
    return "building pressures"


def _(fn, *args):
    """A family drawn with fixed arguments."""
    def draw(f):
        return fn(f, *args)
    return draw


B = r"^structural\.beams\."
FAMILIES = [
    (B + r"cantileverPointLoad$", _(beam, "cantilever", "point")),
    (B + r"cantileverUniform$", _(beam, "cantilever", "uniform")),
    (B + r"fixedPointLoad$", _(beam, "fixed", "point")),
    (B + r"fixedUniform$", _(beam, "fixed", "uniform")),
    (B + r"proppedPointLoad$", _(beam, "propped", "point")),
    (B + r"proppedUniform$", _(beam, "propped", "uniform")),
    (B + r"simplePointLoad$", _(beam, "simple", "point")),
    (B + r"simpleTriangular$", _(beam, "simple", "triangular")),
    (B + r"simpleUniformDiagrams$", _(beam, "simple", "uniform")),
    (B + r"twoSpanUniform$", _(beam, "two", "uniform")),
    (r"^structural\.column\.secant$", _(column, "secant")),
    (r"^structural\.column\.slenderness$|^mechanical\.columns\.eulerJohnson$|^structural\.stainless\.compressionE3$", _(column, "plain")),
    (r"^structural\.aluminum\.compressionIBeam$", _(column, "IBeam")),
    (r"^structural\.aluminum\.compressionRoundTube$", _(column, "RoundTube")),
    (r"^structural\.stainless\.compressionRectHSS$", _(column, "RectHSS")),
    (r"^structural\.column\.alignmentK$", alignment),
    (r"^structural\.(ltb\.elasticMcr|steel\.flexureF2|stainless\.flexureF2|aluminum\.flexureIBeam)$", _(segment, "I")),
    (r"^structural\.ltb\.rectBarF11$", _(segment, "bar")),
    (r"^structural\.stainless\.shearWeb$", _(segment, "web")),
    (r"^structural\.ltb\.cbF1$", moment_gradient),
    (r"^structural\.plateBuckling\.compressionSS$", _(plate, "ss")),
    (r"^structural\.plateBuckling\.general$", _(plate, "general")),
    (r"^structural\.plateBuckling\.shear$", _(plate, "shear")),
    (r"^structural\.frames\.portalFixed$", _(portal, True)),
    (r"^structural\.frames\.portalPinned$", _(portal, False)),
    (r"^structural\.sections\.builtUpRectangles$", built_up),
    (r"^structural\.sections\.iBeamUnequalFlanges$", unequal_i),
    (r"^structural\.tensile\.elongation$", _(tension, "elongation")),
    (r"^structural\.tensile\.(modesAtTension|tensionFromFrequency)$", _(tension, "pinned")),
    (r"^structural\.tensile\.tensionFromFrequencyClamped$", _(tension, "clamped")),
    (r"^structural\.seismic\.baseShear$", _(seismic, True)),
    (r"^structural\.seismic\.verticalDistribution$", _(seismic, False)),
    (r"^structural\.snow\.roof$", snow_roof),
    (r"^structural\.snow\.stepDrift$", step_drift),
    (r"^structural\.wind\.velocityPressure$", wind_profile),
    (r"^structural\.wind\.topographicFactor$", topography),
    (r"^structural\.wind\.solidSign$", sign),
    (r"^structural\.wind\.structureForce$", _(tall_structure, False)),
    (r"^structural\.wind\.trussedTower$", _(tall_structure, True)),
    (r"^structural\.wind\.gustRigid$", gust),
    (r"^structural\.wind\.componentsLowRise$", cladding),
    (r"^structural\.wind\.mwfrsDirectional$", mwfrs),
]
