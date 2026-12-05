+++
cruncha-template = 2
id = "structural.beams.cantileverUniform"
version = "1.2.0"
title = "Cantilever, uniform load: reaction, fixed-end moment, slope, deflection and diagrams"
summary = "Reaction and moment at the fixed end, and the slope and deflection at the free end, of a cantilever under a uniform load over its whole length (Roark Table 8.1, case 2a), with shear, moment and deflection diagrams."
category = ["Structural engineering", "Beams"]
tags = ["beam", "cantilever", "uniform load", "UDL", "deflection", "moment", "Roark", "shear diagram", "moment diagram", "chart"]
from = "lacewing:structural.beam"
license = "GPL-3.0-or-later"
inputs = ["w", "L", "E", "I"]
outputs = ["R_A", "M_A", "θ_tip", "y_tip", "M_hog", "y_peak"]

[[references]]
work = "Roark's Formulas for Stress and Strain (Young, Budynas)"
edition = "7th"
locator = "Table 8.1, case 2a (distributed load, left end free, right end fixed; uniform over the whole length), p. 191"

[[tests]]
name = "Roark 8.1 case 2a: 10 kN/m on a 6 m cantilever, EI = 2 × 10⁷ N·m²"
source = "Lacewing Lab beam_test (Roark 7th Table 8.1 case 2a): M = −wl²/2 = −180 kN·m, y = wl⁴/(8EI) = 81 mm; θ = wl³/(6EI) = 0.018 by hand. Checked against a stiffness solution; the formulas were checked in the Roark 7th PDF, Table 8.1"
inputs = { w = "10 kN/m", L = "6 m", E = "200 GPa", I = "1e8 mm^4" }
expect = { R_A = "60 kN", M_A = "-180 kN·m", "θ_tip" = "0.018", y_tip = "81 mm", M_hog = "-180 kN·m", y_peak = "81 mm" }
tolerance = "1e-9"
checks = "pass"

[[tests]]
name = "500 lbf/ft on a 12 ft cantilever, I = 510 in⁴"
source = "By hand: R = 6 kips, M = −0.5 × 12²/2 = −36 kip·ft; y = (500/12) × 144⁴/(8 × 29e6 × 510) = 0.15142 in; θ = (500/12) × 144³/(6 × 29e6 × 510) = 0.0014020"
inputs = { w = "500 lbf/ft", L = "12 ft", E = "29000 ksi", I = "510 in^4" }
expect = { R_A = "6 kips", M_A = "-36 kip·ft", "θ_tip" = "0.0014020284", y_tip = "0.15141907 in", M_hog = "-36 kip·ft", y_peak = "0.15141907 in" }
tolerance = "1e-7"
checks = "pass"

# Drawn by scripts/draw-figures.py (beam (cantilever); ADR-0049); edit freely.
[figure]
width = 160
shapes = [
  { box = [[20, 48], [140, 52]] },
  { ground = [[20, 38], [20, 62]], side = "left" },
  { line = [[20, 30], [140, 30]] },
  { arrow = [[22, 30], [22, 47.5]] },
  { arrow = [[36.5, 30], [36.5, 47.5]] },
  { arrow = [[51, 30], [51, 47.5]] },
  { arrow = [[65.5, 30], [65.5, 47.5]] },
  { arrow = [[80, 30], [80, 47.5]] },
  { arrow = [[94.5, 30], [94.5, 47.5]] },
  { arrow = [[109, 30], [109, 47.5]] },
  { arrow = [[123.5, 30], [123.5, 47.5]] },
  { arrow = [[138, 30], [138, 47.5]] },
  { note = [80, 25], label = "w" },
  { dimension = [[20, 8], [140, 8]], label = "L" },
  { arrow = [[21.5, 86], [21.5, 52.5]] },
  { note = [28, 82], label = "R_A" },
  { arc = [20, 50], radius = 13, from = -62, to = -10, head = true, label = "M_A" },
  { poly = [[20, 50], [25, 50.04], [30, 50.14], [35, 50.31], [40, 50.55], [45, 50.85], [50, 51.2], [55, 51.61], [60, 52.07], [65, 52.58], [70, 53.14], [75, 53.74], [80, 54.38], [85, 55.05], [90, 55.76], [95, 56.49], [100, 57.26], [105, 58.05], [110, 58.86], [115, 59.69], [120, 60.53], [125, 61.39], [130, 62.25], [135, 63.13], [140, 64]], open = true, dashed = true },
  { marker = [140, 64], label = "y_tip" },
]
+++

## Cantilever, uniform load

A prismatic beam built in at its left end A and free at the other, carrying a uniform load w over its whole length (Roark Table 8.1, case 2a). Linear elastic, small deflections, shear deformation neglected. Load the beam's self-weight into w if it matters. Deflection and slope are magnitudes, deflection downward; the moment at the fixed end is negative (hogging).

### Beam and load

```calc {description="Uniform load, including self-weight"}
w = 10 kN/m_
```

```calc {description="Length of the cantilever"}
L = 6 m_
```

```calc {description="Modulus of elasticity"}
E = 200 GPa_
```

```calc {description="Second moment of area about the bending axis"}
I = 1e8 mm⁴_
```

### Results

```calc
> Reaction at the fixed end, and the largest shear
R_A = w × L = ?? kN
> Moment at the fixed end (hogging)
M_A = -w × L^2 / 2 = ?? kN·m
> Slope at the free end
θ_tip = w × L^3 / (6 × E × I) = ??
> Deflection at the free end
y_tip = w × L^4 / (8 × E × I) = ?? mm
```

### Diagrams

The shear falls linearly from wL at the fixed end to zero at the tip, and the moment is a parabola from M_A to zero. The deflection is drawn downward as a positive magnitude, as the results give it. The diagrams are live charts of the functions below: point at one to read V, M or y at that x, worked out by the engine, and they follow the inputs.

```calc {description="Shear at x from the fixed end"}
V(x, w, R_A) = R_A - w × x
```

```calc {description="Moment at x from the fixed end, positive sagging"}
M(x, w, R_A, M_A) = M_A + R_A × x - w × x^2 / 2
```

```calc {description="Deflection at x from the fixed end, downward"}
y(x, w, R_A, M_A, E, I) = -(M_A × x^2 / 2 + R_A × x^3 / 6 - w × x^4 / 24) / (E × I)
```

```calc {description="Shear diagram along the beam, x from A"}
shear = plot(V(x, w, R_A), x, 0 'm', L) = ?? kN, m
```

```calc {description="Moment diagram along the beam, positive sagging, x from A"}
moment = plot(M(x, w, R_A, M_A), x, 0 'm', L) = ?? kN·m, m
```

```calc {description="Deflected shape along the beam: deflection downward, drawn as a positive magnitude, x from A"}
deflection = plot(y(x, w, R_A, M_A, E, I), x, 0 'm', L) = ?? mm, m
```

The diagrams' extremes, from the functions at the fixed end and the tip, should equal the closed-form values:

```calc {description="Largest hogging moment in the diagram: the moment rises from the fixed end to the tip"}
M_hog = min(M((0 'm'), w, R_A, M_A), M(L, w, R_A, M_A)) = ?? kN·m
```

```calc {description="Largest deflection in the diagram, at the free end"}
y_peak = y(L, w, R_A, M_A, E, I) = ?? mm
```
