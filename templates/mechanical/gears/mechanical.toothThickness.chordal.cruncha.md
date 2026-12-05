+++
cruncha-template = 2
id = "mechanical.toothThickness.chordal"
version = "1.0.0"
title = "Gear tooth thickness: chordal thickness and addendum"
summary = "The chordal tooth thickness and chordal addendum of an external spur or helical gear for a gear tooth vernier caliper, AGMA 2002 Sec. 5: the arc thickness at the measuring circle a standard addendum below the tip, its helix angle there, and the straight-line thickness and the caliper's depth setting from the tip."
category = ["Mechanical engineering", "Gears"]
tags = ["gear", "spur gear", "helical gear", "tooth thickness", "chordal thickness", "chordal addendum", "gear tooth caliper", "vernier", "inspection", "AGMA 2002", "Machinery's Handbook"]
from = "lacewing:mechanical.toothThickness"
license = "GPL-3.0-or-later"
inputs = ["m_n", "φ_n", "ψ", "N", "x", "k_a"]
outputs = ["m_t", "φ_t", "ψ_b", "d", "d_b", "d_a", "s_n", "t_b", "r_m", "ψ_m", "t_m", "t_c", "a_c"]

[[references]]
work = "ANSI/AGMA 2002-B88, Tooth Thickness Specification and Measurement"
edition = "1988"
locator = "Sec. 4 (Eq. 4.11, base tooth thickness); Sec. 5, Eqs. 5.3 to 5.10 (chordal tooth thickness and chordal addendum)"

[[references]]
work = "Shigley's Mechanical Engineering Design (Budynas, Nisbett)"
edition = "10th"
locator = "Secs. 13-5 and 13-10: Eqs. 13-2, 13-6, 13-18, 13-19; Table 13-1"

[[references]]
work = "Machinery's Handbook (Oberg, Jones, Horton, Ryffel)"
edition = "26th"
locator = "Spur gearing: p. 2015 (tooth thickness of shifted teeth); p. 2016, chordal thicknesses and chordal addenda of milled full-depth teeth"

[[tests]]
name = "Machinery's chordal table: 12 teeth, 1 diametral pitch, 20°"
source = "Machinery's Handbook 26th, p. 2016, table of chordal thicknesses and chordal addenda of milled full-depth teeth, 1 diametral pitch, No. 8 cutter column (12 teeth): T = 1.5663 in, H = 1.0514 in (also Lacewing Lab geometry_test)"
basis = "table"
inputs = { m_n = "1 in", "φ_n" = "20°", "ψ" = "0°", N = "12", x = "0", k_a = "1" }
expect = { t_c = "1.5663 in", a_c = "1.0514 in" }
tolerance = "1e-4"

[[tests]]
name = "Machinery's chordal table: 21 teeth"
source = "Machinery's Handbook 26th, p. 2016, chordal thickness table, 1 diametral pitch, No. 5 cutter column (21 teeth): T = 1.5694 in, H = 1.0294 in (also Lacewing Lab geometry_test)"
basis = "table"
inputs = { m_n = "1 in", "φ_n" = "20°", "ψ" = "0°", N = "21", x = "0", k_a = "1" }
expect = { t_c = "1.5694 in", a_c = "1.0294 in" }
tolerance = "1e-4"

[[tests]]
name = "Machinery's chordal table: 55 teeth"
source = "Machinery's Handbook 26th, p. 2016, chordal thickness table, 1 diametral pitch, No. 2 cutter column (55 teeth): T = 1.5706 in, H = 1.0112 in (also Lacewing Lab geometry_test)"
basis = "table"
inputs = { m_n = "1 in", "φ_n" = "20°", "ψ" = "0°", N = "55", x = "0", k_a = "1" }
expect = { t_c = "1.5706 in", a_c = "1.0112 in" }
tolerance = "1e-4"

