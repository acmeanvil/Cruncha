# SPDX-License-Identifier: GPL-3.0-or-later
"""Materials (ADR-0049 §5): a schematic stress–strain curve."""

from .base import Fig, pt  # noqa: F401


def stress_strain(f):
    """A Ramberg–Osgood curve on stress–strain axes: E as the initial slope, σ_y where the
    0.2 % offset line meets the curve, σ_max at its end. Not to scale."""
    o = (14, 86)

    def at(s):
        # s = σ/σ_y; elastic part 12 units at yield, the 0.002 offset 8 units.
        return (o[0] + 12 * s + 8 * s**8, o[1] - 50 * s)

    f.add(line=[pt(o), pt((104, o[1]))])
    f.add(line=[pt(o), pt((o[0], 8))])
    f.add(note=pt((104, 93)), text="ε")
    f.add(note=pt((8, 10)), text="σ")
    f.poly([at(k * 1.3 / 30) for k in range(31)], open=True, accent=True)
    # The 0.2 % offset line, parallel to the elastic part.
    f.add(line=[pt((o[0] + 8, o[1])), pt((o[0] + 8 + 12 * 1.2, o[1] - 50 * 1.2))], dashed=True)
    f.add(note=pt((o[0] + 4, 93)), text="0.2 %")
    f.leader((o[0] + 12 * 0.5, o[1] - 25), (o[0] + 18, o[1] - 14), "E")
    f.marker(at(1), "σ_y")
    f.marker(at(1.3), "σ_max")
    return "stress–strain curve"


FAMILIES = [
    (r"^materials\.rambergOsgood\.", stress_strain),
]
