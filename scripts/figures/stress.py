# SPDX-License-Identifier: GPL-3.0-or-later
"""Springs, pressure vessels, seals, stress and strain, fits (ADR-0049 §5): disc springs, heads,
thick and thin shells, O-ring and lip seals, stress elements, cracks, notches, strain gauges and
rosettes, and tolerance zones. Each is drawn from what its names mean, never traced."""

import math

from .base import Fig, arc_points, num, pt  # noqa: F401


def polar(c, r, deg):
    """A point at radius r and angle deg (counterclockwise from the right; y down)."""
    return (c[0] + r * math.cos(math.radians(deg)), c[1] - r * math.sin(math.radians(deg)))


def strip(c, deg, length, width):
    """A rectangle centred at c, its length along the direction deg."""
    u = (math.cos(math.radians(deg)), -math.sin(math.radians(deg)))
    n = (-u[1], u[0])
    hl, hw = length / 2, width / 2
    return [(c[0] + s * hl * u[0] + t * hw * n[0], c[1] + s * hl * u[1] + t * hw * n[1]) for s, t in ((-1, -1), (1, -1), (1, 1), (-1, 1))]


# ---- Springs


def disc_section(f, cx, y0, ri, re, h0, t, flip=False):
    """One disc spring in section, both halves: inner edge at y0 (outer edge h0 lower), or flipped."""
    for side in (-1, 1):
        xi, xo = cx + side * ri, cx + side * re
        if flip:
            f.poly([(xi, y0 + h0), (xo, y0), (xo, y0 + t), (xi, y0 + h0 + t)])
        else:
            f.poly([(xi, y0), (xo, y0 + h0), (xo, y0 + h0 + t), (xi, y0 + t)])


def disc_spring(f):
    """A disc (Belleville) spring in section: one disc, or a stack of discs in series."""
    f.width = 140
    cx = 70
    stack = f.name("L_0", "i") is not None and "stack" in f.title.lower()
    ri, re, h0, t = 14, 40, 9, 5
    if stack:
        y0, k = 26, 4
        for j in range(k):
            disc_section(f, cx, y0 + j * (h0 + t), ri, re, h0, t, flip=j % 2 == 1)
        top, bot = y0, y0 + k * (h0 + t)
    else:
        y0 = 40
        disc_section(f, cx, y0, ri, re, h0, t)
        top, bot = y0, y0 + h0 + t
    f.add(line=[pt((cx, 8)), pt((cx, 96))], dashed=True)
    f.dim((cx - ri, top), (cx + ri, top), 18 if stack else 22, "D_i")
    if stack:
        f.dim((cx - re, bot), (cx + re, bot), -8, "D_e")
        f.dim((cx + re, bot), (cx + re, top), -8, "L_0")
        f.leader((cx - re + 1, top + h0 + t / 2), (cx - re - 10, top + h0 - 6), "t")
        load = f.name("F_1", "F_c")
        if load:
            for s in (-1, 1):
                f.add(arrow=[pt((cx + s * ri, top - 14)), pt((cx + s * ri, top - 1))])
                f.add(arrow=[pt((cx + s * ri, bot + 14)), pt((cx + s * ri, bot + 1))])
            f.add(note=pt((cx - ri - 7, top - 10)), label=load)
    else:
        f.dim((cx - re, bot), (cx + re, bot), -10, "D_e")
        f.dim((cx + re, top), (cx + re, bot), 8, "l_0")
        f.dim((cx - re, top + h0), (cx - re, top), 8, "h_0")
        f.leader((cx + 30, top + h0 * 16 / 26 + t / 2), (cx + 36, top - 14), "t")
        if f.name("F"):
            f.add(arrow=[pt((cx - ri, top - 16)), pt((cx - ri, top - 1))])
            f.add(arrow=[pt((cx + ri, top - 16)), pt((cx + ri, top - 1))])
            f.add(note=pt((cx - ri - 6, top - 12)), label="F")
            f.add(arrow=[pt((cx - re, bot + 14)), pt((cx - re, bot + 1))])
            f.add(arrow=[pt((cx + re, bot + 14)), pt((cx + re, bot + 1))])
    return "disc spring stack" if stack else "disc spring"


# ---- Pressure vessels


