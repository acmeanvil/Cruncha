# SPDX-License-Identifier: GPL-3.0-or-later
"""Mechanics, vibrations, GD&T, fluids, kinematics and a measured cylinder (ADR-0049 §5, section 7):
springs and disks, beams, bars and plates, rotors being balanced, impact on bars and shafts,
positional tolerance zones, mating bores and shafts, bodies in a liquid, a gate under water."""

import math

from .base import Fig, arc_points, num, pt  # noqa: F401
from .fastening import bolted_joint


def polar(c, r, deg):
    return (c[0] + r * math.cos(math.radians(deg)), c[1] - r * math.sin(math.radians(deg)))


def zigzag(a, b, turns=6, amp=5):
    """A coil spring from a to b (vertical)."""
    pts = [a, (a[0], a[1] + 4)]
    n = turns * 2
    step = (b[1] - a[1] - 8) / n
    for k in range(n):
        pts.append((a[0] + (amp if k % 2 == 0 else -amp), a[1] + 4 + step * (k + 0.5)))
    pts += [(b[0], b[1] - 4), b]
    return pts


# ---- Vibrations


def spring_mass(f):
    """A mass on a spring that has mass of its own."""
    f.add(ground=[pt((32, 10)), pt((68, 10))], side="above")
    f.poly(zigzag((50, 10), (50, 56)), open=True)
    f.add(box=[pt((34, 56)), pt((66, 82))])
    f.leader((55, 30), (70, 30), "k")
    f.leader((45, 40), (30, 40), "m_s")
    f.leader((66, 70), (78, 70), "M")
    return "spring and mass"


def disk_chain(f):
    """A shaft carrying disks, each joined to the next by a length of shaft (Holzer)."""
    f.width = 140
    f.add(line=[pt((6, 50)), pt((134, 50))], dashed=True)
    f.add(box=[pt((14, 48)), pt((126, 52))])
    for x in (14, 50, 86, 120):
        f.add(box=[pt((x, 26)), pt((x + 6, 74))])
    f.leader((17, 26), (24, 14), "I")
    f.leader((70, 48), (76, 36), "k")
    f.add(note=pt((17, 82)), text="1")
    f.add(note=pt((53, 82)), text="2")
    f.add(note=pt((123, 82)), text="n")
    f.add(arc=pt((126, 50)), radius=9, **{"from": 60, "to": -60}, head=True)
    return "disks on a shaft"


def beam_modes(f):
    """A uniform beam between supports, its first mode dashed, and its section."""
    f.width = 160
    x0, x1 = 20, 120
    f.add(box=[pt((x0, 46)), pt((x1, 52))])
    f.poly([(x0 + 4 * k, 49 - 22 * math.sin(math.pi * k / 25)) for k in range(26)], open=True, dashed=True)
    for x in (x0, x1):
        f.poly([(x, 52), (x - 5, 60), (x + 5, 60)])
        f.add(ground=[pt((x - 7, 60)), pt((x + 7, 60))])
    f.dim((x0, 70), (x1, 70), 0, "l")
    f.add(box=[pt((138, 38)), pt((148, 60))])
    f.add(line=[pt((132, 49)), pt((154, 49))], dashed=True)
    f.leader((148, 42), (152, 30), "A")
    if f.name("I"):
        f.add(note=pt((158, 49)), label="I")
    f.add(note=pt((143, 70)), text="section")
    return "beam in bending"


def bar_modes(f):
    """A uniform bar fixed at one end: its length, axial and torsional motion."""
    f.width = 140
    f.add(ground=[pt((20, 26)), pt((20, 74))], side="left")
    f.add(box=[pt((20, 40)), pt((110, 60))])
    f.add(line=[pt((14, 50)), pt((128, 50))], dashed=True)
    f.dim((20, 60), (110, 60), -12, "l")
    f.add(arrow=[pt((112, 24)), pt((128, 24))], text="axial")
    f.add(arc=pt((112, 50)), radius=12, **{"from": 60, "to": -60}, head=True)
    f.add(note=pt((128, 68)), text="torsion")
    return "bar"


def rect_plate(f):
    """A rectangular plate in plan, and its edge."""
    f.width = 130
    x0, x1, y0, y1 = 20, 100, 14, 68
    f.add(box=[pt((x0, y0)), pt((x1, y1))])
    f.dim((x0, y0), (x1, y0), 6, "a")
    f.dim((x1, y0), (x1, y1), 7, "b")
    f.add(box=[pt((x0, 84)), pt((x1, 89))])
    f.dim((x1, 84), (x1, 89), 7, "t")
    f.add(note=pt((60, 78)), text="edge")
    return "rectangular plate"


