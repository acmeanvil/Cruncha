+++
cruncha-template = 2
id = "mechanical.gearTrains.differential"
version = "1.0.0"
title = "Bevel gear differential: axle speeds and torques"
summary = "The bevel differential as a planetary train with a train value of −1: the carrier turns at the mean of the two axle speeds, so one axle's speed gives the other's, and with frictionless planet pinions each axle carries half the carrier torque."
category = ["Mechanical engineering", "Gears"]
tags = ["gear train", "differential", "bevel differential", "axle", "carrier", "planetary", "Willis", "Juvinall"]
from = "lacewing:mechanical.gearTrains"
license = "GPL-3.0-or-later"
inputs = ["ω_A", "ω_L", "T_A"]
outputs = ["ω_R", "T_axle"]

[[references]]
work = "Juvinall & Marshek, Fundamentals of Machine Component Design"
edition = "5th"
locator = "Sec. 16.9, Figs. 16.17 and 16.18; Sec. 15.13, Eq. 15.28 (Willis' equation)"

[[tests]]
name = "Juvinall Sec. 16.9: one axle held, the other at twice the carrier speed"
source = "Juvinall & Marshek 5th Sec. 16.9, p. 694: with one axle held the other turns at 200 % of arm speed, and frictionless planets give the two axles equal torque (also Lacewing Lab gear_trains_test)"
basis = "published"
inputs = { "ω_A" = "100 rpm", "ω_L" = "0 rpm", T_A = "500 N·m" }
expect = { "ω_R" = "200 rpm", T_axle = "250 N·m" }
tolerance = "1e-12"

[[tests]]
name = "Juvinall Sec. 16.9: one wheel at 101 % of the carrier, the other at 99 %"
source = "Juvinall & Marshek 5th Sec. 16.9, p. 694: outer wheel at 101 % of arm speed, inner at 99 % (also Lacewing Lab gear_trains_test)"
basis = "published"
inputs = { "ω_A" = "100 rpm", "ω_L" = "101 rpm", T_A = "500 N·m" }
expect = { "ω_R" = "99 rpm" }
tolerance = "1e-12"

[[tests]]
name = "Juvinall Problem 16.34 set-up: sharp left turn, inner wheel on a 20 m radius, track 1.5 m"
source = "Rolling kinematics instead of Willis' equation (geometry of Juvinall & Marshek 5th Problem 16.34, p. 714): the car turns about one point, so each wheel's speed is proportional to its path radius, 20 m (left) and 21.5 m (right), and the carrier (the car's centreline, 20.75 m) turns at the mean. Carrier 100 rpm: left 100 × 20/20.75 = 96.385542 rpm, right 100 × 21.5/20.75 = 103.614458 rpm."
basis = "other-method"
inputs = { "ω_A" = "100 rpm", "ω_L" = "96.3855421686747 rpm", T_A = "500 N·m" }
expect = { "ω_R" = "103.614457831325 rpm", T_axle = "250 N·m" }
tolerance = "1e-9"

# Drawn by scripts/draw-figures.py (differential; ADR-0049); edit freely.
[figure]
width = 140
shapes = [
  { box = [[4, 47], [44, 53]] },
  { box = [[76, 47], [136, 53]] },
  { box = [[40, 36], [46, 64]], accent = true },
  { box = [[74, 36], [80, 64]], accent = true },
  { box = [[52, 24], [68, 30]], accent = true },
  { box = [[52, 70], [68, 76]], accent = true },
  { line = [[60, 30], [60, 70]] },
  { box = [[34, 18], [86, 82]], fill = false, dashed = true },
  { box = [[86, 12], [92, 88]] },
  { box = [[94, 78], [104, 86]] },
  { box = [[97, 86], [101, 98]] },
  { arc = [8, 50], radius = 8, from = 110, to = 250, head = true, label = "ω_L" },
  { arc = [132, 50], radius = 8, from = 70, to = -70, head = true, label = "ω_R" },
  { note = [89, 4], label = "ω_A" },
  { note = [112, 20], label = "T_A" },
  { note = [22, 62], label = "T_axle" },
]
+++

## Bevel gear differential

The bevel differential (Juvinall Sec. 16.9, Fig. 16.18) is a planetary train: the ring gear and case are the carrier, driven by the engine, and the two side gears on the axles are the sun and ring. With the carrier held the side gears turn equal and opposite, a train value of exactly −1, so Willis' equation makes the carrier speed the mean of the axle speeds. With one axle held the other turns at twice the carrier; when one wheel turns at 101 % of the carrier, the other turns at 99 %. A differential with frictionless planet pinions always divides the torque equally, which is why a wheel on ice limits the torque to both.

```calc {description="Carrier (ring gear and case) speed"}
ω_A = 100 rpm_
```

```calc {description="Left axle speed"}
ω_L = 101 rpm_
```

```calc {description="Torque into the carrier"}
T_A = 500 N·m_
```

```calc
> Right axle speed, Willis' equation with e = −1
ω_R = 2 × ω_A - ω_L = ?? rpm
> Torque on each axle
T_axle = T_A / 2 = ?? N·m
```
