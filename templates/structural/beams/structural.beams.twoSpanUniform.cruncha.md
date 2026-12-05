+++
cruncha-template = 2
id = "structural.beams.twoSpanUniform"
version = "1.2.0"
title = "Two equal continuous spans, uniform load: reactions, moments, deflection and diagrams"
summary = "Reactions, the moment over the middle support, the largest span moment and the largest deflection of a beam continuous over two equal spans under a uniform load on both, with shear, moment and deflection diagrams."
category = ["Structural engineering", "Beams"]
tags = ["beam", "continuous beam", "two-span", "uniform load", "UDL", "statically indeterminate", "deflection", "Roark", "shear diagram", "moment diagram", "chart"]
from = "lacewing:structural.beam"
license = "GPL-3.0-or-later"
inputs = ["w", "L", "E", "I"]
outputs = ["R_A", "R_B", "M_B", "M_pos", "x_m", "y_max", "M_peak", "M_hog", "y_peak"]

[[references]]
work = "Roark's Formulas for Stress and Strain (Young, Budynas)"
edition = "7th"
locator = "Table 8.1, case 2c (by symmetry each span of a two-span beam is a propped cantilever fixed at the middle support), p. 192"

[[references]]
work = "AISC Steel Construction Manual"
edition = "15th (2017)"
locator = "Table 3-23, case 12 (beam fixed at one end, supported at the other, uniformly distributed load), p. 3-211"

[[tests]]
name = "Two 3 m spans under 10 kN/m: 3wL/8, 10wL/8, 3wL/8"
source = "Lacewing Lab beam_test (continuous, two equal spans): end reactions 3wL/8 = 11.25 kN, middle 10wL/8 = 37.5 kN, moment over the middle support −wL²/8 = −11.25 kN·m; span moment 9wL²/128 and deflection by hand from Roark case 2c; checked against a stiffness solution"
inputs = { w = "10 kN/m", L = "3 m", E = "200 GPa", I = "1e8 mm^4" }
expect = { R_A = "11.25 kN", R_B = "37.5 kN", M_B = "-11.25 kN·m", M_pos = "6.328125 kN·m", x_m = "1.2646055 m", y_max = "0.21935293 mm", M_peak = "6.328125 kN·m", M_hog = "-11.25 kN·m", y_peak = "0.21935293 mm" }
tolerance = "1e-7"
checks = "pass"

[[tests]]
name = "AISC Manual Table 3-23, case 12 for each span: two 6 m spans under 5 kN/m"
source = "AISC Steel Construction Manual, 15th ed., Table 3-23 case 12 (beam fixed at one end, supported at the other, uniform load), p. 3-211, each span being that case by symmetry: R1 = 3wl/8 = 11.25 kN, the middle support twice R2 = 5wl/8, 37.5 kN; Mmax = wl²/8 = 22.5 kN·m over B; M1 = 9wl²/128 = 12.65625 kN·m; Δmax at x = l(1 + √33)/16 = 2.5292110 m, from the table's Δx = wx(l³ − 3lx² + 2x³)/48EI, 3.5096468 mm (the table's rounded wl⁴/185EI gives 3.5027 mm)"
basis = "table"
inputs = { w = "5 kN/m", L = "6 m", E = "200 GPa", I = "5e7 mm^4" }
expect = { R_A = "11.25 kN", R_B = "37.5 kN", M_B = "-22.5 kN·m", M_pos = "12.65625 kN·m", x_m = "2.529211 m", y_max = "3.5096468 mm", M_peak = "12.65625 kN·m", M_hog = "-22.5 kN·m", y_peak = "3.5096468 mm" }
tolerance = "1e-7"
checks = "pass"

[[tests]]
name = "Two 20 ft spans under 1.2 kip/ft, I = 510 in⁴"
source = "By hand: RA = 3 × 1.2 × 20/8 = 9 kips, RB = 10 × 1.2 × 20/8 = 30 kips, MB = −1.2 × 400/8 = −60 kip·ft, M+ = 9 × 1.2 × 400/128 = 33.75 kip·ft; ymax = 0.0054161 × 100 lbf/in × 240⁴/(29e6 × 510) = 0.12150 in"
inputs = { w = "1.2 kip/ft", L = "20 ft", E = "29000 ksi", I = "510 in^4" }
expect = { R_A = "9 kips", R_B = "30 kips", M_B = "-60 kip·ft", M_pos = "33.75 kip·ft", y_max = "0.1214969 in", M_peak = "33.75 kip·ft", M_hog = "-60 kip·ft", y_peak = "0.1214969 in" }
tolerance = "1e-7"
checks = "pass"