def circ_plate(f):
    """A circular plate: its face and its edge."""
    f.width = 160
    c, r = (45, 50), 34
    f.add(disc=pt(c), radius=r)
    f.dim(c, (c[0] + r, c[1]), 0, "r")
    f.add(box=[pt((100, 48)), pt((156, 53))])
    f.dim((100, 53), (100, 48), 6, "t")
    f.add(note=pt((128, 62)), text="edge")
    return "circular plate"


def rotor(f, labels):
    """A rotor on a shaft between bearings at x 25 and 135."""
    f.width = 160
    f.add(line=[pt((4, 50)), pt((156, 50))], dashed=True)
    f.add(box=[pt((10, 47)), pt((150, 53))])
    f.add(box=[pt((48, 30)), pt((112, 70))])
    for x, name in zip((25, 135), labels):
        f.add(box=[pt((x - 5, 53)), pt((x + 5, 62))], accent=True)
        f.add(ground=[pt((x - 8, 62)), pt((x + 8, 62))])
        f.add(note=pt((x, 74)), text=name)


def iso1940(f):
    """A rotor between bearings A and B: its centre of mass, the unbalance at each bearing."""
    rotor(f, ("A", "B"))
    cm = (72, 50)
    f.add(marker=pt(cm), text="G")
    for x in (25, cm[0], 135):
        f.add(line=[pt((x, 70 if x == cm[0] else 79)), pt((x, 90))], dashed=True)
    f.dim((25, 86), (cm[0], 86), 0, "L_A")
    f.dim((cm[0], 86), (135, 86), 0, "L_B")
    f.add(arrow=[pt((25, 44)), pt((25, 26))], label="U_A")
    f.add(arrow=[pt((135, 44)), pt((135, 26))], label="U_B")
    f.leader((100, 30), (110, 18), "m")
    f.add(arc=pt((150, 50)), radius=12, **{"from": 60, "to": -60}, head=True, label="n")
    return "rotor (unbalance)"


def two_plane(f):
    """A rotor between bearings a and b, corrected in planes I and II."""
    rotor(f, ("a", "b"))
    for x, plane, w in ((56, "I", "W_I"), (104, "II", "W_II")):
        f.add(line=[pt((x, 30)), pt((x, 80))], dashed=True)
        f.add(note=pt((x, 86)), text=plane)
        f.marker((x, 30), w)
    return "rotor (two planes)"


def single_plane(f):
    """A rotor's face: the reference mark, the trial and the correction weights."""
    f.width = 120
    c = (50, 50)
    f.add(disc=pt(c), radius=40)
    f.add(line=[pt(c), pt((98, 50))], dashed=True)
    f.add(note=pt((108, 50)), text="mark")
    if f.name("W_t"):
        f.marker(polar(c, 33, 60), "W_t")
        f.add(arc=pt(c), radius=22, **{"to": 60}, head=True, label="φ_t")
    if f.name("W_c"):
        f.marker(polar(c, 33, 210), "W_c")
        f.add(arc=pt(c), radius=13, **{"to": 210}, head=True, label="ψ_c")
    return "rotor face (balancing)"


# ---- Impact


def torsion_impact(f):
    """A spinning disc on a shaft whose far end is stopped."""
    f.width = 150
    f.add(line=[pt((8, 50)), pt((128, 50))], dashed=True)
    f.add(box=[pt((20, 15)), pt((32, 85))])
    f.add(box=[pt((32, 44)), pt((120, 56))])
    f.add(ground=[pt((120, 28)), pt((120, 72))], side="right")
    f.dim((20, 50), (20, 15), 6, "r")
    f.dim((20, 15), (32, 15), 6, "t")
    f.leader((82, 44), (92, 32), "d")
    f.dim((32, 56), (120, 56), -18, "L_s")
    f.add(arc=pt((26, 50)), radius=44, **{"from": 240, "to": 295}, head=True, label="n")
    return "disc on a shaft (torsional impact)"


