# SPDX-License-Identifier: GPL-3.0-or-later
"""Machine elements (ADR-0049 §5): rolling and sliding bearings, wear, shafts, keys, splines and
couplings, gears and gear trains, brakes, clutches and flywheels."""

import math

from .base import Fig, arc_points, num, pt  # noqa: F401


def push(f, tail, head, *choices):
    """A load pushing on the part: the arrow ends on it, so the label goes beyond the tail."""
    n = f.name(*choices)
    if n:
        f.add(arrow=[pt(tail), pt(head)])
        d = (tail[0] - head[0], tail[1] - head[1])
        k = 5 / max(math.hypot(*d), 1e-9)
        f.add(note=pt((tail[0] + d[0] * k, tail[1] + d[1] * k)), label=n)
    return n


def turn(f, c, r, a0, a1, *choices):
    """A rotation or a moment: an arc with an arrowhead, labelled outside its middle."""
    n = f.name(*choices)
    if n:
        f.add(arc=pt(c), radius=r, **{"from": a0, "to": a1}, head=True, label=n)
    return n


def polar(c, r, deg):
    return (c[0] + r * math.cos(math.radians(deg)), c[1] - r * math.sin(math.radians(deg)))


def toothed(c, n, r_root, r_tip, root_half, tip_half, start=90, a0=None, a1=None):
    """A toothed outline about `c`: `n` teeth, the first centred at `start` degrees; each tooth's
    half-angle at the root and at the tip. With `a0`, `a1`: only the teeth centred between them,
    from half a pitch before the first to half a pitch after the last (an open outline)."""
    pitch = 360 / n
    ks = range(n) if a0 is None else [k for k in range(-n, n) if a0 <= start + k * pitch <= a1]
    pts = []
    for k in ks:
        t = start + k * pitch
        pts += arc_points(c, r_root, t - pitch / 2, t - root_half, 3)
        pts += [polar(c, r_tip, t - tip_half), polar(c, r_tip, t + tip_half)]
        pts += arc_points(c, r_root, t + root_half, t + pitch / 2, 3)[: None if a0 is not None else -1]
    return pts


# ---- Bearings and wear


def rolling_bearing(f):
    """A ball bearing in section on a shaft end: bore, outside and pitch diameters, the load and
    the speed; the housing when the template is about the seats."""
    f.width = 130
    cy, x0, x1 = 50, 46, 66
    seats = f.name("i_max", "c_max") is not None
    f.add(box=[pt((8, cy - 13)), pt((x1, cy + 13))])
    for s in (-1, 1):
        f.add(box=[pt((x0, cy + s * 13)), pt((x1, cy + s * 19))])
        f.add(box=[pt((x0, cy + s * 30)), pt((x1, cy + s * 36))])
        f.add(disc=pt(((x0 + x1) / 2, cy + s * 24.5)), radius=5.5, accent=True)
        if seats:
            f.add(box=[pt((x0 - 6, cy + s * 36)), pt((x1 + 6, cy + s * 45))])
    f.add(line=[pt((2, cy)), pt((74, cy))], dashed=True)
    xm = (x0 + x1) / 2
    f.dim((x1, cy - 13), (x1, cy + 13), 9, "d")
    f.dim((xm, cy - 24.5), (xm, cy + 24.5), 30, "d_m")
    f.dim((x1, cy - 36), (x1, cy + 36), 41, "D")
    push(f, (20, 6), (20, cy - 14), "P", "F_e", "F_eq")
    turn(f, (8, cy), 11, 110, 250, "n", "n_m")
    turn(f, (8, cy), 19, 245, 115, "M")
    if seats:
        f.leader((x0 + 1, cy - 13), (34, 27), "i_max", "i_min")
        f.leader((x1 - 2, cy - 36), (84, 4), "c_max", "c_min")
    return "rolling bearing"


