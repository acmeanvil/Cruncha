+++
cruncha-template = 2
id = "structural.beams.simpleTriangular"
version = "1.2.0"
title = "Simply supported beam, triangular load: reactions, moment, slopes, deflection and diagrams"
summary = "Reactions, the largest moment and where it occurs, the end slopes and the largest deflection of a simply supported beam under a load that rises linearly from zero at one support to w at the other (Roark Table 8.1, case 2e with a uniformly increasing load), with shear, moment and deflection diagrams."
category = ["Structural engineering", "Beams"]
tags = ["beam", "simply supported", "triangular load", "linearly varying load", "hydrostatic", "deflection", "moment", "Roark", "shear diagram", "moment diagram", "chart"]
from = "lacewing:structural.beam"
license = "GPL-3.0-or-later"
inputs = ["w", "L", "E", "I"]
outputs = ["R_A", "R_B", "M_max", "x_M", "θ_A", "θ_B", "x_m", "y_max", "M_peak", "y_peak"]

[[references]]
work = "Roark's Formulas for Stress and Strain (Young, Budynas)"
edition = "7th"
locator = "Table 8.1, case 2e (distributed load, both ends simply supported; uniformly increasing load, a = 0, w_a = 0), p. 193"

[[tests]]
name = "Roark 8.1 case 2e, increasing load: 0 to 10 kN/m over 6 m, EI = 2 × 10⁷ N·m²"
source = "Lacewing Lab beam_test (Roark 7th Table 8.1 case 2e, uniformly increasing): RA = wl/6 = 10 kN, RB = wl/3 = 20 kN, Mmax ≈ 0.0641wl² (exact wl²/(9√3) = 23.094 kN·m), ymax: Roark prints 0.00653wl⁴/EI at 0.5195l; the exact 0.0065222 at 0.5193l gives 4.2264 mm. Checked against a stiffness solution; the formulas were checked in the Roark 7th PDF, Table 8.1"
inputs = { w = "10 kN/m", L = "6 m", E = "200 GPa", I = "1e8 mm^4" }
expect = { R_A = "10 kN", R_B = "20 kN", M_max = "23.094011 kN·m", x_M = "3.4641016 m", "θ_A" = "0.0021", "θ_B" = "0.0024", x_m = "3.1159777 m", y_max = "4.2263754 mm", M_peak = "23.094011 kN·m", y_peak = "4.2263754 mm" }
tolerance = "1e-7"
checks = "pass"

[[tests]]
name = "0 to 1.2 kip/ft over 24 ft, I = 510 in⁴"
source = "By hand: RA = 1.2 × 24/6 = 4.8 kips, RB = 9.6 kips, Mmax = 1.2 × 576/(9√3) = 44.341 kip·ft at 24/√3 = 13.856 ft; ymax = 0.0065222 × 100 lbf/in × 288⁴/(29e6 × 510) = 0.30339 in"
inputs = { w = "1.2 kip/ft", L = "24 ft", E = "29000 ksi", I = "510 in^4" }
expect = { R_A = "4.8 kips", R_B = "9.6 kips", M_max = "44.340501 kip·ft", x_M = "13.856406 ft", y_max = "0.30338551 in", M_peak = "44.340501 kip·ft", y_peak = "0.30338551 in" }
tolerance = "1e-7"
checks = "pass"

# Drawn by scripts/draw-figures.py (beam (simple); ADR-0049); edit freely.
[figure]
width = 160
shapes = [
  { box = [[20, 48], [140, 52]] },
  { poly = [[20, 52], [15, 59], [25, 59]] },
  { ground = [[12, 59], [28, 59]] },
  { poly = [[140, 52], [135, 58], [145, 58]] },
  { disc = [137, 59.3], radius = 1.3, fill = false },
  { disc = [143, 59.3], radius = 1.3, fill = false },
  { ground = [[132, 60.6], [148, 60.6]] },
  { line = [[20, 48], [140, 26]] },
  { arrow = [[40, 44.33], [40, 47.5]] },
  { arrow = [[60, 40.67], [60, 47.5]] },
  { arrow = [[80, 37], [80, 47.5]] },
  { arrow = [[100, 33.33], [100, 47.5]] },
  { arrow = [[120, 29.67], [120, 47.5]] },
  { arrow = [[140, 26], [140, 47.5]] },
  { note = [146, 26], label = "w" },
  { dimension = [[20, 8], [140, 8]], label = "L" },
  { arrow = [[20, 86], [20, 64]] },
  { note = [27, 82], label = "R_A" },
  { arrow = [[140, 86], [140, 64]] },
  { note = [133, 82], label = "R_B" },
  { poly = [[20, 50], [25, 52.56], [30, 54.89], [35, 57], [40, 58.89], [45, 60.56], [50, 62], [55, 63.22], [60, 64.22], [65, 65], [70, 65.56], [75, 65.89], [80, 66], [85, 65.89], [90, 65.56], [95, 65], [100, 64.22], [105, 63.22], [110, 62], [115, 60.56], [120, 58.89], [125, 57], [130, 54.89], [135, 52.56], [140, 50]], open = true, dashed = true },
  { marker = [80, 66], label = "y_max" },
  { line = [[80, 68], [80, 95]], dashed = true },
  { dimension = [[20, 93], [80, 93]], label = "x_m" },
]
+++

