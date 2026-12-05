+++
cruncha-template = 2
id = "mechanical.quadRings.radialGland"
version = "1.0.0"
title = "Quad-Ring (X-ring) in a radial gland, Minnesota Rubber"
summary = "A Quad-Ring (X-ring), the four-lobed seal sized like an AS568 O-ring, in a static or reciprocating piston or rod gland: stretch, gland depth, squeeze, gland fill with the Quad-Ring's section area 0.8215 W² and diametral clearance, at nominal size and at the tolerance extremes, checked against Minnesota Rubber's guidance and the extrusion pressure read off Parker's chart."
category = ["Mechanical engineering", "Seals"]
tags = ["Quad-Ring", "X-ring", "four-lobed seal", "gland", "groove", "seal", "squeeze", "gland fill", "stretch", "extrusion", "piston seal", "rod seal", "Minnesota Rubber", "AS568"]
from = "lacewing:mechanical.quadRings"
license = "GPL-3.0-or-later"
inputs = ["side", "ID", "t_ID", "W", "t_W", "D_o", "t_o", "D_i", "t_i", "D_m", "t_m", "G", "t_G", "p", "p_x"]
outputs = ["s", "s_max", "L", "δ", "δ_min", "δ_p", "φ_g", "φ_(g,max)", "E", "E_max"]

[[references]]
work = "Minnesota Rubber, Quad-Ring Brand Design Guide, Sec. 6"
edition = "2003"
locator = "Equations 1 to 8 (stretch, squeeze, gland fill; Quad-Ring section area 0.8215 W²); groove table p. 6-11; size table p. 6-22; stretch and gland fill guidance p. 6-11"

[[references]]
work = "Parker O-Ring Handbook, ORD 5700"
edition = "2018"
locator = "Figure 3-2 (extrusion limits, applied to the Quad-Ring as for an O-ring); Design Charts 4-2 and 5-2-a (diametral clearances)"

[[tests]]
name = "Q4214 in a static rod gland at Minnesota Rubber's depth 0.122 in and width 0.155 in"
source = "Lacewing Lab o_rings_test (Quad-Ring case): ring 0.984 ± 0.010 × 0.139 ± 0.004 in, rod 1.000 in, housing groove 1.244 in, groove 0.155 in (Minnesota Rubber p. 6-11): squeeze 0.139 − 0.122 = 0.017 in, (0.139 − 0.122)/0.139 = 12.23 %, fill 0.8215 × 0.139²/(0.122 × 0.155) = 83.94 %, no warnings. The throat, 1.0045 in for Parker's mid-range clearance, and 1000 psi against 1416 psi (Parker Fig. 3-2, 70 Shore A at 0.0045 in, as the Lacewing engine reads it) are added here; with no gland tolerances the largest clearance is the nominal 1.0045 − 1.000 = 0.0045 in"
inputs = { side = "2", ID = "0.984 in", t_ID = "0.010 in", W = "0.139 in", t_W = "0.004 in", D_o = "1.244 in", t_o = "0 in", D_i = "1.000 in", t_i = "0 in", D_m = "1.0045 in", t_m = "0 in", G = "0.155 in", t_G = "0 in", p = "1000 psi", p_x = "1416 psi" }
expect = { s = "1.62601626", s_max = "2.66940452", L = "0.122 in", "δ_p" = "12.2302158", "δ_min" = "0.013 in", "φ_g" = "83.9354918", "φ_(g,max)" = "88.8358197", "δ" = "0.017 in", E = "0.0045 in", E_max = "0.0045 in" }
tolerance = "1e-6"
checks = "pass"