def tapered_pair(f):
    """Two tapered roller bearings, A and B, on a shaft: radial loads, the external thrust and
    each bearing's induced thrust."""
    f.width = 150
    cy = 50
    f.add(box=[pt((8, cy - 8)), pt((132, cy + 8))])
    f.add(line=[pt((2, cy)), pt((140, cy))], dashed=True)
    for xc, side in ((35, 1), (105, -1)):
        for s in (-1, 1):
            y_in, y_out = cy + s * 8, cy + s * 22
            f.add(box=[pt((xc - 9, y_out)), pt((xc + 9, y_out + s * 6))])
            # The roller: wider at the end away from the other bearing (indirect mounting).
            wide, narrow = (xc - side * 7, xc + side * 7)
            f.poly([(wide, y_in + s * 1), (wide, y_out), (narrow, y_out - s * 3), (narrow, y_in + s * 1)], accent=True)
    push(f, (35, 6), (35, 20), "F_rA")
    push(f, (105, 6), (105, 20), "F_rB")
    push(f, (148, cy), (134, cy), "F_ae")
    if f.name("F_iA"):
        f.add(arrow=[pt((24, 88)), pt((46, 88))], label="F_iA")
    if f.name("F_iB"):
        f.add(arrow=[pt((116, 88)), pt((94, 88))], label="F_iB")
    f.add(note=pt((35, 98)), text="A")
    f.add(note=pt((105, 98)), text="B")
    return "tapered roller pair"


def sliding_wear(f):
    """A block sliding on a surface: the load, the speed, the contact area and the wear depth."""
    f.width = 120
    f.add(box=[pt((8, 64)), pt((112, 76))])
    f.add(box=[pt((40, 30)), pt((76, 64))], accent=True)
    f.add(line=[pt((40, 59)), pt((76, 59))], dashed=True)
    push(f, (58, 6), (58, 29), "F")
    if f.name("v"):
        f.add(arrow=[pt((82, 44)), pt((100, 44))], label="v")
    f.dim((76, 59), (76, 64), 7, "h")
    f.leader((42, 64), (24, 52), "A")
    return "sliding wear"


def pin_on_disk(f):
    """A pin pressed on a turning disk: the load, the track radius and the pin's diameter."""
    f.width = 120
    ax = 28
    f.add(line=[pt((ax, 36)), pt((ax, 98))], dashed=True)
    f.add(box=[pt((8, 62)), pt((112, 70))])
    f.add(box=[pt((ax - 4, 70)), pt((ax + 4, 92))])
    f.add(box=[pt((72, 30)), pt((84, 62))], accent=True)
    f.add(line=[pt((78, 24)), pt((78, 66))], dashed=True)
    push(f, (78, 2), (78, 29), "F")
    f.dim((72, 62), (84, 62), -16, "d")
    f.dim((ax, 70), (78, 70), -24, "r")
    turn(f, (ax, 50), 9, 170, 40, "n")
    return "pin on disk"


# ---- Shafts, keys, splines, couplings


def shaft_section(f):
    """A length of shaft, solid or hollow, and what acts at its section: bending moment, torque
    and axial force."""
    f.width = 150
    x0, x1, r = 34, 104, 18
    cy = 50
    f.add(box=[pt((x0, cy - r)), pt((x1, cy + r))])
    if f.name("d_i"):
        f.add(line=[pt((x0, cy - 9)), pt((x1, cy - 9))], dashed=True)
        f.add(line=[pt((x0, cy + 9)), pt((x1, cy + 9))], dashed=True)
    f.add(line=[pt((x0 - 6, cy)), pt((x1 + 6, cy))], dashed=True)
    f.dim((x0, cy + r), (x0, cy - r), 8, "d", "d_ASME", "d_Goodman")
    f.dim((x0, cy + 9), (x0, cy - 9), 20, "d_i")
    turn(f, (x1, cy), 26, 105, 45, "M_a", "M")
    if f.name("M_m") and f.name("M_a"):
        f.add(note=pt((x1 + 22, cy - 33)), label="M_m")
    t = f.name("T_a", "T")
    if t:
        f.add(arrow=[pt((x1 + 2, cy)), pt((x1 + 22, cy))], label=t)
        f.add(arrow=[pt((x1 + 2, cy)), pt((x1 + 17, cy))])
        if f.name("T_m") and t == "T_a":
            f.add(note=pt((x1 + 36, cy)), label="T_m")
    if f.name("F_a"):
        f.add(arrow=[pt((x1 + 2, cy + 12)), pt((x1 + 22, cy + 12))], label="F_a")
        if f.name("F_m"):
            f.add(note=pt((x1 + 36, cy + 12)), label="F_m")
    return "shaft section"