def stepped_bar(f):
    """A bar of up to three lengths in series, each its own area, pulled at its ends."""
    f.width = 160
    segs = [(10, 60, 13), (60, 80, 7), (80, 135, 10)]
    pts = []
    for x0, x1, h in segs:
        pts += [(x0, 50 - h), (x1, 50 - h)]
    for x0, x1, h in reversed(segs):
        pts += [(x1, 50 + h), (x0, 50 + h)]
    f.poly(pts)
    for k, (x0, x1, h) in enumerate(segs, 1):
        f.add(line=[pt((x0, 50 + h + 2)), pt((x0, 82))], dashed=True)
        f.dim((x0, 80), (x1, 80), 0, f"L_{k}")
        f.leader(((x0 + x1) / 2, 50 - h), ((x0 + x1) / 2 + 6, 22 - (k % 2) * 6), f"A_{k}")
    f.add(line=[pt((135, 62)), pt((135, 82))], dashed=True)
    if f.name("P"):
        f.add(arrow=[pt((137, 50)), pt((153, 50))], label="P")
    f.add(arrow=[pt((8, 50)), pt((-8, 50))])
    return "stepped bar (impact)"


# ---- GD&T


def boundaries(f):
    """A feature of size, its axis's tolerance zone, its inner and outer boundaries."""
    f.width = 120
    c = (50, 50)
    f.add(disc=pt(c), radius=32, fill=False, dashed=True)
    f.add(disc=pt(c), radius=26, fill=False)
    f.add(disc=pt(c), radius=20, fill=False, dashed=True)
    f.add(disc=pt(c), radius=3, accent=True)
    f.leader(polar(c, 20, 135), (14, 12), "IB")
    f.leader(polar(c, 32, 30), (96, 22), "OB")
    f.leader((52, 52), (96, 62), "t")
    f.dim((24, 50), (76, 50), -38, "AS")
    return "feature boundaries"


def coaxial(f):
    """A part with two coaxial bores and the stepped shaft that fits them, apart."""
    f.width = 165
    for s in (1, -1):
        f.poly([(10, 50 - s * 34), (70, 50 - s * 34), (70, 50 - s * 12), (40, 50 - s * 12), (40, 50 - s * 20), (10, 50 - s * 20)])
    f.dim((25, 70), (25, 30), 0, "H_1")
    f.dim((55, 62), (55, 38), 0, "H_2")
    f.poly([(92, 32), (122, 32), (122, 40), (150, 40), (150, 60), (122, 60), (122, 68), (92, 68)], accent=True)
    f.add(line=[pt((86, 50)), pt((156, 50))], dashed=True)
    f.dim((92, 68), (92, 32), 6, "F_1")
    f.dim((150, 40), (150, 60), 6, "F_2")
    for x, t in ((40, "T_1"), (121, "T_2")):
        if f.name(t):
            f.add(note=pt((x, 94)), label=t)
    return "coaxial bores and shaft"


def coord_zone(f):
    """A ± square about the nominal position and the round zones through and inside it."""
    f.width = 120
    c, hx, hy = (55, 50), 22, 22
    f.add(disc=pt(c), radius=34, fill=False, accent=True)
    f.add(disc=pt(c), radius=math.hypot(hx, hy), fill=False, dashed=True)
    f.add(box=[pt((c[0] - hx, c[1] - hy)), pt((c[0] + hx, c[1] + hy))], fill=False)
    f.add(disc=pt(c), radius=hx, fill=False, dashed=True)
    f.dim(c, (c[0] + hx, c[1]), 0, "t_x")
    f.dim(c, (c[0], c[1] - hy), 0, "t_y")
    f.leader(polar(c, 34, 135), (12, 10), "T")
    f.leader(polar(c, math.hypot(hx, hy), 225), (12, 90), "T_c")
    f.leader(polar(c, hx, -60), (98, 92), "T_i")
    return "± square and zones"


def true_position(f):
    """Datum axes, the basic (true) position, the measured centre and the zone."""
    f.width = 130
    o, tp, mc = (16, 86), (66, 42), (75, 35)
    f.add(line=[pt(o), pt((122, o[1]))])
    f.add(line=[pt(o), pt((o[0], 8))])
    f.add(line=[pt((tp[0], tp[1] + 16)), pt((tp[0], o[1]))], dashed=True)
    f.add(line=[pt((tp[0] - 16, tp[1])), pt((o[0], tp[1]))], dashed=True)
    f.add(disc=pt(tp), radius=14, fill=False, accent=True)
    f.add(disc=pt(mc), radius=22, fill=False)
    if f.name("r"):
        f.add(line=[pt(tp), pt(mc)], label="r")
    f.dim(o, (tp[0], o[1]), -7, "X")
    f.dim(o, (o[0], tp[1]), 7, "Y")
    f.leader(polar(tp, 14, 225), (36, 66), "t")
    f.leader(polar(mc, 22, 20), (110, 18), "AS")
    return "true position"


# ---- Kinematics