# Drawn by scripts/draw-figures.py (beam (two); ADR-0049); edit freely.
[figure]
width = 160
shapes = [
  { box = [[20, 48], [140, 52]] },
  { poly = [[20, 52], [15, 59], [25, 59]] },
  { ground = [[12, 59], [28, 59]] },
  { poly = [[80, 52], [75, 58], [85, 58]] },
  { disc = [77, 59.3], radius = 1.3, fill = false },
  { disc = [83, 59.3], radius = 1.3, fill = false },
  { ground = [[72, 60.6], [88, 60.6]] },
  { poly = [[140, 52], [135, 58], [145, 58]] },
  { disc = [137, 59.3], radius = 1.3, fill = false },
  { disc = [143, 59.3], radius = 1.3, fill = false },
  { ground = [[132, 60.6], [148, 60.6]] },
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
  { dimension = [[20, 8], [80, 8]], label = "L" },
  { dimension = [[80, 8], [140, 8]], label = "L" },
  { arrow = [[20, 86], [20, 64]] },
  { note = [27, 82], label = "R_A" },
  { arrow = [[140, 86], [140, 64]] },
  { note = [133, 82], label = "R_A" },
  { arrow = [[80, 86], [80, 64]] },
  { note = [87, 82], label = "R_B" },
  { poly = [[20, 50], [23.75, 55.93], [27.5, 60.34], [31.25, 63.37], [35, 65.19], [38.75, 65.95], [42.5, 65.82], [46.25, 64.95], [50, 63.5], [53.75, 61.63], [57.5, 59.49], [61.25, 57.25], [65, 55.06], [68.75, 53.08], [72.5, 51.48], [76.25, 50.4], [80, 50]], open = true, dashed = true },
  { poly = [[80, 50], [83.75, 50.4], [87.5, 51.48], [91.25, 53.08], [95, 55.06], [98.75, 57.25], [102.5, 59.49], [106.25, 61.63], [110, 63.5], [113.75, 64.95], [117.5, 65.82], [121.25, 65.95], [125, 65.19], [128.75, 63.37], [132.5, 60.34], [136.25, 55.93], [140, 50]], open = true, dashed = true },
  { marker = [45.2, 65.26], label = "y_max" },
  { line = [[45.2, 67.26], [45.2, 95]], dashed = true },
  { dimension = [[20, 93], [45.2, 93]], label = "x_m" },
]
+++

## Two equal continuous spans, uniform load

A prismatic beam continuous over three supports, A, B and C, with two equal spans L, carrying a uniform load w over both spans. Linear elastic, small deflections, shear deformation neglected, supports that don't settle. By symmetry the beam has no slope over the middle support, so each span behaves as a propped cantilever fixed at B (Roark Table 8.1, case 2c). Moments are positive sagging; the deflection is a magnitude, downward.

Loading only one span (pattern loading for a live load) gives a larger span moment and a smaller support moment than this; this template is for the full load on both spans.

### Beam and load

```calc {description="Uniform load on both spans, including self-weight"}
w = 10 kN/m_
```

```calc {description="Each span, centre to centre of supports"}
L = 3 m_
```

```calc {description="Modulus of elasticity"}
E = 200 GPa_
```

```calc {description="Second moment of area about the bending axis"}
I = 1e8 mm⁴_
```

### Reactions and moments

```calc
> Reaction at each end support, A and C
R_A = 3 × w × L / 8 = ?? kN
> Reaction at the middle support B
R_B = 10 × w × L / 8 = ?? kN
> Moment over the middle support (hogging), the largest moment
M_B = -w × L^2 / 8 = ?? kN·m
> Largest sagging moment, at 3L/8 from each end
M_pos = 9 × w × L^2 / 128 = ?? kN·m
```

The largest shear is 5wL/8, on either side of B.

### Deflection

```calc
> Position of the largest deflection, from an end support
x_m = L × (1 + sqrt(33)) / 16 = ?? m
> Largest deflection, in each span
y_max = w × x_m × (L^3 - 3 × L × x_m^2 + 2 × x_m^3) / (48 × E × I) = ?? mm
```

### Diagrams

Both spans are plotted, from A to C. The shear jumps by R_B over the middle support, and the moment is two parabolas meeting at M_B over it. The deflection is drawn downward as a positive magnitude, as the results give it. The diagrams are live charts of the functions below: point at one to read V, M or y at that x, worked out by the engine, and they follow the inputs.

```calc {description="Shear at x from A, over both spans: up by R_B past B"}
V(x, w, L, R_A, R_B) = { R_A - w × x if x < L; R_A - w × x + R_B otherwise }
```

```calc {description="Moment at x from A, positive sagging"}
M(x, w, L, R_A, R_B) = { R_A × x - w × x^2 / 2 if x < L; R_A × x - w × x^2 / 2 + R_B × (x - L) otherwise }
```

```calc {description="Deflection at x from A, downward"}
y(x, w, L, R_A, R_B, E, I) = { w × L^3 × x / (48 × E × I) - (R_A × x^3 / 6 - w × x^4 / 24) / (E × I) if x < L; w × L^3 × x / (48 × E × I) - (R_A × x^3 / 6 - w × x^4 / 24 + R_B × (x - L)^3 / 6) / (E × I) otherwise }
```

```calc {description="Shear diagram along the beam, x from A"}
shear = plot(V(x, w, L, R_A, R_B), x, 0 'm', 2 × L) = ?? kN, m
```

```calc {description="Moment diagram along the beam, positive sagging, x from A"}
moment = plot(M(x, w, L, R_A, R_B), x, 0 'm', 2 × L) = ?? kN·m, m
```

```calc {description="Deflected shape along the beam: deflection downward, drawn as a positive magnitude, x from A"}
deflection = plot(y(x, w, L, R_A, R_B, E, I), x, 0 'm', 2 × L) = ?? mm, m
```

The diagrams' extremes, from the functions where they occur, should equal the closed-form values:

```calc {description="Largest sagging moment in the diagram: the supports and 3L/8 from each end, where the shear is zero"}
M_peak = max(M((0 'm'), w, L, R_A, R_B), M(3 × L / 8, w, L, R_A, R_B), M(L, w, L, R_A, R_B), M(13 × L / 8, w, L, R_A, R_B), M(2 × L, w, L, R_A, R_B)) = ?? kN·m
```

```calc {description="Largest hogging moment in the diagram"}
M_hog = min(M((0 'm'), w, L, R_A, R_B), M(3 × L / 8, w, L, R_A, R_B), M(L, w, L, R_A, R_B), M(13 × L / 8, w, L, R_A, R_B), M(2 × L, w, L, R_A, R_B)) = ?? kN·m
```

```calc {description="Largest deflection in the diagram, at x_m (and its mirror in the other span)"}
y_peak = y(x_m, w, L, R_A, R_B, E, I) = ?? mm
```