def shaft_twist(f):
    """A shaft held at one end and twisted at the other: length, diameters, torque, angle of twist."""
    f.width = 150
    x0, x1, r, cy = 20, 104, 12, 50
    f.add(ground=[pt((x0, cy - 22)), pt((x0, cy + 22))], side="left")
    f.add(box=[pt((x0, cy - r)), pt((x1, cy + r))])
    if f.name("d_i"):
        f.add(line=[pt((x0, cy - 6)), pt((x1, cy - 6))], dashed=True)
        f.add(line=[pt((x0, cy + 6)), pt((x1, cy + 6))], dashed=True)
        f.leader((x1 - 14, cy + 6), (x1 - 4, cy + 26), "d_i")
    f.dim((x0, cy + r), (x1, cy + r), -10, "L")
    f.dim((x1, cy - r), (x1, cy + r), 7, "d")
    if f.name("T"):
        f.add(arrow=[pt((x1 + 12, cy)), pt((x1 + 30, cy))], label="T")
        f.add(arrow=[pt((x1 + 12, cy)), pt((x1 + 25, cy))])
    # The end: a line on the surface, before and after twisting.
    c = (126, 18)
    f.add(disc=pt(c), radius=10)
    f.add(line=[pt(c), pt(polar(c, 10, 90))], dashed=True)
    f.add(line=[pt(c), pt(polar(c, 10, 55))], accent=True)
    if f.name("θ"):
        f.add(arc=pt(c), radius=14, **{"from": 90, "to": 55}, head=True, label="θ")
    return "shaft in torsion"


def shaft_spans(f):
    """A shaft on two simple supports carrying discs: their weights, positions and the deflected
    shape."""
    f.width = 140
    cy, x0, x1, sag = 44, 14, 126, 13
    f.add(box=[pt((x0, cy - 2)), pt((x1, cy + 2))])

    def curve(x):
        return cy + sag * math.sin(math.pi * (x - x0) / (x1 - x0))

    f.poly([(x0 + (x1 - x0) * k / 24, curve(x0 + (x1 - x0) * k / 24)) for k in range(25)], open=True, dashed=True, fill=False)
    for x in (x0, x1):
        f.poly([(x, cy + 2), (x - 5, cy + 11), (x + 5, cy + 11)])
        f.add(ground=[pt((x - 7, cy + 11)), pt((x + 7, cy + 11))])
    for x in (48, 80):
        f.add(box=[pt((x - 3, cy - 14)), pt((x + 3, cy + 14))], accent=True)
        push(f, (x, 4), (x, cy - 16), "W")
    f.dim((x0, cy + 11), (48, cy + 11), -18, "a")
    f.dim((x0, cy + 11), (x1, cy + 11), -32, "l")
    f.dim((80, cy), (80, curve(80)), 10, "y")
    f.leader((112, cy - 2), (118, 26), "d")
    return "shaft on two supports"