def kinematics(f):
    """A body moving in a straight line from one speed to another over a distance."""
    f.width = 140
    f.add(ground=[pt((6, 70)), pt((134, 70))])
    f.add(box=[pt((14, 56)), pt((30, 70))], fill=False, dashed=True)
    f.add(box=[pt((104, 56)), pt((120, 70))])
    f.add(arrow=[pt((22, 48)), pt((36, 48))], label="u")
    f.add(arrow=[pt((112, 48)), pt((132, 48))], label="v")
    f.add(arrow=[pt((58, 36)), pt((76, 36))], label="a")
    f.dim((22, 86), (112, 86), 0, "s")
    f.add(line=[pt((22, 72)), pt((22, 90))], dashed=True)
    f.add(line=[pt((112, 72)), pt((112, 90))], dashed=True)
    f.add(note=pt((22, 98)), text="start")
    f.add(note=pt((112, 98)), text="end")
    return "straight-line motion"


# ---- Fluids


def falling_sphere(f):
    """A sphere falling at its terminal speed through a fluid."""
    f.add(box=[pt((10, 8)), pt((90, 96))], accent=True)
    c = (50, 42)
    f.add(disc=pt(c), radius=14)
    f.dim((36, 28), (64, 28), 4, "d")
    f.add(arrow=[pt((50, 58)), pt((50, 80))], label="v_t")
    f.add(arrow=[pt((74, 52)), pt((74, 34))], text="drag")
    f.leader((58, 50), (70, 64), "ρ_b")
    f.add(note=pt((20, 88)), label="ρ")
    f.add(note=pt((32, 88)), label="μ")
    return "falling sphere"


def immersed(f):
    """A body held under the surface: its weight and the buoyant force."""
    f.add(box=[pt((8, 25)), pt((102, 92))], accent=True)
    f.add(line=[pt((8, 25)), pt((102, 25))])
    f.add(box=[pt((34, 44)), pt((70, 70))])
    f.add(arrow=[pt((60, 44)), pt((60, 14))], label="F_B")
    f.add(arrow=[pt((44, 70)), pt((44, 96))], label="W")
    f.leader((70, 50), (84, 38), "V")
    f.leader((70, 64), (84, 76), "ρ_b")
    f.add(note=pt((18, 84)), label="ρ_f")
    return "immersed body"


def floating_box(f):
    """A box floating upright: beam, depth, draft, freeboard; keel, G, B and M with their heights."""
    f.width = 165
    wl, keel, top, x0, x1 = 48, 76, 24, 34, 94
    f.add(box=[pt((4, wl)), pt((112, 96))], accent=True)
    f.add(line=[pt((4, wl)), pt((112, wl))])
    f.add(box=[pt((x0, top)), pt((x1, keel))])
    g, b, m = (64, 56), (64, 62), (64, 32)
    g, b = (64, 53), (64, 63)
    for p, t in ((g, "G"), (b, "CB"), (m, "M")):
        f.add(disc=pt(p), radius=1.3, accent=True)
        f.add(note=pt((p[0] - 6, p[1])), text=t)
    f.dim((x0, top), (x1, top), 6, "B")
    f.dim((x0, keel), (x0, top), 8, "D")
    f.dim((x1, keel), (x1, wl), -6, "T")
    f.dim((x1, wl), (x1, top), -6, "f")
    f.add(line=[pt((108, keel)), pt((158, keel))], dashed=True)
    for y in (b[1], g[1], m[1]):
        f.add(line=[pt((108, y)), pt((158, y))], dashed=True)
    f.dim((118, keel), (118, b[1]), 0, "KB")
    f.dim((128, keel), (128, g[1]), 0, "KG")
    f.dim((140, b[1]), (140, m[1]), 0, "BM")
    f.dim((152, g[1]), (152, m[1]), 0, "GM")
    if f.name("L"):
        f.add(note=pt((58, 88)), text="length L into the page")
    if f.name("ρ_f"):
        f.add(note=pt((14, 88)), label="ρ_f")
    return "floating box"


