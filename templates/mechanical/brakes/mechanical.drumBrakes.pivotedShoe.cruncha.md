+++
cruncha-template = 2
id = "mechanical.drumBrakes.pivotedShoe"
version = "1.0.0"
title = "Drum brake, symmetrical pivoted shoe (Shigley)"
summary = "A symmetrical shoe pivoted where the friction forces have no moment about the pivot: the pivot distance, the normal and friction forces and the braking torque at the allowable pressure."
category = ["Mechanical engineering", "Clutches and brakes"]
tags = ["brake", "drum brake", "pivoted shoe", "symmetrical shoe", "external shoe", "Shigley", "Juvinall"]
from = "lacewing:mechanical.drumBrakes"
license = "GPL-3.0-or-later"
inputs = ["r", "θ_2", "b", "f", "p_a"]
outputs = ["a", "N", "R_y", "T"]

[[references]]
work = "Shigley's Mechanical Engineering Design (Budynas, Nisbett)"
edition = "10th"
locator = "Sec. 16-3: Fig. 16-12, Eqs. 16-15 to 16-18; Table 16-3"

[[references]]
work = "Juvinall & Marshek, Fundamentals of Machine Component Design"
edition = "5th"
locator = "Sec. 18.8: Fig. 18.11, Eqs. 18.22 and 18.23 (friction radius)"

[[tests]]
name = "Hand check: 150 mm drum, ±50° shoe"
source = "By hand (neither book works a numerical pivoted-shoe example; the Lacewing Lab brakes_test checks the pivot by integration): r 150 mm, θ2 50°, b 40 mm, f 0.3, pa 0.8 MPa: 2θ2 + sin 2θ2 = 2.7301370, a = 4 × 0.15 sin 50°/2.7301370 = 168.35297 mm, N = ½ × 0.8e6 × 0.04 × 0.15 × 2.7301370 = 6552.3288 N, Ry = 1965.6986 N, T = 330.93120 N·m"
inputs = { r = "150 mm", "θ_2" = "50°", b = "40 mm", f = "0.3", p_a = "0.8 MPa" }
expect = { a = "168.35297 mm", N = "6552.3288 N", R_y = "1965.6986 N", T = "330.93120 N·m" }
tolerance = "1e-7"
checks = "pass"

[[tests]]
name = "A shoe wider than 180° of contact is out of range"
source = "By hand: θ2 = 95° is more than the 90° half-angle the analysis allows"
inputs = { r = "150 mm", "θ_2" = "95°", b = "40 mm", f = "0.3", p_a = "0.8 MPa" }
expect = {}
checks = "fail"

[[tests]]
name = "Shigley Prob. 16-10: 13.5 in drum, 6 in shoes over 90°, molded lining"
source = "Shigley 10th Probs. 16-9 and 16-10, p. 865, answer in App. B (T 25.52 kip·in for the brake's two pivoted shoes): r 6.75 in, 90° shoes (θ2 45°), 6 in wide, rigid molded non-asbestos lining taken conservatively from Table 16-3 as f 0.33 and 100 psi; one shoe carries half, 12.76 kip·in"
basis = "published"
inputs = { r = "6.75 in", "θ_2" = "45°", b = "6 in", f = "0.33", p_a = "100 psi" }
expect = { T = "12.76 kip·in" }
tolerance = "0.1%"
checks = "pass"

[[tests]]
name = "Shigley Prob. 16-8: pivot distance of a ±60° shoe"
source = "Shigley 10th Prob. 16-8, p. 864, answer in App. B: for θ1 = θ2 = 60° the pivot is at a = 1.170 r (Eq. 16-15)"
basis = "published"
inputs = { r = "100 mm", "θ_2" = "60°", b = "40 mm", f = "0.3", p_a = "0.8 MPa" }
expect = { a = "117.0 mm" }
tolerance = "0.05%"
checks = "pass"

# Carried from Lacewing Lab's mechanical.drumBrakes sketch by scripts/gen-template-figures.py (ADR-0049); edit freely.
[figure]
width = 140
shapes = [
  { disc = [60, 62], radius = 30, fill = false },
  { box = [[52, 24], [68, 32]], accent = true },
  { line = [[12, 18], [130, 18]] },
  { line = [[60, 18], [60, 24]] },
  { marker = [12, 18], text = "A" },
  { line = [[130, 4], [130, 17]], accent = true },
  { line = [[130, 17], [127, 12]], accent = true },
  { line = [[130, 17], [133, 12]], accent = true },
  { note = [136, 6], text = "F" },
  { dimension = [[12, 18], [60, 18]], offset = 6, label = "b" },
  { dimension = [[12, 18], [130, 18]], offset = 14, text = "c" },
  { dimension = [[6, 18], [6, 32]], label = "a" },
  { line = [[6, 32], [52, 32]], dashed = true },
  { dimension = [[60, 62], [90, 62]], label = "r" },
]
+++

## Drum brake, symmetrical pivoted shoe

An external shoe whose lining spans ±θ_2 symmetrically about the line through the drum centre and the shoe's pivot (Shigley Fig. 16-12). The shoe is pivoted, so its wear keeps the lining cylindrical and the pressure is p_a cos θ, largest on the centre line. Placing the pivot at the distance a where the friction forces have no moment about it (Eq. 16-15) keeps the shoe from cocking; a is always a little more than r, and is Juvinall's friction radius (Eq. 18.22 with θ = 2θ_2). The normal force then acts through the pivot along the centre line and the friction force across it.

### Inputs

```calc {description="Drum radius"}
r = 150 mm_
```

```calc {description="Half-angle of the lining about the pivot line (at most 90°)"}
θ_2 = 50°_
```

```calc {description="Face width of the shoe"}
b = 40 mm_
```

```calc {description="Friction coefficient of the lining, Shigley Table 16-3"}
f = 0.3_
```

```calc {description="Allowable lining pressure, on the centre line, Shigley Table 16-3"}
p_a = 0.8 MPa_
```

### Pivot, forces and torque

```calc
> Pivot distance from the drum centre, Eq. 16-15
a = 4 × r × sin(θ_2) / (2 × θ_2 + sin(2 × θ_2)) = ?? mm
> Normal force, along the pivot line (R_x), Eq. 16-16
N = p_a × b × r × (2 × θ_2 + sin(2 × θ_2)) / 2 = ?? N
> Friction force, across the pivot line, Eq. 16-17
R_y = f × N = ?? N
> Braking torque, Eq. 16-18
T = a × f × N = ?? N·m
```

### Checks

```calc
@test 0 '°' < θ_2 ≤ 90 '°'
```