def flange_coupling(f):
    """A rigid flanged coupling: bolts on a bolt circle (end view) through two flanges (side view)."""
    f.width = 170
    c, ro = (48, 50), 38
    f.add(disc=pt(c), radius=ro, inner=10)
    f.add(disc=pt(c), radius=27, fill=False, dashed=True)
    for k in range(6):
        f.add(disc=pt(polar(c, 27, 60 * k)), radius=4, accent=True)
    f.dim(polar(c, 27, 180), (polar(c, 27, 0)), -(ro + 6), "D_c")
    f.leader(polar(polar(c, 27, 60), 4, 45), (96, 14), "d_b")
    turn(f, c, 44, 120, 165, "T")
    # Side view: two hubs and their flanges, a bolt through both.
    x = 130
    f.add(box=[pt((x - 22, 34)), pt((x - 8, 66))])
    f.add(box=[pt((x + 8, 34)), pt((x + 22, 66))])
    f.add(box=[pt((x - 8, 12)), pt((x, 88))])
    f.add(box=[pt((x, 12)), pt((x + 8, 88))])
    f.add(box=[pt((x - 12, 20)), pt((x + 12, 26))], accent=True)
    f.add(line=[pt((x - 28, 50)), pt((x + 28, 50))], dashed=True)
    f.dim((x - 8, 12), (x, 12), 6, "t_f")
    return "flanged coupling"


def two_joints(f):
    """Two Hooke's joints on an intermediate shaft: the angles at each joint."""
    f.width = 150
    a, b = (50, 66), (100, 38)
    f.add(line=[pt((6, a[1])), pt(a)])
    f.add(line=[pt(a), pt(b)])
    f.add(line=[pt(b), pt((144, b[1]))])
    ang = math.degrees(math.atan2(a[1] - b[1], b[0] - a[0]))
    f.add(line=[pt(a), pt((a[0] + 30, a[1]))], dashed=True)
    f.add(line=[pt(b), pt(polar(b, 30, ang))], dashed=True)
    for p in (a, b):
        f.add(disc=pt(p), radius=4, accent=True)
    if f.name("u_1"):
        f.add(arc=pt(a), radius=24, **{"from": 0, "to": ang}, label="u_1")
    if f.name("u_2"):
        f.add(arc=pt(b), radius=24, **{"from": 0, "to": ang}, label="u_2")
    turn(f, (14, a[1]), 8, 110, 250, "ω_1")
    f.add(note=pt((132, b[1] + 8)), text="output")
    return "two Hooke's joints"


def spline(f):
    """A splined shaft in its hub (end view) and the length of engagement (side view)."""
    f.width = 175
    c = (55, 50)
    involute = f.name("D_re") is not None
    r_root, r_tip, r_hub = 20, 28, 40
    prof = toothed(c, 10, r_root, r_tip, 8 if involute else 7.5, 5 if involute else 5.3)
    f.poly(arc_points(c, r_hub, 0, 360, 36)[:-1], hole=[pt(p) for p in prof])
    if f.name("D_h"):
        f.poly(prof, accent=True, hole=[pt(p) for p in arc_points(c, 8, 0, 360, 16)[:-1]])
    else:
        f.poly(prof, accent=True)
    f.dim((c[0], c[1] + r_tip), (c[0], c[1] - r_tip), 50, "D_re", "D")
    f.dim((c[0] - r_root, c[1]), (c[0] + r_root, c[1]), 46, "D_ri", "d_m")
    f.dim((c[0] - r_hub, c[1]), (c[0] + r_hub, c[1]), -46, "D_oi")
    if involute:
        f.add(disc=pt(c), radius=24, fill=False, dashed=True)
        f.leader(polar(c, 24, 125), (22, 6), "D")
        f.leader(polar(c, 8, 225), (14, 88), "D_h")
    # Side view.
    x0, x1 = 128, 154
    f.add(box=[pt((x0, 30)), pt((170, 70))], accent=True)
    f.add(box=[pt((x0, 10)), pt((x1, 90))])
    f.add(line=[pt((x0 - 6, 50)), pt((174, 50))], dashed=True)
    f.dim((x0, 10), (x1, 10), 6, "L_e", "L")
    turn(f, c, 46, 15, 55, "T")
    return "spline"


