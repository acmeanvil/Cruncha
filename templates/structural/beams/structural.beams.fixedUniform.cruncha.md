+++
cruncha-template = 2
id = "structural.beams.fixedUniform"
version = "1.2.0"
title = "Fixed-ended beam, uniform load: reactions, end and mid-span moments, deflection, diagrams"
summary = "Reactions, the fixed-end moments, the mid-span moment and the mid-span deflection of a beam built in at both ends under a uniform load over its whole span (Roark Table 8.1, case 2d), with shear, moment and deflection diagrams."
category = ["Structural engineering", "Beams"]
tags = ["beam", "fixed ends", "fixed-fixed", "built-in", "uniform load", "UDL", "fixed-end moment", "statically indeterminate", "Roark", "shear diagram", "moment diagram", "chart"]
from = "lacewing:structural.beam"
license = "GPL-3.0-or-later"
inputs = ["w", "L", "E", "I"]
outputs = ["R", "M_A", "M_mid", "y_max", "M_peak", "M_hog", "y_peak"]

[[references]]
work = "Roark's Formulas for Stress and Strain (Young, Budynas)"
edition = "7th"
locator = "Table 8.1, case 2d (distributed load, both ends fixed; uniform over the whole span), p. 193"

[[tests]]
name = "Roark 8.1 case 2d: 10 kN/m on a 6 m span, EI = 2 × 10⁷ N·m²"
source = "Lacewing Lab beam_test (Roark 7th Table 8.1 case 2d): M ends −wl²/12 = −30 kN·m, mid-span wl²/24 = 15 kN·m, ymax = wl⁴/(384EI) = 1.6875 mm. Checked against a stiffness solution; the formulas were checked in the Roark 7th PDF, Table 8.1"
inputs = { w = "10 kN/m", L = "6 m", E = "200 GPa", I = "1e8 mm^4" }
expect = { R = "30 kN", M_A = "-30 kN·m", M_mid = "15 kN·m", y_max = "1.6875 mm", M_peak = "15 kN·m", M_hog = "-30 kN·m", y_peak = "1.6875 mm" }
tolerance = "1e-9"
checks = "pass"

[[tests]]
name = "1.2 kip/ft on a 24 ft fixed-ended span, I = 510 in⁴"
source = "By hand: R = 14.4 kips, M ends = −1.2 × 576/12 = −57.6 kip·ft, mid-span 28.8 kip·ft, y = 100 lbf/in × 288⁴/(384 × 29e6 × 510) = 0.12114 in"
inputs = { w = "1.2 kip/ft", L = "24 ft", E = "29000 ksi", I = "510 in^4" }
expect = { R = "14.4 kips", M_A = "-57.6 kip·ft", M_mid = "28.8 kip·ft", y_max = "0.12113525 in", M_peak = "28.8 kip·ft", M_hog = "-57.6 kip·ft", y_peak = "0.12113525 in" }
tolerance = "1e-7"
checks = "pass"

# Drawn by scripts/draw-figures.py (beam (fixed); ADR-0049); edit freely.
[figure]
width = 160
shapes = [
  { box = [[20, 48], [140, 52]] },
  { ground = [[20, 38], [20, 62]], side = "left" },
  { ground = [[140, 38], [140, 62]], side = "right" },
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
  { arrow = [[20, 86], [20, 52.5]] },
  { note = [27, 82], label = "R" },
  { arrow = [[140, 86], [140, 52.5]] },
  { note = [133, 82], label = "R" },
  { arc = [20, 50], radius = 13, from = -62, to = -10, head = true, label = "M_A" },
  { arc = [140, 50], radius = 12, from = 260, to = 195, head = true },
  { poly = [[20, 50], [25, 50.41], [30, 51.49], [35, 53.06], [40, 54.94], [45, 56.96], [50, 59], [55, 60.93], [60, 62.64], [65, 64.06], [70, 65.12], [75, 65.78], [80, 66], [85, 65.78], [90, 65.12], [95, 64.06], [100, 62.64], [105, 60.93], [110, 59], [115, 56.96], [120, 54.94], [125, 53.06], [130, 51.49], [135, 50.41], [140, 50]], open = true, dashed = true },
  { marker = [80, 66], label = "y_max" },
]
+++

## Fixed-ended beam, uniform load

A prismatic beam built in at both ends, carrying a uniform load w over its whole span (Roark Table 8.1, case 2d). Linear elastic, small deflections, shear deformation neglected; the ends neither rotate nor move. Load the beam's self-weight into w if it matters. Moments are positive sagging; the deflection is a magnitude, downward. The end moment is the fixed-end moment a frame analysis starts from. The moment is zero at 0.2113L from each end.

### Beam and load

```calc {description="Uniform load, including self-weight"}
w = 10 kN/m_
```

```calc {description="Span between the fixed ends"}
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
> Each reaction, and the largest shear
R = w × L / 2 = ?? kN
> Moment at each end (hogging), the largest moment
M_A = -w × L^2 / 12 = ?? kN·m
> Moment at mid-span (sagging)
M_mid = w × L^2 / 24 = ?? kN·m
> Deflection at mid-span, the largest
y_max = w × L^4 / (384 × E × I) = ?? mm
```

### Diagrams

The shear falls linearly from R to −R; the moment is a parabola from −wL²/12 at the ends to wL²/24 at mid-span. The deflection is drawn downward as a positive magnitude, as the results give it. The diagrams are live charts of the functions below: point at one to read V, M or y at that x, worked out by the engine, and they follow the inputs.

```calc {description="Shear at x from A"}
V(x, w, R) = R - w × x
```

```calc {description="Moment at x from A, positive sagging"}
M(x, w, R, M_A) = M_A + R × x - w × x^2 / 2
```

```calc {description="Deflection at x from A, downward"}
y(x, w, R, M_A, E, I) = -(M_A × x^2 / 2 + R × x^3 / 6 - w × x^4 / 24) / (E × I)
```

```calc {description="Shear diagram along the beam, x from A"}
shear = plot(V(x, w, R), x, 0 'm', L) = ?? kN, m
```

```calc {description="Moment diagram along the beam, positive sagging, x from A"}
moment = plot(M(x, w, R, M_A), x, 0 'm', L) = ?? kN·m, m
```

```calc {description="Deflected shape along the beam: deflection downward, drawn as a positive magnitude, x from A"}
deflection = plot(y(x, w, R, M_A, E, I), x, 0 'm', L) = ?? mm, m
```

The diagrams' extremes, from the functions at the ends and mid-span, should equal the closed-form values:

```calc {description="Largest sagging moment in the diagram: its ends and mid-span"}
M_peak = max(M((0 'm'), w, R, M_A), M(L / 2, w, R, M_A), M(L, w, R, M_A)) = ?? kN·m
```

```calc {description="Largest hogging moment in the diagram"}
M_hog = min(M((0 'm'), w, R, M_A), M(L / 2, w, R, M_A), M(L, w, R, M_A)) = ?? kN·m
```

```calc {description="Largest deflection in the diagram, at mid-span"}
y_peak = y(L / 2, w, R, M_A, E, I) = ?? mm
```