def gate(f):
    """A plane gate in an inclined wall holding back liquid: depths, length, angle, force."""
    f.width = 160
    surf, th = 15, 60
    u = (math.cos(math.radians(th)), math.sin(math.radians(th)))  # down the slope (screen)
    nrm = (u[1], -u[0])  # the dry side
    bot = (96, 84)
    top_wall = (bot[0] - (bot[1] - surf) / u[1] * u[0], surf)
    end_wall = (bot[0] + 10 * u[0], bot[1] + 10 * u[1])
    L = 42
    gtop = (bot[0] - L * u[0], bot[1] - L * u[1])
    f.poly([(4, surf), top_wall, end_wall, (4, end_wall[1])], accent=True)
    f.add(line=[pt((4, surf)), pt((150, surf))])
    f.add(line=[pt(top_wall), pt(end_wall)], dashed=True)
    w = 1.6
    f.poly([(gtop[0] + w * nrm[0], gtop[1] + w * nrm[1]), (bot[0] + w * nrm[0], bot[1] + w * nrm[1]), (bot[0] - w * nrm[0], bot[1] - w * nrm[1]), (gtop[0] - w * nrm[0], gtop[1] - w * nrm[1])])
    f.dim(gtop, bot, -8, "L")
    cen = ((gtop[0] + bot[0]) / 2, (gtop[1] + bot[1]) / 2)
    cp = (gtop[0] + 0.58 * L * u[0], gtop[1] + 0.58 * L * u[1])
    f.add(arrow=[pt((cp[0] + 2.5 * nrm[0], cp[1] + 2.5 * nrm[1])), pt((cp[0] + 20 * nrm[0], cp[1] + 20 * nrm[1]))], label="F")
    f.add(arc=pt(top_wall), radius=12, **{"from": -th, "to": 0}, label="θ")
    for p in (bot, cen, cp):
        f.add(line=[pt((p[0] + 3, p[1])), pt((155, p[1]))], dashed=True)
    f.dim((124, surf), (124, cen[1]), 0, "h_c")
    f.dim((136, surf), (136, cp[1]), 0, "h_F")
    f.dim((148, surf), (148, bot[1]), 0, "H")
    f.marker(bot, "p_bot")
    f.add(note=pt((38, 6)), text="width b into the page; or a circle d")
    return "inclined gate"


# ---- Measurement


def cylinder(f):
    """A measured cylinder: diameter, height, mass."""
    f.add(box=[pt((32, 22)), pt((68, 84))])
    f.add(line=[pt((50, 14)), pt((50, 92))], dashed=True)
    f.dim((32, 22), (68, 22), 6, "d")
    f.dim((68, 22), (68, 84), 7, "h")
    f.leader((32, 64), (20, 72), "m")
    return "cylinder"


# ---- Fastening


def nasa_joint(f):
    """A bolted joint with the tension and shear loads the margins are taken against."""
    family = bolted_joint(f)
    cy = 50
    if f.name("P_sL"):
        f.add(arrow=[pt((41, 98)), pt((41, 84))])
        f.add(note=pt((50, 94)), label="P_sL")
        f.add(arrow=[pt((63, 2)), pt((63, 16))])
    f.leader((92, cy - 7), (104, cy - 22), "P_(p,nom)")
    return family


FAMILIES = [
    (r"^dynamics\.naturalFrequencies\.springMass$", spring_mass),
    (r"^dynamics\.torsional\.holzer$", disk_chain),
    (r"^dynamics\.naturalFrequencies\.beam$", beam_modes),
    (r"^dynamics\.naturalFrequencies\.bar$", bar_modes),
    (r"^dynamics\.naturalFrequencies\.rectangularPlate$", rect_plate),
    (r"^dynamics\.naturalFrequencies\.circularPlate$", circ_plate),
    (r"^dynamics\.balancing\.iso1940$", iso1940),
    (r"^dynamics\.balancing\.twoPlane$", two_plane),
    (r"^dynamics\.balancing\.singlePlane$", single_plane),
    (r"^mechanical\.impactLoading\.torsion$", torsion_impact),
    (r"^mechanical\.impactLoading\.energyCapacity$", stepped_bar),
    (r"^mechanical\.gdtBonus\.(rfs|mmc|lmc)$", boundaries),
    (r"^mechanical\.gdtFasteners\.coaxial$", coaxial),
    (r"^mechanical\.gdtPosition\.coordinates$", coord_zone),
    (r"^mechanical\.gdtPosition\.(cylindrical|spherical)$", true_position),
    (r"^physics\.kinematics\.(fromDistance|fromTime)$", kinematics),
    (r"^fluids\.drag\.sphereTerminal$", falling_sphere),
    (r"^fluids\.buoyancy\.immersed$", immersed),
    (r"^fluids\.buoyancy\.floatingBox$", floating_box),
    (r"^fluids\.depthPressure\.gate$", gate),
    (r"^measurement\.uncertainty\.productOfPowers$", cylinder),
    (r"^mechanical\.boltedJoint\.nasaMargins$", nasa_joint),
]