def cross_pin(f):
    """A cross pin through a hub and shaft: the shaft's diameter, the pin's diameter and length."""
    f.width = 120
    cy = 50
    f.add(box=[pt((40, 18)), pt((80, 82))])
    f.add(box=[pt((6, cy - 16)), pt((90, cy + 16))])
    f.add(box=[pt((56, 10)), pt((64, 90))], accent=True)
    f.add(line=[pt((0, cy)), pt((96, cy))], dashed=True)
    f.dim((90, cy - 16), (90, cy + 16), 7, "D")
    f.dim((56, 10), (64, 10), 6, "d_p", "d_L")
    f.dim((64, 10), (64, 90), 42, "L_p")
    turn(f, (6, cy), 14, 110, 250, "T")
    return "cross pin"


# ---- Gears


def gear_pair(f):
    """A pinion and gear in mesh: pitch, tip and base circles, centre distance, the line of
    action and pressure angle, the transmitted load and the pinion's speed."""
    f.width = 160
    cp, cg, rp, rg = (40, 52), (100, 52), 22, 38
    pair = ((cp, rp), (cg, rg))
    for c, r in pair:
        f.add(disc=pt(c), radius=r + 3)
    for c, r in pair:
        f.add(disc=pt(c), radius=r + 3, fill=False)
        f.add(disc=pt(c), radius=r, fill=False, dashed=True)
        f.add(disc=pt(c), radius=r * math.cos(math.radians(20)), fill=False)
    p = (cp[0] + rp, cp[1])
    f.leader(polar(cp, rp, 150), polar(cp, rp + 16, 150), "d_P", "d_(w,P)")
    f.leader(polar(cp, rp + 3, 115), polar(cp, rp + 14, 115), "d_(a,P)")
    f.leader(polar(cp, rp * math.cos(math.radians(20)), 215), polar(cp, rp + 15, 215), "d_(b,P)")
    f.leader(polar(cg, rg, 30), polar(cg, rg + 12, 30), "d_G", "d_(w,G)")
    f.leader(polar(cg, rg + 3, 60), polar(cg, rg + 11, 60), "d_(a,G)")
    f.leader(polar(cg, rg * math.cos(math.radians(20)), -35), polar(cg, rg + 13, -35), "d_(b,G)")
    f.dim(cp, cg, -46, "a")
    w = f.name("W_t", "F_t")
    phi = f.name("φ_w", "φ_t", "φ_n")
    u = (math.sin(math.radians(20)), -math.cos(math.radians(20)))
    if phi:
        f.add(line=[pt((p[0] - u[0] * 34, p[1] - u[1] * 34)), pt((p[0] + u[0] * 34, p[1] + u[1] * 34))], accent=True)
        f.add(line=[pt((p[0], p[1] - 34)), pt((p[0], p[1] + 30))], dashed=True)
        f.add(arc=pt(p), radius=30, **{"from": 90, "to": 70}, label=phi)
    if w:
        f.add(arrow=[pt((p[0] - 3, p[1] - 30)), pt((p[0] - 3, p[1] - 1))])
        f.add(note=pt((p[0] - 9, p[1] - 33)), label=w)
    turn(f, cp, 32, 235, 295, "n_P")
    return "gear pair"


def gear_teeth(f):
    """A few teeth of a gear: pitch, tip and base circles, the tooth's chordal thickness and
    addendum, or the span over several teeth."""
    f.width = 140
    c, rr, rt, rp = (70, 176), 110, 126, 118
    n = 24
    pitch = 360 / n
    prof = toothed(c, n, rr, rt, 4.6, 2.4, a0=90 - 2.1 * pitch, a1=90 + 2.1 * pitch)
    f.poly(prof + [(prof[-1][0], 92), (prof[0][0], 92)])
    for r, names in ((rp, ("d",)), (rp * math.cos(math.radians(20)), ("d_b",))):
        f.poly(arc_points(c, r, 90 - 2.5 * pitch, 90 + 2.5 * pitch, 24), open=True, fill=False, dashed=True)
    f.leader(polar(c, rp, 90 - 2.5 * pitch), (polar(c, rp, 90 - 2.5 * pitch)[0] + 8, 40), "d")
    f.leader(polar(c, rp * math.cos(math.radians(20)), 90 + 2.5 * pitch), (polar(c, rp, 90 + 2.5 * pitch)[0] - 6, 40), "d_b")
    f.leader(polar(c, rt, 90 + 2 * pitch), (polar(c, rt, 90 + 2 * pitch)[0] - 4, 26), "d_a")

    def flank(t, side, r):
        """A point on the tooth centred at t, on its side (+1 counterclockwise), at radius r."""
        half = 4.6 + (2.4 - 4.6) * (r - rr) / (rt - rr)
        return polar(c, r, t + side * half)

    if f.name("M_s"):
        a, b = flank(90 + pitch, 1, rp), flank(90 - pitch, -1, rp)
        f.dim(a, (b[0], a[1]), 30, "M_s")
    else:
        a, b = flank(90, 1, rp), flank(90, -1, rp)
        top = c[1] - rt
        f.dim(a, b, a[1] - top + 8, "t_c", "s_n", "t_b")
        f.dim((b[0] + 1, top), (b[0] + 1, b[1]), 8, "a_c")
    return "gear teeth"