[[tests]]
name = "Q4214 on a 1.020 in rod: stretched and overfilled"
source = "Lacewing Lab engine: the same ring on a 1.020 in rod in a 1.244 in housing groove: stretch 3.66 % (4.72 % at the extremes), over Minnesota Rubber's 3 %, and fill 91.4 % (96.8 %), over its 90 %"
inputs = { side = "2", ID = "0.984 in", t_ID = "0.010 in", W = "0.139 in", t_W = "0.004 in", D_o = "1.244 in", t_o = "0 in", D_i = "1.020 in", t_i = "0 in", D_m = "1.0245 in", t_m = "0 in", G = "0.155 in", t_G = "0 in", p = "1000 psi", p_x = "1416 psi" }
expect = { s = "3.65853659", s_max = "4.72279261", "φ_g" = "91.4297321", "φ_(g,max)" = "96.7675893" }
tolerance = "1e-6"
checks = "fail"

# Drawn by scripts/draw-figures.py (Quad-Ring gland; ADR-0049); edit freely.
[figure]
width = 175
shapes = [
  { poly = [[30, 8], [122, 8], [122, 24], [30, 24]] },
  { poly = [[30, 28], [56, 28], [56, 50], [94, 50], [94, 28], [122, 28], [122, 95], [30, 95]] },
  { line = [[8, 95], [168, 95]], dashed = true },
  { poly = [[78.8, 34.8], [79.61, 33.08], [79.77, 31.19], [79.28, 29.36], [78.19, 27.81], [76.64, 26.72], [74.81, 26.23], [72.92, 26.39], [71.2, 27.2], [66.8, 27.2], [65.08, 26.39], [63.19, 26.23], [61.36, 26.72], [59.81, 27.81], [58.72, 29.36], [58.23, 31.19], [58.39, 33.08], [59.2, 34.8], [59.2, 39.2], [58.39, 40.92], [58.23, 42.81], [58.72, 44.64], [59.81, 46.19], [61.36, 47.28], [63.19, 47.77], [65.08, 47.61], [66.8, 46.8], [71.2, 46.8], [72.92, 47.61], [74.81, 47.77], [76.64, 47.28], [78.19, 46.19], [79.28, 44.64], [79.77, 42.81], [79.61, 40.92], [78.8, 39.2]], accent = true },
  { dimension = [[30, 95], [30, 28]], label = "D_m", offset = 6 },
  { dimension = [[30, 95], [30, 24]], label = "D_o", offset = 17 },
  { dimension = [[94, 95], [94, 50]], label = "D_i", offset = -36 },
  { dimension = [[56, 28], [94, 28]], label = "G", offset = 25 },
  { dimension = [[91, 50], [91, 24]], label = "L" },
  { line = [[110, 26], [130, 26]] },
  { note = [134, 26], label = "E" },
  { poly = [[162.05, 55.97], [162.79, 54.38], [162.94, 52.64], [162.49, 50.95], [161.49, 49.51], [160.05, 48.51], [158.36, 48.06], [156.62, 48.21], [155.03, 48.95], [150.97, 48.95], [149.38, 48.21], [147.64, 48.06], [145.95, 48.51], [144.51, 49.51], [143.51, 50.95], [143.06, 52.64], [143.21, 54.38], [143.95, 55.97], [143.95, 60.03], [143.21, 61.62], [143.06, 63.36], [143.51, 65.05], [144.51, 66.49], [145.95, 67.49], [147.64, 67.94], [149.38, 67.79], [150.97, 67.05], [155.03, 67.05], [156.62, 67.79], [158.36, 67.94], [160.05, 67.49], [161.49, 66.49], [162.49, 65.05], [162.94, 63.36], [162.79, 61.62], [162.05, 60.03]], accent = true },
  { dimension = [[141, 58], [165, 58]], label = "W", offset = 16 },
  { dimension = [[153, 95], [153, 70]], label = "ID" },
  { note = [153, 30], text = "as made" },
  { note = [76, 104], text = "piston gland shown; a rod gland is its mirror" },
]
+++

## Quad-Ring in a radial gland

A Quad-Ring (X-ring) is a four-lobed seal made to the AS568 sizes: Q4xxx has the inside diameter and cross-section of O-ring 2-xxx. Its lobes seal with less squeeze than an O-ring, which lowers friction and resists spiral twist in reciprocating service. Minnesota Rubber's Design Guide gives a shallower groove than an O-ring's (a static depth and a shallower dynamic one, p. 6-11) and these rules: above about 3 % stretch choose the next larger size, keep the gland fill to about 90 % at most, and keep some squeeze at every tolerance extreme. Its equations count no loss of cross-section for stretch, so none is taken here. Above 1500 psi it recommends back-up rings.

