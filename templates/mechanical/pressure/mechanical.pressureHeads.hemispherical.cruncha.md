+++
cruncha-template = 2
id = "mechanical.pressureHeads.hemispherical"
version = "1.0.0"
title = "Hemispherical head under internal pressure, ASME VIII-1"
summary = "Required thickness and maximum allowable working pressure of a hemispherical head under pressure on the concave side, to ASME VIII-1 UG-32(f) and, for high pressure or a thick head, the thick-wall formulas of Appendix 1-3, in the corroded condition, with its inside capacity."
category = ["Mechanical engineering", "Pressure vessels"]
tags = ["pressure vessel", "head", "hemispherical head", "hemi head", "sphere", "dished end", "ASME VIII", "UG-32", "UG-27", "Appendix 1-3", "MAWP", "thickness"]
from = "lacewing:mechanical.pressureHeads"
license = "GPL-3.0-or-later"
inputs = ["D", "P", "S", "E", "c", "t_n", "h_1"]
outputs = ["L", "t", "t_c", "t_a", "MAWP", "V"]

[[references]]
work = "ASME Boiler and Pressure Vessel Code, Section VIII, Division 1"
edition = "2010 with 2011a addenda"
locator = "UG-16(e) (corroded dimensions), UG-32(c) (joint efficiency of a hemispherical head), UG-32(f) eq. (3) (P ≤ 0.665SE, t ≤ 0.356L), Mandatory Appendix 1-3 eqs. (1) and (2) (thick spherical shells)"

[[references]]
work = "Farr, J. R. and Jawad, M. H., Guidebook for the Design of ASME Section VIII Pressure Vessels"
edition = "2nd (ASME Press, 2001)"
locator = "Sec. 3.2.1, Examples 3.1 and 3.2, pp. 59-60 (hemispherical heads, VIII-1)"

[[tests]]
name = "Farr & Jawad Example 3.1: 8 ft hemispherical head, 100 psi, E 0.85, 1/8 in corrosion"
source = "Farr & Jawad, Guidebook for the Design of ASME Section VIII Pressure Vessels, 2nd ed., Example 3.1, pp. 59-60: SA 516-70, 96 in inside diameter, 100 psi, S 20 000 psi, E 0.85, c 0.125 in: corroded R 48.125 in, t = 0.142 in, with the allowance 0.142 + 0.125 (printed as 0.27 in). Taken here in 5/16 in plate, leaving 0.1875 in"
basis = "published"
inputs = { D = "96 in", P = "100 psi", S = "20000 psi", E = "0.85", c = "0.125 in", t_n = "0.3125 in", h_1 = "0 in" }
expect = { L = "48.125 in", t = "0.142 in", t_c = "0.267 in", t_a = "0.1875 in" }
tolerance = "0.5%"
checks = "pass"

[[tests]]
name = "Farr & Jawad Example 3.2: 120 in head, 1 in thick, S 20 ksi, E 0.85"
source = "Farr & Jawad, Guidebook for the Design of ASME Section VIII Pressure Vessels, 2nd ed., Example 3.2, p. 60: maximum pressure 565 psi"
basis = "published"
inputs = { D = "120 in", P = "100 psi", S = "20000 psi", E = "0.85", c = "0 in", t_n = "1 in", h_1 = "0 in" }
expect = { t_a = "1 in", MAWP = "565 psi" }
tolerance = "0.1%"
checks = "pass"

[[tests]]
name = "Hand check: D 60 in, 200 psi, S 13 750 psi, 1/4 in plate"
source = "By hand, UG-32(f), as Lacewing Lab's pressure_heads_test: t = 200 × 30/(27 500 − 40) = 0.21849964 in; at 1/4 in MAWP = 2 × 13 750 × 0.25/(30 + 0.05) = 228.78536 psi; capacity πD³/12 = 56 548.668 in³"
inputs = { D = "60 in", P = "200 psi", S = "13750 psi", E = "1", c = "0 in", t_n = "0.25 in", h_1 = "0 in" }
expect = { L = "30 in", t = "0.21849964 in", MAWP = "228.78536 psi", V = "56548.668 in³" }
tolerance = "1e-6"
checks = "pass"

[[tests]]
name = "Hand check: the same head at 0.7 SE, Appendix 1-3"
source = "By hand, as Lacewing Lab's pressure_heads_test: P = 9625 psi > 0.665SE, so t = L[exp(0.5P/SE) − 1] = 30(e^0.35 − 1) = 12.572026 in; at 14 in (t > 0.356L) MAWP = 2SE ln((L + t)/L) = 27 500 ln(44/30) = 10 532.287 psi"
inputs = { D = "60 in", P = "9625 psi", S = "13750 psi", E = "1", c = "0 in", t_n = "14 in", h_1 = "0 in" }
expect = { t = "12.572026 in", MAWP = "10532.287 psi" }
tolerance = "1e-6"
checks = "pass"

[[tests]]
name = "Hand check: 1/8 in corrosion allowance, 3/8 in plate"
source = "By hand, as Lacewing Lab's pressure_heads_test: corroded L = 30.125 in, t = 200 × 30.125/27 460 = 0.21941005 in, t + c = 0.34441005 in; at 0.25 in available MAWP = 27 500 × 0.25/(30.125 + 0.05) = 227.83761 psi"
inputs = { D = "60 in", P = "200 psi", S = "13750 psi", E = "1", c = "0.125 in", t_n = "0.375 in", h_1 = "0 in" }
expect = { L = "30.125 in", t = "0.21941005 in", t_c = "0.34441005 in", MAWP = "227.83761 psi" }
tolerance = "1e-6"
checks = "pass"