def over_pins(f):
    """A gear measured over two pins in opposite tooth spaces."""
    f.width = 120
    c, rr, rt, rp = (55, 50), 30, 38, 35
    n = 14
    pitch = 360 / n
    f.poly(toothed(c, n, rr, rt, 6.5, 3.5, start=90 - pitch / 2), hole=[pt(p) for p in arc_points(c, 8, 0, 360, 16)[:-1]])
    f.add(disc=pt(c), radius=rp, fill=False, dashed=True)
    f.add(disc=pt(c), radius=rp * math.cos(math.radians(20)), fill=False)
    for a in (90, 270):
        f.add(disc=pt(polar(c, 35.5, a)), radius=4.5, accent=True)
    f.dim((c[0], c[1] - 40), (c[0], c[1] + 40), 48, "M")
    f.leader(polar(polar(c, 35.5, 90), 4.5, 150), (22, 4), "W", "W_best")
    f.leader(polar(c, rp, 215), (8, 92), "d")
    f.leader(polar(c, rp * math.cos(math.radians(20)), 325), (88, 96), "d_b")
    return "gear over pins"


def ordinary_train(f):
    """A compound gear train in side view: drivers and driven gears, input and output speeds."""
    f.width = 130
    for (x0, x1, y) in ((4, 44, 30), (22, 76, 60), (52, 116, 30)):
        f.add(box=[pt((x0, y - 2)), pt((x1, y + 2))])
        f.add(line=[pt((x0 - 3, y)), pt((x1 + 3, y))], dashed=True)
    gears = [((32, 20, 38, 40), "N_dr"), ((32, 40, 38, 80), "N_dn"), ((62, 50, 68, 70), "N_dr"), ((62, 10, 68, 50), "N_dn")]
    for (x0, y0, x1, y1), name in gears:
        f.add(box=[pt((x0, y0)), pt((x1, y1))], accent=name == "N_dr")
    f.leader((32, 24), (20, 12), "N_dr")
    f.leader((32, 74), (18, 88), "N_dn")
    turn(f, (4, 30), 9, 110, 250, "n_F")
    turn(f, (116, 30), 9, 70, -70, "n_L")
    if f.name("T_F"):
        f.add(note=pt((8, 46)), label="T_F")
    if f.name("T_L"):
        f.add(note=pt((112, 46)), label="T_L")
    return "gear train"


def planetary(f):
    """A planetary train, end view: sun, planets on an arm, ring."""
    f.width = 140
    c = (50, 50)
    f.add(disc=pt(c), radius=44, inner=38)
    rs, rpl, ra = 12, 13, 25
    for a in (90, 210, 330):
        f.add(disc=pt(polar(c, ra, a)), radius=rpl)
    f.add(disc=pt(c), radius=rs, accent=True)
    for a in (90, 210, 330):
        f.add(line=[pt(c), pt(polar(c, ra, a))], accent=True)
        f.add(disc=pt(polar(c, ra, a)), radius=2, accent=True)
    f.leader(polar(c, rs, 20), (104, 34), "S")
    f.leader(polar(polar(c, ra, 330), rpl, 330), (104, 78), "P")
    f.leader(polar(c, 41, 40), (104, 14), "R")
    f.add(line=[pt(polar(c, ra * 0.6, 210)), pt((8, 96))])
    f.add(note=pt((8, 100)), text="arm")
    turn(f, c, 49, 110, 160, "ω_R")
    return "planetary train"