An extreme takes every dimension at its own worst value, so the bounds are on the safe side where one dimension enters two terms.

### Gland

```calc {description="Gland: 1 piston (male) gland, 2 rod (female) gland"}
side = 2_
```

### Ring

The inside diameter and cross-section with their ± tolerances, from Minnesota Rubber's size table (the AS568 values) or the maker's drawing. The defaults are Q4214's.

```calc {description="Inside diameter of the free ring"}
ID = 0.984 in_
```

```calc {description="± tolerance on the ring's inside diameter"}
t_ID = 0.010 in_
```

```calc {description="Cross-section of the ring, across the lobes"}
W = 0.139 in_
```

```calc {description="± tolerance on the cross-section"}
t_W = 0.004 in_
```

### Gland dimensions

Take a two-sided tolerance as its mid-band and half its width. Minnesota Rubber's groove width is +0.005/−0 in.

```calc {description="Outer diameter: the cylinder bore (piston gland) or the housing groove diameter (rod gland)"}
D_o = 1.244 in_
```

```calc {description="± tolerance on the outer diameter"}
t_o = 0 in_
```

```calc {description="Inner diameter the ring's ID sits on: the groove diameter (piston gland) or the rod (rod gland)"}
D_i = 1.000 in_
```

```calc {description="± tolerance on the inner diameter"}
t_i = 0 in_
```

```calc {description="Mating diameter across the clearance: the piston OD (piston gland) or the throat bore (rod gland)"}
D_m = 1.0045 in_
```

```calc {description="± tolerance on the mating diameter"}
t_m = 0 in_
```

```calc {description="Groove width"}
G = 0.155 in_
```

```calc {description="± tolerance on the groove width"}
t_G = 0 in_
```

### Stretch, squeeze and fill

```calc
> Stretch of the ring's ID, percent
s = 100 × (D_i - ID) / ID = ??
> Greatest stretch
s_max = 100 × (D_i + t_i - (ID - t_ID)) / (ID - t_ID) = ??
> Gland depth, clearance included
L = (D_o - D_i) / 2 = ?? in
L_min = (D_o - t_o - (D_i + t_i)) / 2 = ?? in
L_max = (D_o + t_o - (D_i - t_i)) / 2 = ?? in
> Squeeze
δ = W - L = ?? in
> Least squeeze
δ_min = W - t_W - L_max = ?? in
> Squeeze, percent
δ_p = 100 × δ / W = ??
> Gland fill with the Quad-Ring's section 0.8215 W², Equation 8, percent
φ_g = 100 × 0.8215 × W^2 / (L × G) = ??
> Greatest fill
φ_(g,max) = 100 × 0.8215 × (W + t_W)^2 / (L_min × (G - t_G)) = ??
```

### Clearance and extrusion

Minnesota Rubber gives its own chart of permissible clearance against pressure; here the pressure at which the ring starts to extrude through E_max is read off Parker's O-ring chart (Figure 3-2) for the ring's hardness, as for an O-ring.

```calc
> Diametral clearance
E = {D_o - D_m if side == 1; D_m - D_i if side == 2} = ?? in
> Largest clearance
E_max = {D_o + t_o - (D_m - t_m) if side == 1; D_m + t_m - (D_i - t_i) if side == 2} = ?? in
```

```calc {description="Fluid pressure across the seal (gauge)"}
p = 1000 psi_
```

```calc {description="Pressure at which the ring starts to extrude through E_max, Parker Fig. 3-2 for its hardness"}
p_x = 1416 psi_
```

### Checks

```calc
@test s_max ≤ 3
```

```calc
@test δ_min > 0 'in'
```

```calc
@test φ_(g,max) ≤ 90
```

```calc
@test p ≤ p_x
```
