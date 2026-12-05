+++
cruncha-template = 2
id = "structural.wind.trussedTower"
version = "1.1.0"
title = "Wind on a trussed tower segment, ASCE 7-10"
summary = "Force coefficient of a square or triangular trussed tower by the formulas of Figure 29.5-3 (rounded members, wind on the diagonal) and the design wind force on one segment, Eq. 29.5-1."
category = ["Structural engineering", "Wind"]
tags = ["wind", "ASCE 7", "ASCE 7-10", "trussed tower", "lattice tower", "tower", "mast", "solidity", "Chapter 29", "Eq. 29.5-1", "Fig. 29.5-3", "Cf", "force coefficient"]
from = "lacewing:structural.windOther"
license = "GPL-3.0-or-later"
inputs = ["q_z", "G", "h", "z_b", "section", "members", "direction", "ε", "A_f"]
outputs = ["z_m", "C_(f,0)", "C_(f,tw)", "F_tower", "F_(tower,d)"]

[[references]]
work = "ASCE/SEI 7-10 Minimum Design Loads for Buildings and Other Structures"
edition = "2010"
locator = "Sec. 29.5 Eq. 29.5-1; Fig. 29.5-3 (Cf formulas, notes 1 to 6); Sec. 29.8 (minimum); Eq. 29.3-1 (qz)"

[[tests]]
name = "Square tower, flat members, ε = 0.2, wind normal to a face"
source = "ASCE 7-10 Fig. 29.5-3 (verified in the PDF): Cf = 4.0ε² − 5.9ε + 4.0 = 0.16 − 1.18 + 4.0 = 2.98, as Lacewing Lab asce7_wind_test"
inputs = { section = '"square"', members = '"flat"', direction = '"normal"', "ε" = "0.2" }
expect = { "C_(f,tw)" = "2.98" }
tolerance = "1e-9"

[[tests]]
name = "Square tower on the diagonal: × (1 + 0.75ε)"
source = "Fig. 29.5-3 note 4 (verified in the PDF): 2.98 × 1.15 = 3.427, as Lacewing Lab asce7_wind_test"
inputs = { section = '"square"', members = '"flat"', direction = '"diagonal"', "ε" = "0.2" }
expect = { "C_(f,tw)" = "3.427" }
tolerance = "1e-9"

[[tests]]
name = "Diagonal factor capped at 1.2"
source = "Fig. 29.5-3 note 4: at ε = 0.4, 1 + 0.3 = 1.3 is taken as 1.2; Cf = (0.64 − 2.36 + 4.0) × 1.2 = 2.28 × 1.2 = 2.736"
inputs = { section = '"square"', members = '"flat"', direction = '"diagonal"', "ε" = "0.4" }
expect = { "C_(f,0)" = "2.28", "C_(f,tw)" = "2.736" }
tolerance = "1e-9"

[[tests]]
name = "Triangular tower of rounded members, ε = 0.3"
source = "Fig. 29.5-3 and note 3 (verified in the PDF): 3.4 × 0.09 − 4.7 × 0.3 + 3.4 = 2.296; × (0.51 × 0.09 + 0.57) = 0.6159: Cf = 1.41411"
inputs = { section = '"triangle"', members = '"rounded"', direction = '"normal"', "ε" = "0.3" }
expect = { "C_(f,tw)" = "1.4141064" }
tolerance = "1e-7"

[[tests]]
name = "Segment force: 100 ft square tower, 115 mph, exposure C"
source = "By hand: qz from velocityPressure at the segment's mid-height, 50 ft (Kd 0.85): Kz = 2.01 (50/900)^(2/9.5) = 1.09378, qz = 0.00256 × 1.09378 × 0.85 × 115² = 31.476 psf; Cf 2.98 (ε 0.2, flat, normal); Af 120 ft²: F = 31.476 × 0.85 × 2.98 × 120 = 9567.5 lb"
inputs = { q_z = "31.47623 psf", h = "100 ft", z_b = "0 ft", section = '"square"', members = '"flat"', direction = '"normal"', "ε" = "0.2", A_f = "120 ft^2" }
expect = { z_m = "50 ft", F_tower = "9567.5 lbf", "F_(tower,d)" = "9567.5 lbf" }
tolerance = "1e-4"
checks = "pass"

[[tests]]
name = "Low wind pressure: the 16 psf minimum on Af governs"
source = "By hand, Sec. 29.8: qz = 5 psf on the same segment: F = 5 × 0.85 × 2.98 × 120 = 1519.8 lb, less than 16 × 120 = 1920 lb"
inputs = { q_z = "5 psf", h = "100 ft", z_b = "0 ft", section = '"square"', members = '"flat"', direction = '"normal"', "ε" = "0.2", A_f = "120 ft^2" }
expect = { F_tower = "1519.8 lbf", "F_(tower,d)" = "1920 lbf" }
tolerance = "1e-6"
checks = "pass"