def differential(f):
    """A bevel gear differential in plan: the carrier and ring gear, the side gears and axles."""
    f.width = 140
    cy = 50
    f.add(box=[pt((4, cy - 3)), pt((44, cy + 3))])
    f.add(box=[pt((76, cy - 3)), pt((136, cy + 3))])
    f.add(box=[pt((40, cy - 14)), pt((46, cy + 14))], accent=True)
    f.add(box=[pt((74, cy - 14)), pt((80, cy + 14))], accent=True)
    f.add(box=[pt((52, cy - 26)), pt((68, cy - 20))], accent=True)
    f.add(box=[pt((52, cy + 20)), pt((68, cy + 26))], accent=True)
    f.add(line=[pt((60, cy - 20)), pt((60, cy + 20))])
    f.add(box=[pt((34, cy - 32)), pt((86, cy + 32))], fill=False, dashed=True)
    f.add(box=[pt((86, cy - 38)), pt((92, cy + 38))])
    f.add(box=[pt((94, cy + 28)), pt((104, cy + 36))])
    f.add(box=[pt((97, cy + 36)), pt((101, 98))])
    turn(f, (8, cy), 8, 110, 250, "ω_L")
    turn(f, (132, cy), 8, 70, -70, "ω_R")
    if f.name("ω_A"):
        f.add(note=pt((89, cy - 46)), label="ω_A")
    if f.name("T_A"):
        f.add(note=pt((112, cy - 30)), label="T_A")
    if f.name("T_axle"):
        f.add(note=pt((22, cy + 12)), label="T_axle")
    return "differential"


# ---- Brakes, clutches, flywheels


def button_pad(f):
    """A caliper disk brake's round pad on the rotor: the pad's radius and its centre's radius."""
    f.width = 120
    c = (55, 54)
    f.add(disc=pt(c), radius=42, inner=12)
    pc = (c[0] + 28, c[1])
    f.add(disc=pt(pc), radius=9, accent=True)
    f.dim(c, pc, 48, "e_p")
    f.leader(polar(pc, 9, -50), (104, 96), "R")
    turn(f, c, 48, 250, 200, "T")
    return "button pad"


def rotating_disc(f):
    """A rotor or flywheel: its inertia, its speed and the torques on it."""
    f.width = 120
    c = (52, 50)
    f.add(disc=pt(c), radius=36, inner=7)
    if f.name("T") or f.name("A"):
        f.add(box=[pt((c[0] + 30, c[1] - 12)), pt((c[0] + 40, c[1] + 12))], accent=True)
    f.leader(polar(c, 24, 220), (12, 92), "I")
    turn(f, c, 42, 110, 160, "n_0", "n_r", "n")
    turn(f, c, 44, 50, 15, "T", "T_L")
    turn(f, c, 44, 250, 290, "T_r")
    f.leader(polar(c, 36, 330), (102, 84), "A")
    return "rotating disc"


def clutch(f):
    """A friction clutch closing between two inertias on their shafts."""
    f.width = 150
    cy = 50
    f.add(box=[pt((10, cy - 5)), pt((52, cy + 5))])
    f.add(box=[pt((52, cy - 34)), pt((64, cy + 34))])
    f.add(box=[pt((64, cy - 30)), pt((67, cy + 30))], accent=True)
    f.add(box=[pt((67, cy - 34)), pt((79, cy + 34))])
    f.add(box=[pt((79, cy - 5)), pt((132, cy + 5))])
    f.add(line=[pt((4, cy)), pt((138, cy))], dashed=True)
    f.leader((56, cy - 34), (40, 6), "I_1")
    f.leader((75, cy - 34), (92, 6), "I_2")
    turn(f, (10, cy), 12, 110, 250, "n_1")
    turn(f, (132, cy), 12, 70, -70, "n_2")
    if f.name("T"):
        f.leader((65.5, cy + 30), (65.5, 96), "T")
    return "clutch"


