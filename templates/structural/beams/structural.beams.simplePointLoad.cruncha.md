+++
cruncha-template = 2
id = "structural.beams.simplePointLoad"
version = "1.2.0"
title = "Simply supported beam, point load: reactions, moment, slopes, deflection and diagrams"
summary = "Reactions, the moment under the load, the end slopes, the deflection under the load and the largest deflection of a simply supported beam carrying one concentrated load anywhere on its span (Roark Table 8.1, case 1e), with shear, moment and deflection diagrams."
category = ["Structural engineering", "Beams"]
tags = ["beam", "simply supported", "point load", "concentrated load", "deflection", "moment", "Roark", "shear diagram", "moment diagram", "chart"]
from = "lacewing:structural.beam"
license = "GPL-3.0-or-later"
inputs = ["P", "a", "L", "E", "I"]
outputs = ["R_A", "R_B", "M_max", "θ_A", "θ_B", "y_P", "y_max", "x_m", "M_peak", "y_peak"]

[[references]]
work = "Roark's Formulas for Stress and Strain (Young, Budynas)"
edition = "7th"
locator = "Table 8.1, case 1e (concentrated intermediate load, both ends simply supported), p. 190"

[[tests]]
name = "Roark 8.1 case 1e: 10 kN at 2 m on a 6 m span, EI = 2 × 10⁷ N·m²"
source = "Lacewing Lab beam_test (Roark 7th Table 8.1 case 1e): RA = W(l − a)/l = 6.6667 kN, M = RA·a = 13.333 kN·m, θA = Wa(2l − a)(l − a)/(6EIl) = 0.0011111, ymax = Wa/(3EIl)·((l² − a²)/3)^1.5 = 1.9354 mm. Checked against a stiffness solution (600 elements); the formulas were checked in the Roark 7th PDF, Table 8.1"
inputs = { P = "10 kN", a = "2 m", L = "6 m", E = "200 GPa", I = "1e8 mm^4" }
expect = { R_A = "6.6666667 kN", R_B = "3.3333333 kN", M_max = "13.333333 kN·m", "θ_A" = "0.0011111111", "θ_B" = "0.00088888889", y_P = "1.7777778 mm", y_max = "1.9353993 mm", x_m = "3.2659863 m", M_peak = "13.333333 kN·m", y_peak = "1.9353993 mm" }
tolerance = "1e-7"
checks = "pass"

[[tests]]
name = "12 kips at 8 ft on a 24 ft span, W-shape with I = 510 in⁴"
source = "By hand: b = 16 ft, RA = 12 × 16/24 = 8 kips, M = 8 × 8 = 64 kip·ft; EI = 29 000 ksi × 510 in⁴; yP = 12 000 × 96² × 192²/(3 EI × 288) = 0.31904 in; ymax = 12 000 × 96 × ((288² − 96²)/3)^1.5/(3 EI × 288) = 0.34733 in at 156.77 in from the far support"
inputs = { P = "12 kips", a = "8 ft", L = "24 ft", E = "29000 ksi", I = "510 in^4" }
expect = { R_A = "8 kips", R_B = "4 kips", M_max = "64 kip·ft", y_P = "0.31903935 in", y_max = "0.34732605 in", x_m = "156.76734 in", M_peak = "64 kip·ft", y_peak = "0.34732605 in" }
tolerance = "1e-7"
checks = "pass"

[[tests]]
name = "Load past mid-span: the formulas mirror"
source = "By hand: the 6 m beam with the load at 4 m is case 1e turned end for end: RA and RB swap (3.3333, 6.6667 kN), the largest deflection is the same 1.9354 mm"
inputs = { P = "10 kN", a = "4 m", L = "6 m", E = "200 GPa", I = "1e8 mm^4" }
expect = { R_A = "3.3333333 kN", R_B = "6.6666667 kN", M_max = "13.333333 kN·m", "θ_A" = "0.00088888889", "θ_B" = "0.0011111111", y_max = "1.9353993 mm", M_peak = "13.333333 kN·m", y_peak = "1.9353993 mm" }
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
  { arrow = [[62, 24], [62, 47.5]] },
  { note = [67, 26], label = "P" },
  { dimension = [[20, 16], [62, 16]], label = "a" },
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