def head_profile(kind, c, ri):
    """The inside profile of a head from its right tangent point over the crown to the left,
    and the crown's centre and the knuckle's radius for a torispherical one."""
    if kind == "hemispherical":
        return arc_points(c, ri, 0, 180, 24)
    if kind == "ellipsoidal":
        return [(c[0] + ri * math.cos(math.radians(a)), c[1] - ri / 2 * math.sin(math.radians(a))) for a in range(0, 181, 6)]
    r, crown = 0.17 * ri, 2 * ri
    kc = ri - r
    dy = math.sqrt((crown - r) ** 2 - kc ** 2)
    phi = math.degrees(math.atan2(dy, kc))
    pts = arc_points((c[0] + kc, c[1]), r, 0, phi, 8)
    pts += arc_points((c[0], c[1] + dy), crown, phi, 180 - phi, 12)[1:]
    pts += arc_points((c[0] - kc, c[1]), r, 180 - phi, 180, 8)[1:]
    return pts


def outward(pts, t):
    """Each point moved t along its outward normal (the profile runs counterclockwise)."""
    out = []
    for k, p in enumerate(pts):
        a, b = pts[max(k - 1, 0)], pts[min(k + 1, len(pts) - 1)]
        dx, dy = b[0] - a[0], b[1] - a[1]
        n = math.hypot(dx, dy) or 1
        out.append((p[0] - dy / n * t, p[1] + dx / n * t))
    return out