def moving_stop(f):
    """A mass braked to a stop down a slope: its speed, the stopping distance and the drop."""
    f.width = 150
    g0, g1 = (6, 30), (144, 72)
    f.add(ground=[pt(g0), pt(g1)])
    s = (g1[1] - g0[1]) / (g1[0] - g0[0])
    ang = math.atan(s)
    u, nrm = (math.cos(ang), math.sin(ang)), (math.sin(ang), -math.cos(ang))

    def car(x, **kw):
        base = (x, g0[1] + s * (x - g0[0]))
        pts = [base, (base[0] + u[0] * 26, base[1] + u[1] * 26)]
        pts += [(pts[1][0] + nrm[0] * 14, pts[1][1] + nrm[1] * 14), (base[0] + nrm[0] * 14, base[1] + nrm[1] * 14)]
        f.poly(pts, **kw)
        return base

    a = car(16, accent=True)
    b = car(94, fill=False, dashed=True)
    if f.name("v_0"):
        tail = (a[0] + u[0] * 30 + nrm[0] * 7, a[1] + u[1] * 30 + nrm[1] * 7)
        f.add(arrow=[pt(tail), pt((tail[0] + u[0] * 16, tail[1] + u[1] * 16))], label="v_0")
    f.leader((a[0] + u[0] * 6 + nrm[0] * 10, a[1] + u[1] * 6 + nrm[1] * 10), (12, 6), "M")
    f.dim(a, b, -8, "d")
    if f.name("h"):
        f.add(line=[pt(a), pt((142, a[1]))], dashed=True)
        f.add(line=[pt(b), pt((142, b[1]))], dashed=True)
        f.dim((138, a[1]), (138, b[1]), 0, "h")
    return "moving stop"


FAMILIES = [
    (r"^mechanical\.(rollingBearings\.(lubrication|dutyCycle)|bearingFits\.seats)$", rolling_bearing),
    (r"^mechanical\.rollingBearings\.taperedPair$", tapered_pair),
    (r"^mechanical\.wear\.archard$", sliding_wear),
    (r"^mechanical\.wear\.pinOnDisk$", pin_on_disk),
    (r"^mechanical\.shaftDesign\.(diameter|factorOfSafety)$", shaft_section),
    (r"^mechanical\.shaftDesign\.stiffness$", shaft_twist),
    (r"^mechanical\.shaftCriticalSpeed\.(simplySupported|influence)$", shaft_spans),
    (r"^mechanical\.couplings\.flangeBolts$", flange_coupling),
    (r"^mechanical\.couplings\.twoJoints$", two_joints),
    (r"^mechanical\.keysSplines\.(straightSpline|involuteSpline)$", spline),
    (r"^mechanical\.keysSplines\.pin$", cross_pin),
    (r"^mechanical\.(gearGeometry\.(external|centreDistance)|gearRating\.(agma|juvinall))$", gear_pair),
    (r"^mechanical\.toothThickness\.(chordal|span)$", gear_teeth),
    (r"^mechanical\.toothThickness\.overPins$", over_pins),
    (r"^mechanical\.gearTrains\.ordinary$", ordinary_train),
    (r"^mechanical\.gearTrains\.planetary$", planetary),
    (r"^mechanical\.gearTrains\.differential$", differential),
    (r"^mechanical\.diskClutches\.buttonPad$", button_pad),
    (r"^mechanical\.(brakeEnergy\.(rotatingStop|repeatedStops)|flywheels\.punchPress)$", rotating_disc),
    (r"^mechanical\.brakeEnergy\.clutchEngagement$", clutch),
    (r"^mechanical\.brakeEnergy\.movingStop$", moving_stop),
]