## Simply supported beam, triangular load

A prismatic beam on a pin and a roller, carrying a load that rises linearly from zero at the left support A to w at the right support B: a hydrostatic load on a wall panel, a soil or bin pressure, or a load tapering along a span (Roark Table 8.1, case 2e with a uniformly increasing load). Linear elastic, small deflections, shear deformation neglected. Deflections and slopes are magnitudes, deflection downward. The total load is wL/2.

### Beam and load

```calc {description="Load intensity at B (zero at A)"}
w = 10 kN/m_
```

```calc {description="Span between supports"}
L = 6 m_
```

```calc {description="Modulus of elasticity"}
E = 200 GPa_
```

```calc {description="Second moment of area about the bending axis"}
I = 1e8 mm⁴_
```

### Reactions and moment

```calc
> Reaction at A (the light end)
R_A = w × L / 6 = ?? kN
> Reaction at B (the heavy end), the largest shear
R_B = w × L / 3 = ?? kN
> Position of the largest moment, from A (zero shear)
x_M = L / sqrt(3) = ?? m
> Largest moment
M_max = w × L^2 / (9 × sqrt(3)) = ?? kN·m
```

### Slopes and deflection

The deflected shape is y = w x (7L⁴ − 10L²x² + 3x⁴)/(360EIL) from A; it peaks where x² = L²(1 − √(8/15)), at about 0.5193L.

```calc
> Slope at A
θ_A = 7 × w × L^3 / (360 × E × I) = ??
> Slope at B
θ_B = 8 × w × L^3 / (360 × E × I) = ??
> Position of the largest deflection, from A
x_m = L × sqrt(1 - sqrt(8 / 15)) = ?? m
> Largest deflection
y_max = w × x_m × (7 × L^4 - 10 × L^2 × x_m^2 + 3 × x_m^4) / (360 × E × I × L) = ?? mm
```

### Diagrams

The shear is a parabola from R_A to −R_B, crossing zero at x_M = L/√3 where the moment peaks. The deflection is drawn downward as a positive magnitude, as the results give it. The diagrams are live charts of the functions below: point at one to read V, M or y at that x, worked out by the engine, and they follow the inputs.

```calc {description="Shear at x from A"}
V(x, w, L, R_A) = R_A - w × x^2 / (2 × L)
```

```calc {description="Moment at x from A, positive sagging"}
M(x, w, L, R_A) = R_A × x - w × x^3 / (6 × L)
```

```calc {description="Deflection at x from A, downward"}
y(x, w, L, R_A, θ_A, E, I) = θ_A × x - (R_A × x^3 / 6 - w × x^5 / (120 × L)) / (E × I)
```

```calc {description="Shear diagram along the beam, x from A"}
shear = plot(V(x, w, L, R_A), x, 0 'm', L) = ?? kN, m
```

```calc {description="Moment diagram along the beam, positive sagging, x from A"}
moment = plot(M(x, w, L, R_A), x, 0 'm', L) = ?? kN·m, m
```

```calc {description="Deflected shape along the beam: deflection downward, drawn as a positive magnitude, x from A"}
deflection = plot(y(x, w, L, R_A, θ_A, E, I), x, 0 'm', L) = ?? mm, m
```

The diagrams' peaks, from the functions where they occur, should equal the closed-form values:

```calc {description="Largest sagging moment in the diagram: its ends and x_M, where the shear is zero"}
M_peak = max(M((0 'm'), w, L, R_A), M(x_M, w, L, R_A), M(L, w, L, R_A)) = ?? kN·m
```

```calc {description="Largest deflection in the diagram, at x_m"}
y_peak = y(x_m, w, L, R_A, θ_A, E, I) = ?? mm
```