## Simply supported beam, point load

A prismatic beam on a pin and a roller, carrying one concentrated load P at a distance a from the left support A (Roark Table 8.1, case 1e). Linear elastic, small deflections, shear deformation neglected. Loads are positive downward; deflections and slopes are given as magnitudes, deflection downward. For several loads, superpose the results of each (the largest deflections of separate loads don't add, because they occur at different places).

### Beam and load

```calc {description="Concentrated load, downward"}
P = 10 kN_
```

```calc {description="Distance of the load from the left support A"}
a = 2 m_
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

```calc {description="Distance of the load from the right support B"}
b = L - a = ?? m
```

```calc
> Reaction at A
R_A = P × b / L = ?? kN
> Reaction at B
R_B = P × a / L = ?? kN
> Largest moment, under the load
M_max = P × a × b / L = ?? kN·m
```

### Slopes and deflection

The largest deflection lies between the load and mid-span, on the side of the longer segment. With c the shorter of a and b, it occurs at x_m = √((L² − c²)/3) from the support farther from the load.

```calc
> End slope at A
θ_A = P × a × b × (L + b) / (6 × E × I × L) = ??
> End slope at B
θ_B = P × a × b × (L + a) / (6 × E × I × L) = ??
> Deflection under the load
y_P = P × a^2 × b^2 / (3 × E × I × L) = ?? mm
```

```calc {description="Shorter of the two segments"}
c = min(a, b) = ?? m
```

```calc
> Position of the largest deflection, from the support farther from the load
x_m = sqrt((L^2 - c^2) / 3) = ?? m
> Largest deflection
y_max = P × c × ((L^2 - c^2) / 3)^1.5 / (3 × E × I × L) = ?? mm
```

### Diagrams

The shear steps down by P under the load, the moment is two straight lines meeting at the load, and the deflection is the two cubics of case 1e. The deflection is drawn downward as a positive magnitude, as the results give it. The diagrams are live charts of the functions below: point at one to read V, M or y at that x, worked out by the engine, and they follow the inputs.

```calc {description="Shear at x from A: R_A, less P past the load"}
V(x, a, P, R_A) = { R_A if x < a; R_A - P otherwise }
```

```calc {description="Moment at x from A, positive sagging"}
M(x, a, P, R_A) = { R_A × x if x < a; R_A × x - P × (x - a) otherwise }
```

```calc {description="Deflection at x from A, downward (the two cubics of case 1e)"}
y(x, a, P, R_A, θ_A, E, I) = { θ_A × x - R_A × x^3 / (6 × E × I) if x < a; θ_A × x - (R_A × x^3 - P × (x - a)^3) / (6 × E × I) otherwise }
```

```calc {description="Shear diagram along the beam, x from A"}
shear = plot(V(x, a, P, R_A), x, 0 'm', L) = ?? kN, m
```

```calc {description="Moment diagram along the beam, positive sagging, x from A"}
moment = plot(M(x, a, P, R_A), x, 0 'm', L) = ?? kN·m, m
```

```calc {description="Deflected shape along the beam: deflection downward, drawn as a positive magnitude, x from A"}
deflection = plot(y(x, a, P, R_A, θ_A, E, I), x, 0 'm', L) = ?? mm, m
```

The diagrams' peaks, from the functions where they occur, should equal the closed-form values:

```calc {description="Where the deflection peaks, from A"}
x_y = { L - x_m if a ≤ b; x_m otherwise } = ?? m
```

```calc {description="Largest sagging moment in the diagram: its ends and the point under the load"}
M_peak = max(M((0 'm'), a, P, R_A), M(a, a, P, R_A), M(L, a, P, R_A)) = ?? kN·m
```

```calc {description="Largest deflection in the diagram, at x_y"}
y_peak = y(x_y, a, P, R_A, θ_A, E, I) = ?? mm
```

### Checks

```calc
@test 0 'm' ≤ a ≤ L
```