[[tests]]
name = "Hand check: helical 40 teeth, mn 2 mm, ψ 15°, shift +0.2"
source = "By hand: da = 87.622094 mm, rm = da/2 − 2 = 41.811047 mm, ψm = atan(2 rm sin 15°/(40 × 2)) = 15.138269°, tm = 2 rm(tb/db − inv(acos(db/(2 rm)))) = 3.2737971 mm, tc = 2 rm cos ψm sin(tm/(2 rm)) = 3.1593840 mm, ac = da/2 − rm cos(tm cos²ψm/(2 rm)) = 2.0278177 mm"
inputs = { m_n = "2 mm", "φ_n" = "20°", "ψ" = "15°", N = "40", x = "0.2", k_a = "1" }
expect = { m_t = "2.070552361 mm", "φ_t" = "20.64689649°", "ψ_b" = "14.07609542°", d = "82.82209443 mm", d_b = "77.50253405 mm", d_a = "87.62209443 mm", s_n = "3.432768841 mm", t_b = "4.60078296 mm", r_m = "41.811047 mm", "ψ_m" = "15.138269°", t_m = "3.2737971 mm", t_c = "3.1593840 mm", a_c = "2.0278177 mm" }
tolerance = "1e-6"

# Drawn by scripts/draw-figures.py (gear teeth; ADR-0049); edit freely.
[figure]
width = 140
shapes = [
  { poly = [[136.96, 88.73], [135.48, 87.61], [133.98, 86.52], [132.46, 85.45], [137.51, 69.61], [128.38, 64.34], [117.18, 76.63], [115.5, 75.85], [113.8, 75.1], [112.1, 74.37], [112.1, 74.37], [110.37, 73.68], [108.64, 73.01], [106.9, 72.37], [107.68, 55.77], [97.49, 53.03], [89.86, 67.81], [88.03, 67.49], [86.2, 67.2], [84.36, 66.94], [84.36, 66.94], [82.52, 66.71], [80.67, 66.52], [78.82, 66.35], [75.28, 50.11], [64.72, 50.11], [61.18, 66.35], [59.33, 66.52], [57.48, 66.71], [55.64, 66.94], [55.64, 66.94], [53.8, 67.2], [51.97, 67.49], [50.14, 67.81], [42.51, 53.03], [32.32, 55.77], [33.1, 72.37], [31.36, 73.01], [29.63, 73.68], [27.9, 74.37], [27.9, 74.37], [26.2, 75.1], [24.5, 75.85], [22.82, 76.63], [11.62, 64.34], [2.49, 69.61], [7.54, 85.45], [6.02, 86.52], [4.52, 87.61], [3.04, 88.73], [3.04, 92], [136.96, 92]] },
  { poly = [[141.83, 82.38], [136.62, 78.61], [131.22, 75.12], [125.62, 71.93], [119.87, 69.06], [113.96, 66.5], [107.93, 64.26], [101.78, 62.36], [95.54, 60.8], [89.22, 59.58], [82.85, 58.7], [76.43, 58.18], [70, 58], [63.57, 58.18], [57.15, 58.7], [50.78, 59.58], [44.46, 60.8], [38.22, 62.36], [32.07, 64.26], [26.04, 66.5], [20.13, 69.06], [14.38, 71.93], [8.78, 75.12], [3.38, 78.61], [-1.83, 82.38]], open = true, fill = false, dashed = true },
  { poly = [[137.5, 88.03], [132.61, 84.48], [127.52, 81.2], [122.27, 78.21], [116.86, 75.51], [111.31, 73.1], [105.64, 71], [99.87, 69.21], [94, 67.74], [88.06, 66.6], [82.07, 65.78], [76.04, 65.28], [70, 65.12], [63.96, 65.28], [57.93, 65.78], [51.94, 66.6], [46, 67.74], [40.13, 69.21], [34.36, 71], [28.69, 73.1], [23.14, 75.51], [17.73, 78.21], [12.48, 81.2], [7.39, 84.48], [2.5, 88.03]], open = true, fill = false, dashed = true },
  { line = [[141.83, 82.38], [149.83, 40]] },
  { note = [153.83, 40], label = "d" },
  { line = [[2.5, 88.03], [-7.83, 40]] },
  { note = [-11.83, 40], label = "d_b" },
  { line = [[7, 66.88], [3, 26]] },
  { note = [-1, 26], label = "d_a" },
  { dimension = [[62.8, 58.22], [77.2, 58.22]], label = "t_c", offset = 16.22 },
  { dimension = [[78.2, 50], [78.2, 58.22]], label = "a_c", offset = 8 },
]
+++

