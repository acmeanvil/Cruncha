# SPDX-License-Identifier: GPL-3.0-or-later
"""Fastening and welds (ADR-0049 §5, sections 2 and 3): bolts, nuts, screws, washers, joints, welds."""

import math

from .base import Fig, arc_points, hexagon, num, pt  # noqa: F401
from .shapes import round_tube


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