# Drawn by scripts/draw-figures.py (tower segment; ADR-0049); edit freely.
[figure]
width = 140
shapes = [
  { ground = [[20, 92], [125, 92]] },
  { poly = [[64, 72], [68, 18], [82, 18], [86, 72]], fill = false },
  { line = [[64, 72], [85, 58.5]] },
  { line = [[86, 72], [65, 58.5]] },
  { line = [[65, 58.5], [84, 45]] },
  { line = [[85, 58.5], [66, 45]] },
  { line = [[66, 45], [83, 31.5]] },
  { line = [[84, 45], [67, 31.5]] },
  { line = [[67, 31.5], [82, 18]] },
  { line = [[83, 31.5], [68, 18]] },
  { poly = [[64, 92], [64, 72], [86, 72], [86, 92]], open = true, dashed = true },
  { arrow = [[114, 45], [87, 45]] },
  { note = [126, 45], label = "F_tower" },
  { line = [[64, 45], [36, 45]], dashed = true },
  { line = [[64, 72], [48, 72]], dashed = true },
  { line = [[68, 18], [24, 18]], dashed = true },
  { dimension = [[50, 92], [50, 72]], label = "z_b" },
  { dimension = [[38, 92], [38, 45]], label = "z_m" },
  { dimension = [[26, 92], [26, 18]], label = "h" },
]
+++

## Wind on a trussed tower segment (ASCE 7-10)

The design wind force on one segment of an open trussed (lattice) tower of square or triangular cross-section, F = q_z G C_f A_f (Eq. 29.5-1), with q_z at the segment's mid-height. Figure 29.5-3 gives C_f **by formula** in the solidity ratio ε of one face, so it is computed here, with the figure's two adjustments:
- **Rounded members** (note 3): C_f may be multiplied by 0.51ε² + 0.57, not more than 1.0.
- **Square towers with the wind on a diagonal** (note 4): C_f is multiplied by 1 + 0.75ε, not more than 1.2.

A_f is the solid area of one tower face, projected on the plane of that face, for the segment (note 1). Work up a tapering tower in segments. Wind forces on appurtenances (ladders, conduits, lights, antennas) and ice (Chapter 10) are additional (notes 5 and 6), and the wind must be applied in the directions that give the largest member forces (note 4).

Towers that are flexible (below 1 Hz) need G_f; guyed masts and telecommunications towers are often designed to ANSI/TIA-222 instead.

### Gust

```calc {description="Gust-effect factor, Sec. 26.9 (0.85 for a rigid structure; from structural.wind.gustRigid)"}
G = 0.85_
```

### Tower segment

```calc {description="Height of the top of the segment above ground"}
h = 100 ft_
```

```calc {description="Height of the base of the segment above ground (0 for the whole tower)"}
z_b = 0 ft_
```

```calc {description="Cross-section, square or triangle (in quotes)"}
section = "square"_
```

```calc {description="Members, flat (angles and similar) or rounded (in quotes)"}
members = "flat"_
```

```calc {description="Wind direction on a square tower, normal to a face or diagonal (in quotes)"}
direction = "normal"_
```

```calc {description="Solidity ratio of one face: solid area over gross area of the face, for the segment"}
ε = 0.2_
```

```calc {description="Solid area of one tower face for the segment, projected on the plane of the face"}
A_f = 120 ft²_
```

```calc
@test 0 < ε ≤ 1
```

### Force coefficient (Figure 29.5-3)

```calc {description="Force coefficient for flat-sided members, wind normal to a face"}
C_(f,0) = {4.0 × ε^2 - 5.9 × ε + 4.0 if section == "square"; 3.4 × ε^2 - 4.7 × ε + 3.4 otherwise} = ??
```

```calc
> Factor for rounded members, note 3
k_r = {min(0.51 × ε^2 + 0.57, 1.0) if members == "rounded"; 1 otherwise} = ??
> Factor for wind on the diagonal of a square tower, note 4
k_d = {min(1 + 0.75 × ε, 1.2) if section == "square" and direction == "diagonal"; 1 otherwise} = ??
```

```calc {description="Force coefficient of the tower segment"}
C_(f,tw) = C_(f,0) × k_r × k_d = ??
```

### Force

The velocity pressure q_z is an input: compute it with the velocity pressure template (structural.wind.velocityPressure) with z at the segment's mid-height z_m and K_d for trussed towers (Table 26.6-1), and bind it to its q_z.

```calc {description="Mid-height of the segment, where qz is taken"}
z_m = (z_b + h) / 2 = ?? ft
```

```calc {description="Velocity pressure at the segment's mid-height z_m, Eq. 29.3-1, from structural.wind.velocityPressure"}
q_z = 31.48 psf_
```

```calc {description="Design wind force on the segment, Eq. 29.5-1"}
F_tower = q_z × G × C_(f,tw) × A_f = ?? lbf
```

```calc {description="Design force with the 16 psf minimum on Af, Sec. 29.8"}
F_(tower,d) = max(F_tower, 16 'psf' × A_f) = ?? lbf
```