## Gear tooth thickness: chordal thickness and addendum

A gear tooth vernier caliper measures the straight chord across one tooth at a set depth below the tip (AGMA 2002 Sec. 5). The template takes the measuring circle a standard addendum k_a·m_n below the tip, finds the arc tooth thickness there from the base thickness, and gives the chord (normal to the helix for a helical gear) and the chordal addendum, the depth to set the caliper's tongue from the tip. The reading depends on the actual outside diameter: on a gear whose tips are turned under or over size, or that runs out, use the measured tip diameter for d_a. The caliper is less accurate than pins or span; prefer those where you can.

### The gear

A spur or helical external gear cut by a standard rack of normal module m_n (1/P_n for a diametral pitch) and normal pressure angle φ_n, with profile shift x (0 for standard teeth). The tooth thickness is the theoretical one on the standard pitch circle, half the normal pitch plus 2x·m_n·tan φ_n (Machinery's p. 2015), carried to the base circle by the involute (AGMA 2002 Eq. 4.11). To put the measurement on a drawing, take the thinned tooth (after the backlash allowance and tolerance) instead.

```calc {description="Normal module (1/Pn for a diametral pitch)"}
m_n = 2 mm_
```

```calc {description="Normal pressure angle of the generating rack"}
φ_n = 20°_
```

```calc {description="Helix angle at the pitch cylinder (0 for spur gears)"}
ψ = 0°_
```

```calc {description="Number of teeth"}
N = 40_
```

```calc {description="Profile shift coefficient (0 for standard teeth)"}
x = 0_
```

```calc {description="Addendum per module, Shigley Table 13-1"}
k_a = 1_
```

```calc
> Transverse module, Eq. 13-18
m_t = m_n / cos(ψ) = ?? mm
> Transverse pressure angle, Eq. 13-19
φ_t = atan(tan(φ_n) / cos(ψ)) = ?? °
> Base helix angle
ψ_b = atan(tan(ψ) × cos(φ_t)) = ?? °
> Pitch diameter, Eq. 13-2
d = N × m_t = ?? mm
> Base diameter, Eq. 13-6
d_b = d × cos(φ_t) = ?? mm
> Tip (outside) diameter
d_a = d + 2 × (k_a + x) × m_n = ?? mm
> Normal tooth thickness on the pitch circle (Machinery's p. 2015)
s_n = m_n × (π / 2 + 2 × x × tan(φ_n)) = ?? mm
> Transverse tooth thickness at the base circle, AGMA 2002 Eq. 4.11
t_b = d_b × (s_n / (cos(ψ) × d) + tan(φ_t) - φ_t) = ?? mm
```

### Chordal thickness

```calc
> Radius of the measuring circle, a standard addendum below the tip
r_m = d_a / 2 - k_a × m_n = ?? mm
> Helix angle at the measuring circle
ψ_m = atan(2 × r_m × sin(ψ) / (N × m_n)) = ?? °
> Transverse arc tooth thickness at the measuring circle, AGMA 2002 Eq. 4.8
t_m = 2 × r_m × (t_b / d_b - tan(acos(d_b / (2 × r_m))) + acos(d_b / (2 × r_m))) = ?? mm
> Chordal tooth thickness, normal to the helix, AGMA 2002 Sec. 5
t_c = 2 × r_m × cos(ψ_m) × sin(t_m / (2 × r_m)) = ?? mm
> Chordal addendum (caliper depth setting from the tip), AGMA 2002 Sec. 5
a_c = d_a / 2 - r_m × cos(t_m × cos(ψ_m)^2 / (2 × r_m)) = ?? mm
```