def pressure_head(f):
    """A formed head on its straight flange, in section: inside diameter, depth, radii, wall, pressure."""
    f.width = 140
    t = f.title.lower()
    kind = "hemispherical" if "hemispherical" in t else "ellipsoidal" if "ellipsoidal" in t else "torispherical"
    cx, ytl, ri, w, ybot = 70, 66, 40, 3, 88
    c = (cx, ytl)
    inner = head_profile(kind, c, ri)
    outer = outward(inner, w)
    pts = [(cx + ri + w, ybot)] + outer + [(cx - ri - w, ybot), (cx - ri, ybot)] + inner[::-1] + [(cx + ri, ybot)]
    f.poly(pts)
    f.add(line=[pt((cx - ri - 12, ytl)), pt((cx + ri + 12, ytl))], dashed=True)
    f.add(line=[pt((cx, 6)), pt((cx, 96))], dashed=True)
    top = min(p[1] for p in inner)
    f.dim((cx - ri, ybot - 6), (cx + ri, ybot - 6), 0, "D")
    if kind != "hemispherical":
        f.dim((cx, ytl), (cx, top), -(ri + w + 8), "h")
    if f.name("h_1"):
        f.dim((cx + ri + w, ytl), (cx + ri + w, ybot), 8, "h_1")
    if kind == "hemispherical":
        f.dim(c, polar(c, ri, 50), 0, "L")
    if kind == "torispherical":
        k = min(inner, key=lambda q: abs(q[0] - (cx + 12)))
        f.leader(k, (cx + 24, 14), "L")
        k = inner[-4]
        f.leader(k, (k[0] - 14, k[1] + 12), "r")
    wall = outer[len(outer) * 3 // 4]
    f.leader(wall, (wall[0] - 12, wall[1] - 12), "t_n")
    if f.name("D_o"):
        f.dim((cx - ri - w, ybot), (cx + ri + w, ybot), -6, "D_o")
    p = f.name("P")
    if p:
        for a in (25, 150) if kind == "torispherical" else (25, 110, 150):
            # The arrow ends at the inside wall in its direction.
            q = min(inner, key=lambda q: abs(math.degrees(math.atan2(c[1] - q[1], q[0] - c[0])) - a))
            d = math.hypot(q[0] - c[0], q[1] - c[1])
            f.add(arrow=[pt(polar(c, d * 0.35, a)), pt(polar(c, d - 1, a))])
        f.add(note=pt((cx - 22, ytl + 7)), label=p)
    return f"{kind} head"


def shell(f):
    """A thick or thin cylinder or sphere in cross-section (and a cylinder's length):
    radii, wall, internal and external pressure."""
    t = f.title.lower()
    thick, sphere = "thick" in t, "sphere" in t
    f.width = 120 if sphere else 170
    c = (55, 50)
    ro = 32
    ri = 19 if thick else 28.5
    f.add(disc=pt(c), radius=ro, inner=ri)
    if f.name("p_i"):
        for a in (45, 135, 225, 315):
            f.add(arrow=[pt(polar(c, ri * 0.35, a)), pt(polar(c, ri - 0.5, a))])
        f.add(note=pt((c[0], c[1] + ri * 0.55)), label="p_i")
    if f.name("p_o"):
        for a in (30, 150, 210, 330):
            f.add(arrow=[pt(polar(c, ro + 12, a)), pt(polar(c, ro + 0.5, a))])
        f.add(note=pt(polar(c, ro + 15, 30)), label="p_o")
    if sphere:
        f.dim((c[0] - ri, c[1]), (c[0] + ri, c[1]), 0, "D_i")
    if thick:
        f.dim((c[0], c[1] + ri), (c[0], c[1] + ro), 0, "t")
    else:
        f.leader(polar(c, (ri + ro) / 2, 250), (c[0] - 26, 94), "t")
    hoop = f.name("σ_2", "σ")
    if hoop and not thick:
        f.add(arrow=[pt((c[0] - 4, c[1] - ro - 5)), pt((c[0] - 22, c[1] - ro - 3))])
        f.add(arrow=[pt((c[0] + 4, c[1] - ro - 5)), pt((c[0] + 22, c[1] - ro - 3))], label=hoop)
    if sphere:
        return "thick sphere" if thick else "thin sphere"
    # The cylinder along its length, in section.
    x0, x1, w = 104, 146, ro - ri
    f.add(box=[pt((x0, c[1] - ro)), pt((x1, c[1] - ri))])
    f.add(box=[pt((x0, c[1] + ri)), pt((x1, c[1] + ro))])
    f.add(line=[pt((x0 - 4, c[1])), pt((x0 + 2, c[1]))], dashed=True)
    f.add(line=[pt((x0 + 14, c[1])), pt((x1 + 4, c[1]))], dashed=True)
    f.dim((x0, c[1] + ro), (x1, c[1] + ro), -7, "l")
    f.dim((x0 + 10, c[1] + ri), (x0 + 10, c[1] - ri), 0, "D_i")
    if thick:
        f.dim((x1, c[1]), (x1, c[1] - ri), -6, "b")
        f.dim((x1, c[1]), (x1, c[1] - ro), -13, "a")
    long = f.name("σ_1")
    if long and not thick:
        f.add(arrow=[pt((x1 + 1, c[1] - (ro + ri) / 2)), pt((x1 + 13, c[1] - (ro + ri) / 2))], label=long)
    del w
    return "thick cylinder" if thick else "thin cylinder"


def cone(f):
    """A thin cone in section: the inside diameter at the section, the half-angle at the apex, the wall."""
    f.width = 140
    cy, x0, x1, a = 50, 16, 92, 20
    r0 = 36
    ta = math.tan(math.radians(a))
    r1 = r0 - (x1 - x0) * ta
    apex = (x0 + r0 / ta, cy)
    w = 3
    for s in (-1, 1):
        f.poly([(x0, cy - s * r0), (x1, cy - s * r1), (x1, cy - s * (r1 + w)), (x0, cy - s * (r0 + w))])
    f.add(line=[pt((x1, cy - r1)), pt(apex)], dashed=True)
    f.add(line=[pt((x1, cy + r1)), pt(apex)], dashed=True)
    xs = 44
    f.add(line=[pt((x0 - 6, cy)), pt((xs - 10, cy))], dashed=True)
    f.add(line=[pt((xs + 2, cy)), pt((apex[0] + 6, cy))], dashed=True)
    rs = r0 - (xs - x0) * ta
    f.add(line=[pt((xs, cy - rs - w - 6)), pt((xs, cy + rs + w + 6))], dashed=True)
    f.dim((xs, cy + rs), (xs, cy - rs), 0, "D_i")
    f.add(arc=pt(apex), radius=24, **{"from": 180, "to": 180 - a}, label="α")
    f.leader(((x0 + x1) / 2 + 10, cy - (r0 + r1) / 2 + 5 - w - 1), ((x0 + x1) / 2 + 18, 8), "t")
    if f.name("p_i"):
        for x in (28, 64):
            r = r0 - (x - x0) * ta
            f.add(arrow=[pt((x, cy - 6)), pt((x, cy - r + 1))])
            f.add(arrow=[pt((x, cy + 6)), pt((x, cy + r - 1))])
        f.add(note=pt((54, cy + 8)), label="p_i")
    return "thin cone"


# ---- Seals


def oring_radial(f):
    """An O-ring or Quad-Ring in a piston gland, in half-section above the axis, and the ring as made."""
    f.width = 175
    ax, x0, x1 = 95, 30, 122
    f.poly([(x0, 8), (x1, 8), (x1, 24), (x0, 24)])
    g0, g1, gb, land = 56, 94, 50, 28
    f.poly([(x0, land), (g0, land), (g0, gb), (g1, gb), (g1, land), (x1, land), (x1, ax), (x0, ax)])
    f.add(line=[pt((8, ax)), pt((168, ax))], dashed=True)
    quad = "quad" in f.title.lower()
    rc = (g0 + 13, 37)
    if quad:
        f.poly(quad_ring(rc, 13), accent=True)
    else:
        f.add(disc=pt(rc), radius=13, accent=True)
    f.dim((x0, ax), (x0, land), 6, "D_m")
    f.dim((x0, ax), (x0, 24), 17, "D_o")
    f.dim((g1, ax), (g1, gb), -36, "D_i")
    f.dim((g0, land), (g1, land), 25, "G")
    f.dim((g1 - 3, gb), (g1 - 3, 24), 0, "L")
    f.leader((110, 26), (130, 26), "E")
    # The ring as made.
    fc = (153, 58)
    if quad:
        f.poly(quad_ring(fc, 12), accent=True)
    else:
        f.add(disc=pt(fc), radius=12, accent=True)
    f.dim((fc[0] - 12, fc[1]), (fc[0] + 12, fc[1]), 16, "W")
    f.dim((fc[0], ax), (fc[0], fc[1] + 12), 0, "ID")
    f.add(note=pt((fc[0], 30)), text="as made")
    if "side" in f.names:
        # The template takes either gland: say which one is drawn.
        f.add(note=pt((76, 104)), text="piston gland shown; a rod gland is its mirror")
    return "Quad-Ring gland" if quad else "O-ring radial gland"


def quad_ring(c, r):
    """A four-lobed ring section: a square with concave sides between round lobes."""
    pts = []
    for k in range(4):
        a = 45 + 90 * k
        lobe = polar(c, r * 0.58, a)
        pts += arc_points(lobe, r * 0.42, a - 80, a + 80, 8)
    return pts


def oring_face(f):
    """An O-ring in a groove cut in a face, squeezed by the mating face, and the ring as made."""
    f.width = 140
    top, bot, g0, g1, depth = 40, 84, 40, 72, 22
    f.add(box=[pt((10, 18)), pt((104, top))], fill=False, dashed=True)
    f.add(note=pt((84, 29)), text="mating face")
    f.poly([(10, top), (g0, top), (g0, top + depth), (g1, top + depth), (g1, top), (104, top), (104, bot), (10, bot)])
    f.add(disc=pt((g0 + 11, top + 11)), radius=11, accent=True)
    f.dim((g0, top + depth), (g1, top + depth), -10, "G")
    f.dim((g1, top + depth), (g1, top), -14, "L")
    fc = (122, 62)
    f.add(disc=pt(fc), radius=11, accent=True)
    f.dim((fc[0] - 11, fc[1]), (fc[0] + 11, fc[1]), 15, "W")
    f.add(note=pt((fc[0], 88)), text="as made")
    return "O-ring face gland"


def lip_seal(f):
    """A rotary lip seal on a shaft: diameter, speed, pressure on the sealed side."""
    f.width = 150
    cy, r = 50, 15
    f.add(box=[pt((20, cy - r)), pt((120, cy + r))])
    f.add(line=[pt((12, cy)), pt((128, cy))], dashed=True)
    for s in (-1, 1):
        y = lambda v: cy - s * v  # noqa: E731
        f.poly([(56, y(36)), (80, y(36)), (80, y(30)), (74, y(30)), (70, y(r)), (66, y(r)), (62, y(30)), (56, y(30))])
        f.add(disc=pt((70, y(25))), radius=2.2, accent=True)
    f.dim((20, cy + r), (20, cy - r), 7, "d")
    f.add(arc=pt((120, cy)), radius=21, **{"from": 60, "to": -60}, head=True, label="N")
    if f.name("p"):
        f.add(arrow=[pt((100, cy - 25)), pt((83, cy - 25))])
        f.add(note=pt((106, cy - 30)), label="p")
    f.add(note=pt((104, 84)), text="sealed side")
    return "lip seal"


# ---- Stress


def stress_element(f):
    """A plane-stress element: normal stresses on its faces and the shear along them."""
    f.width = 110
    x0, x1, y0, y1 = 35, 75, 30, 70
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    f.add(box=[pt((x0, y0)), pt((x1, y1))])
    if f.name("σ_x"):
        f.add(arrow=[pt((x1, cy)), pt((x1 + 18, cy))], label="σ_x")
        f.add(arrow=[pt((x0, cy)), pt((x0 - 18, cy))])
    if f.name("σ_y"):
        f.add(arrow=[pt((cx, y0)), pt((cx, y0 - 18))], label="σ_y")
        f.add(arrow=[pt((cx, y1)), pt((cx, y1 + 18))])
    if f.name("τ_xy"):
        f.add(arrow=[pt((x1 + 6, y1 - 8)), pt((x1 + 6, y0 + 8))], label="τ_xy")
        f.add(arrow=[pt((x0 - 6, y0 + 8)), pt((x0 - 6, y1 - 8))])
        f.add(arrow=[pt((x0 + 3, y0 - 4)), pt((cx - 6, y0 - 4))])
        f.add(arrow=[pt((x1 - 3, y1 + 4)), pt((cx + 6, y1 + 4))])
    f.add(arrow=[pt((8, 94)), pt((22, 94))], text="x")
    f.add(arrow=[pt((8, 94)), pt((8, 80))], text="y")
    return "stress element"


def plate_hole(f):
    """A plate with a central hole in tension (face view) and in bending (edge view)."""
    f.width = 150
    x0, x1, y0, y1 = 30, 125, 14, 56
    c, r = (77, 35), 7
    f.poly([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], hole=[pt(p) for p in arc_points(c, r, 0, 360, 24)[:-1]])
    f.add(ground=[pt((x0, y0)), pt((x0, y1))], side="left")
    f.dim((x0, y1), (x0, y0), 9, "H")
    f.dim((c[0] - r, c[1]), (c[0] + r, c[1]), c[1] - y0 + 6, "d")
    if f.name("P"):
        f.add(arrow=[pt((x1, c[1])), pt((x1 + 18, c[1]))], label="P")
    # The edge view: the thickness, and the bending moment about the width.
    e0, e1 = 74, 80
    f.add(box=[pt((x0, e0)), pt((x1, e1))])
    f.add(line=[pt((c[0] - r, e0 - 2)), pt((c[0] - r, e1 + 2))], dashed=True)
    f.add(line=[pt((c[0] + r, e0 - 2)), pt((c[0] + r, e1 + 2))], dashed=True)
    f.leader((55, e1), (47, 92), "h")
    if f.name("M"):
        f.add(arc=pt((x1, (e0 + e1) / 2)), radius=10, **{"from": 70, "to": -70}, head=True, label="M")
        f.add(arc=pt((x0, (e0 + e1) / 2)), radius=10, **{"from": 110, "to": 250}, head=True)
    return "plate with a hole"


def notch(f):
    """A grooved bar: the notch's root radius."""
    f.width = 120
    cy, h, depth, r = 50, 26, 9, 6
    x = 60
    top = [(14, cy - h)]
    top += [(x - r, cy - h), *arc_points((x, cy - h + depth - r), r, 180, 360, 12)[1:-1], (x + r, cy - h)]
    top += [(106, cy - h)]
    bot = [(p[0], 2 * cy - p[1]) for p in top[::-1]]
    f.poly(top + bot)
    f.add(line=[pt((8, cy)), pt((112, cy))], dashed=True)
    f.leader((x + r * 0.7, cy - h + depth - r - r * 0.7 + 0.2 * r + 2.8), (x + 16, cy - h - 12), "r")
    f.add(arrow=[pt((106, cy)), pt((118, cy))])
    f.add(arrow=[pt((14, cy)), pt((2, cy))])
    return "notch"


def center_crack(f):
    """A plate with a through crack across the load: its size, the remote stress, the thickness."""
    f.width = 130
    x0, x1, y0, y1 = 22, 92, 22, 78
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    f.add(box=[pt((x0, y0)), pt((x1, y1))])
    paris = f.name("c_1") is not None
    half = 10 if paris else 14
    if paris:
        f.add(line=[pt((cx - 20, cy)), pt((cx + 20, cy))], dashed=True, accent=True)
    f.add(line=[pt((cx - half, cy)), pt((cx + half, cy))], accent=True)
    if paris:
        f.dim((cx, cy), (cx + half, cy), 6, "c_1")
        f.dim((cx, cy), (cx + 20, cy), -8, "c_2")
    else:
        f.dim((cx, cy), (cx + half, cy), 6, "c")
    s = f.name("σ", "σ_max")
    if s:
        for x in (cx - 22, cx, cx + 22):
            f.add(arrow=[pt((x, y0)), pt((x, y0 - 13))])
            f.add(arrow=[pt((x, y1)), pt((x, y1 + 13))])
        f.add(note=pt((cx + 30, y0 - 8)), label=s)
    if f.name("B"):
        f.add(box=[pt((108, y0)), pt((114, y1))])
        f.add(line=[pt((104, cy)), pt((118, cy))], dashed=True)
        f.dim((108, y1), (114, y1), -6, "B")
    return "crack in a plate"


def surface_crack(f):
    """A surface crack in a thick plate under tension, in section through the crack."""
    f.width = 140
    x0, x1, y0, y1 = 22, 112, 36, 66
    f.add(box=[pt((x0, y0)), pt((x1, y1))])
    cx, a = 67, 9
    f.poly([(cx - 1, y0), (cx + 1, y0), (cx, y0 + a)], accent=True)
    f.dim((cx + 8, y0), (cx + 8, y0 + a), -0.01, "a")
    f.dim((x0 + 14, y1), (x0 + 14, y0), -0.01, "t")
    if f.name("σ"):
        f.add(arrow=[pt((x1, 51)), pt((x1 + 14, 51))], label="σ")
        f.add(arrow=[pt((x0, 51)), pt((x0 - 14, 51))])
    # The crack's face: a thumbnail, about twice as long as it is deep.
    f.poly([(cx - 26, 82), (cx + 26, 82)] + [(cx + 18 * math.cos(math.radians(k)), 82 + a * math.sin(math.radians(k))) for k in range(0, 181, 15)], fill=False, accent=True, open=True)
    f.add(note=pt((cx, 96)), text="crack face")
    return "surface crack"


def vessel_crack(f):
    """A thin-walled pressure vessel in section with a crack in its wall."""
    f.width = 120
    c, ro, ri = (52, 56), 36, 31
    f.add(disc=pt(c), radius=ro, inner=ri)
    f.add(line=[pt(polar(c, ro, 90)), pt(polar(c, ri + 1, 90))], accent=True)
    f.dim(c, polar(c, (ro + ri) / 2, 215), 0, "r")
    f.leader(polar(c, (ro + ri) / 2, 330), (c[0] + 46, 86), "t")
    if f.name("p"):
        for a in (30, 150, 270):
            f.add(arrow=[pt(polar(c, 10, a)), pt(polar(c, ri - 0.5, a))])
        f.add(note=pt((c[0] + 4, c[1] - 6)), label="p")
    if f.name("σ"):
        f.add(arrow=[pt((c[0] + 5, c[1] - ro - 6)), pt((c[0] + 23, c[1] - ro - 4))], label="σ")
        f.add(arrow=[pt((c[0] - 5, c[1] - ro - 6)), pt((c[0] - 23, c[1] - ro - 4))])
    f.leader(polar(c, ro, 90), (c[0], 4), "a_0", "a_c")
    return "cracked vessel"


def shaft_torsion(f):
    """A round shaft in section, yielded to the radius of its elastic core, under a torque."""
    f.width = 120
    c, ro, rin, rho = (55, 50), 34, 11, 22
    f.add(disc=pt(c), radius=ro, inner=rin)
    f.add(disc=pt(c), radius=rho, fill=False, dashed=True)
    f.dim((c[0] - ro, c[1] + ro), (c[0] + ro, c[1] + ro), -7, "d")
    f.dim((c[0] - rin, c[1]), (c[0] + rin, c[1]), 0, "d_i")
    f.dim(c, polar(c, rho, 315), 0, "ρ")
    f.dim(polar(c, rho, 140), polar(c, ro, 140), 0, "a_y")
    f.add(arc=pt(c), radius=ro + 8, **{"from": 30, "to": 100}, head=True, label="T")
    return "shaft in torsion"


def cycle(f):
    """A fluctuating stress against time: its mean and alternating parts."""
    f.width = 156
    m, amp = f.name("σ_(m,b)", "σ_(m,i)"), f.name("σ_(a,b)", "σ_(a,i)")
    y0, ym, a = 86, 46, 22
    f.add(arrow=[pt((14, y0)), pt((112, y0))], text="time")
    f.add(arrow=[pt((14, y0)), pt((14, 6))], text="σ")
    pts = [(20 + k, ym - a * math.sin(math.radians(k * 360 / 50))) for k in range(0, 101, 2)]
    f.poly(pts, open=True, accent=True)
    f.add(line=[pt((14, ym)), pt((140, ym))], dashed=True)
    f.add(line=[pt((14, ym - a)), pt((140, ym - a))], dashed=True)
    if m:
        f.dim((134, y0), (134, ym), -0.01, m)
    if amp:
        f.dim((134, ym), (134, ym - a), -0.01, amp)
    return "stress cycle"


# ---- Strain


def gauge(f, c, deg, d, label):
    p = polar(c, d, deg)
    f.poly(strip(p, deg, 16, 6), accent=True)
    for s in (-1.2, 0, 1.2):
        q = polar(p, s, deg + 90)
        f.add(line=[pt(polar(q, 7, deg)), pt(polar(q, -7, deg))])
    if label:
        f.add(note=pt(polar(c, d + 14, deg)), label=label)


def rosette(f):
    """A strain rosette: three gauges at their angles, the axes and the principal direction."""
    f.width = 120
    equi = "equiangular" in f.title.lower()
    if equi:
        c, angles, d = (52, 50), (0, 120, 240), 26
    else:
        c, angles, d = (38, 64), (0, 45, 90), 30
    f.add(line=[pt(c), pt(polar(c, d + 26, 0))], dashed=True)
    for deg, n in zip(angles, ("ε_a", "ε_b", "ε_c")):
        gauge(f, c, deg, d, f.name(n))
    f.add(arc=pt(c), radius=10, **{"from": 0, "to": angles[1]}, text=f"{angles[1]}°")
    if f.name("θ_1"):
        # The principal direction, here clockwise from gauge a (θ₁ negative).
        p1 = -28
        f.add(line=[pt(c), pt(polar(c, d + 14, p1))], dashed=True)
        f.add(arc=pt(c), radius=17, **{"from": 0, "to": p1}, head=True, label="θ_1")
        f.add(note=pt(polar(c, d + 20, p1)), label="ε_1")
    return "strain rosette"


def bridge(f):
    """A Wheatstone bridge: arms a and b on one side, d and c on the other; excitation and output."""
    f.width = 140
    top, bot, left, right = (60, 16), (60, 84), (24, 50), (96, 50)
    arms = (("a", top, left), ("b", left, bot), ("d", top, right), ("c", right, bot))
    quarter = f.name("R_g") is not None
    for name, p, q in arms:
        f.add(line=[pt(p), pt(q)])
        m = ((p[0] + q[0]) / 2, (p[1] + q[1]) / 2)
        deg = math.degrees(math.atan2(-(q[1] - p[1]), q[0] - p[0]))
        if quarter and name == "a":
            m = (p[0] * 0.35 + q[0] * 0.65, p[1] * 0.35 + q[1] * 0.65)
            l1 = (p[0] * 0.78 + q[0] * 0.22, p[1] * 0.78 + q[1] * 0.22)
            f.poly(strip(l1, deg, 8, 3.5))
            f.leader(l1, (l1[0] - 10, l1[1] - 12), "R_L")
        f.poly(strip(m, deg, 14, 5), accent=name == "a")
        out = 1 if name in ("d", "c") else -1
        lab = (m[0] + out * 9, m[1] + (-5 if name in ("a", "d") else 5))
        if quarter and name == "a":
            f.leader(m, (m[0] - 16, m[1] + 8), "R_g")
        else:
            f.add(note=pt(lab), text=name)
    for p in (top, bot, left, right):
        f.add(disc=pt(p), radius=1.3, accent=True)
    # Excitation on the right, output across the middle.
    f.add(line=[pt(top), pt((122, 16))])
    f.add(line=[pt((122, 16)), pt((122, 46))])
    f.add(line=[pt((122, 54)), pt((122, 84))])
    f.add(line=[pt((122, 84)), pt(bot)])
    f.add(line=[pt((114, 46)), pt((130, 46))])
    f.add(line=[pt((117, 54)), pt((127, 54))])
    f.add(note=pt((128, 34)), label="V_ex") if f.name("V_ex") else None
    if f.name("V_o"):
        f.add(line=[pt(left), pt(right)], dashed=True, label="V_o")
    return "strain gauge bridge"


def torque_shaft(f):
    """A shaft in torsion with gauges at ±45° to its axis, and its section."""
    f.width = 178
    cy, r = 50, 15
    f.add(box=[pt((24, cy - r)), pt((112, cy + r))])
    f.add(line=[pt((16, cy)), pt((120, cy))], dashed=True)
    for deg in (45, -45):
        f.poly(strip((68, cy), deg, 16, 5), accent=True)
    f.add(note=pt((86, cy - 22)), text="±45°")
    if f.name("T"):
        f.add(arc=pt((112, cy)), radius=22, **{"from": 60, "to": -60}, head=True, label="T")
        f.add(arc=pt((24, cy)), radius=22, **{"from": 120, "to": 240}, head=True)
    c = (158, cy)
    f.add(disc=pt(c), radius=r, inner=6)
    f.dim((c[0] - r, cy + r), (c[0] + r, cy + r), -7, "D")
    f.dim((c[0] - 6, cy), (c[0] + 6, cy), 18 + 0.01, "d_i")
    return "torque shaft"


# ---- Fits


def fit_zones(f):
    """A hole's and a shaft's tolerance zones about the zero line of the basic size."""
    f.width = 146
    zero, base = 52, 94
    h0, h1, s0, s1 = 36, 60, 76, 100
    hole_top, shaft_top, shaft_bot = 28, 63, 80
    f.add(line=[pt((8, zero)), pt((140, zero))], dashed=True)
    f.add(line=[pt((8, base)), pt((120, base))], dashed=True)
    f.add(note=pt((128, zero - 4)), text="zero line")
    f.add(box=[pt((h0, hole_top)), pt((h1, zero))], accent=True)
    f.add(box=[pt((s0, shaft_top)), pt((s1, shaft_bot))])
    f.add(note=pt(((h0 + h1) / 2, hole_top - 5)), text="hole")
    f.add(note=pt(((s0 + s1) / 2, shaft_bot + 5)), text="shaft")
    f.dim((16, base), (16, zero), 0, "D")
    f.dim((h0, zero), (h0, hole_top), 6, "ES")
    if f.name("EI"):
        f.leader((h0 + 4, zero), (h0 - 4, zero + 10), "EI")
    f.dim((h1, zero), (h1, hole_top), -5, "T_h", "IT_h")
    f.dim((s1, zero), (s1, shaft_top), 6, "es")
    f.dim((s1, zero), (s1, shaft_bot), 14, "ei")
    f.dim((s0, shaft_bot), (s0, shaft_top), 5, "T_s", "IT_s")
    return "fit"


FAMILIES = [
    (r"^mechanical\.discSprings\.(single|stack)$", disc_spring),
    (r"^mechanical\.pressureHeads\.(ellipsoidal|hemispherical|torispherical)$", pressure_head),
    (r"^mechanical\.pressureVessels\.(thick|thin)(Cylinder|Sphere)$", shell),
    (r"^mechanical\.pressureVessels\.thinCone$", cone),
    (r"^mechanical\.(oRings|quadRings)\.radialGland$", oring_radial),
    (r"^mechanical\.oRings\.faceGland$", oring_face),
    (r"^mechanical\.lipSeals\.speed$", lip_seal),
    (r"^mechanical\.staticFailure\.brittle$", stress_element),
    (r"^mechanical\.stressConcentration\.plateHole$", plate_hole),
    (r"^mechanical\.fatigue\.notchFactor$", notch),
    (r"^mechanical\.fatigue\.(fluctuating|life)$", cycle),
    (r"^mechanical\.fracture\.(criticalCrack|parisLife)$", center_crack),
    (r"^mechanical\.fracture\.thickPlateSurfaceCrack$", surface_crack),
    (r"^mechanical\.fracture\.leakBeforeBreak$", vessel_crack),
    (r"^mechanical\.residualStresses\.shaftTorsion$", shaft_torsion),
    (r"^mechanical\.strainGauges\.(bridge|quarterBridge)$", bridge),
    (r"^mechanical\.strainGauges\.shaftTorque$", torque_shaft),
    (r"^mechanical\.strainRosettes\.(equiangular|rectangular)$", rosette),
    (r"^mechanical\.fits\.(limits|iso286Formulas)$", fit_zones),
]