[[tests]]
name = "Hand check: 3/16 in plate is too thin"
source = "By hand: t = 0.21849964 in is more than 0.1875 in"
inputs = { D = "60 in", P = "200 psi", S = "13750 psi", E = "1", c = "0 in", t_n = "0.1875 in", h_1 = "0 in" }
expect = { t = "0.21849964 in" }
tolerance = "1e-6"
checks = "fail"

# Drawn by scripts/draw-figures.py (hemispherical head; ADR-0049); edit freely.
[figure]
width = 140
shapes = [
  { poly = [[113, 88], [112.99, 65.8], [112.63, 60.39], [111.53, 54.87], [109.73, 49.54], [107.24, 44.5], [104.11, 39.82], [100.41, 35.59], [96.18, 31.89], [91.5, 28.76], [86.46, 26.27], [81.13, 24.47], [75.61, 23.37], [70, 23], [64.39, 23.37], [58.87, 24.47], [53.54, 26.27], [48.5, 28.76], [43.82, 31.89], [39.59, 35.59], [35.89, 39.82], [32.76, 44.5], [30.27, 49.54], [28.47, 54.87], [27.37, 60.39], [27.01, 65.8], [27, 88], [30, 88], [30, 66], [30.34, 60.78], [31.36, 55.65], [33.04, 50.69], [35.36, 46], [38.27, 41.65], [41.72, 37.72], [45.65, 34.27], [50, 31.36], [54.69, 29.04], [59.65, 27.36], [64.78, 26.34], [70, 26], [75.22, 26.34], [80.35, 27.36], [85.31, 29.04], [90, 31.36], [94.35, 34.27], [98.28, 37.72], [101.73, 41.65], [104.64, 46], [106.96, 50.69], [108.64, 55.65], [109.66, 60.78], [110, 66], [110, 88]] },
  { line = [[18, 66], [122, 66]], dashed = true },
  { line = [[70, 6], [70, 96]], dashed = true },
  { dimension = [[30, 82], [110, 82]], label = "D" },
  { dimension = [[113, 66], [113, 88]], label = "h_1", offset = 8 },
  { dimension = [[70, 66], [95.71, 35.36]], label = "L" },
  { line = [[39.59, 35.59], [27.59, 23.59]] },
  { note = [23.59, 23.59], label = "t_n" },
  { arrow = [[82.69, 60.08], [105.35, 49.52]] },
  { arrow = [[65.21, 52.84], [56.66, 29.35]] },
  { arrow = [[57.88, 59], [36.23, 46.5]] },
  { note = [48, 73], label = "P" },
]
+++

## Hemispherical head under internal pressure, ASME VIII-1

The minimum thickness and the maximum allowable working pressure (MAWP) of a hemispherical head with pressure on its concave side, to ASME Section VIII Division 1. Up to P = 0.665 SE (thickness up to 0.356 L) it is UG-32(f); above, the thick spherical shell formulas of Appendix 1-3. The joint efficiency E includes the head-to-shell joint (UG-32(c)). Dimensions are in the corroded condition (UG-16(e)): the inside radius grows by c.

Supplementary loads, nozzles, external pressure and the code's material, welding and testing rules are not checked; this is an aid to the code, not a substitute for it.

### Head and design conditions

S is the allowable stress at the design temperature from ASME Section II Part D (Tables 1A and 1B).

```calc {description="Inside diameter of the head, new"}
D = 1000 mm_
```

```calc {description="Straight flange (skirt) below the tangent line, for the capacity only"}
h_1 = 0 mm_
```

```calc {description="Design (internal, gauge) pressure at the design temperature, including any static head"}
P = 1 MPa_
```

```calc {description="Allowable stress at the design temperature, ASME II-D Table 1A or 1B (for example SA-240 304 at room temperature, 138 MPa)"}
S = 138 MPa_
```

```calc {description="Joint efficiency, UW-12, including the head-to-shell joint (1 for a seamless head)"}
E = 1_
```

```calc {description="Corrosion allowance"}
c = 0 mm_
```

```calc {description="Nominal thickness of the head after forming"}
t_n = 3 mm_
```

### Required thickness

```calc
> Inside radius, corroded
L = (D + 2 × c) / 2 = ?? mm
> Required thickness: UG-32(f) eq. (3) to 0.665 SE, Appendix 1-3 eq. (1) above
t = {P × L / (2 × S × E - 0.2 × P) if P ≤ 0.665 × S × E; L × (exp(0.5 × P / (S × E)) - 1) otherwise} = ?? mm
> Thickness with the corrosion allowance (before forming allowances)
t_c = t + c = ?? mm
```

### Maximum allowable working pressure

```calc
> Thickness available, corroded
t_a = t_n - c = ?? mm
> MAWP: UG-32(f) eq. (3) to t = 0.356 L, Appendix 1-3 eq. (2) above
MAWP = {2 × S × E × t_a / (L + 0.2 × t_a) if t_a ≤ 0.356 × L; 2 × S × E × ln((L + t_a) / L) otherwise} = ?? MPa
```

### Geometry

```calc {description="Inside capacity of the new head, dish (πD³/12) and straight flange"}
V = π × D^3 / 12 + π × D^2 / 4 × h_1 = ?? m³
```

### Check

```calc
@test t_a ≥ t
```
