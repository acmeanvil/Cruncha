+++
cruncha-template = 2
id = "structural.beams.simpleUniformDiagrams"
version = "1.1.0"
title = "Simply supported beam, uniform load: reactions, moment, deflection and diagrams"
summary = "Reactions, maximum shear and moment, end slope and mid-span deflection of a simply supported beam under a uniform load over its whole span, with shear, moment and deflection diagrams."
category = ["Structural engineering", "Beams"]
tags = ["beam", "simply supported", "uniform load", "UDL", "shear diagram", "moment diagram", "deflection", "deflection diagram", "Roark", "Plotly", "Python"]
from = "lacewing:structural.beam"
license = "GPL-3.0-or-later"
inputs = ["w", "L", "E", "I"]
outputs = ["R", "M_max", "θ_A", "y_max", "M_peak", "y_peak"]

[[references]]
work = "Roark's Formulas for Stress and Strain (Young, Budynas, Sadegh)"
edition = "8th"
locator = "Table 8.1, case 2e (uniformly distributed load, both ends simply supported)"

[[references]]
work = "AISC Steel Construction Manual"
edition = "15th (2017)"
locator = "Table 3-23, case 1 (simple beam, uniformly distributed load), p. 3-208"

[[tests]]
name = "Roark 8.1 case 2e: 10 kN/m over 6 m, EI = 2 × 10⁷ N·m²"
source = "Lacewing Lab beam_test: M = wl²/8 = 45 kN·m, y = 5wl⁴/384EI = 8.4375 mm, θ = wl³/24EI = 0.0045 rad"
inputs = { w = "10 kN/m", L = "6 m", E = "200 GPa", I = "1e8 mm^4" }
expect = { R = "30 kN", M_max = "45 kN·m", "θ_A" = "0.0045", y_max = "8.4375 mm", M_peak = "45 kN·m", y_peak = "8.4375 mm" }
tolerance = "1e-9"
figures = 1

[[tests]]
name = "AISC Manual Table 3-23, case 1: 2 kip/ft over 30 ft, I = 1830 in⁴"
source = "AISC Steel Construction Manual, 15th ed., Table 3-23 case 1 (simple beam, uniformly distributed load), p. 3-208: R = V = wl/2 = 30 kips, Mmax = wl²/8 = 225 kip·ft, Δmax = 5wl⁴/384EI = 5 × 166.667 lbf/in × 360⁴/(384 × 29e6 × 1830) = 0.68682872 in; the end slope from the table's Δx = wx(l³ − 2lx² + x³)/24EI differentiated at x = 0, wl³/24EI = 0.0061051441"
basis = "table"
inputs = { w = "2 kip/ft", L = "30 ft", E = "29000 ksi", I = "1830 in^4" }
expect = { R = "30 kips", M_max = "225 kip·ft", "θ_A" = "0.0061051441", y_max = "0.68682872 in", M_peak = "225 kip·ft", y_peak = "0.68682872 in" }
tolerance = "1e-7"
figures = 1

[[tests]]
name = "1.2 kip/ft over 24 ft"
source = "By hand: R = 1.2 × 24/2 = 14.4 kips, M = 1.2 × 24²/8 = 86.4 kip·ft"
inputs = { w = "1.2 kip/ft", L = "24 ft", E = "29000 ksi", I = "510 in^4" }
expect = { R = "14.4 kips", M_max = "86.4 kip·ft", M_peak = "86.4 kip·ft" }
tolerance = "1e-9"
figures = 1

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
  { arrow = [[20, 86], [20, 64]] },
  { note = [27, 82], label = "R" },
  { arrow = [[140, 86], [140, 64]] },
  { note = [133, 82], label = "R" },
  { poly = [[20, 50], [25, 52.56], [30, 54.89], [35, 57], [40, 58.89], [45, 60.56], [50, 62], [55, 63.22], [60, 64.22], [65, 65], [70, 65.56], [75, 65.89], [80, 66], [85, 65.89], [90, 65.56], [95, 65], [100, 64.22], [105, 63.22], [110, 62], [115, 60.56], [120, 58.89], [125, 57], [130, 54.89], [135, 52.56], [140, 50]], open = true, dashed = true },
  { marker = [80, 66], label = "y_max" },
]
+++

## Simply supported beam, uniform load

A prismatic beam on a pin and a roller, carrying a uniform load w over its whole span L. Small deflections, linear elastic material, shear deformation neglected (Roark Table 8.1, case 2e). Load the beam's self-weight into w if it matters.

### Beam and load

```calc {description="Uniform load, including self-weight"}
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

### Closed form

```calc
> Each reaction, and the maximum shear
R = w × L / 2 = ?? kN
> Maximum moment, at mid-span
M_max = w × L^2 / 8 = ?? kN·m
> End slope
θ_A = w × L^3 / (24 × E × I) = ??
> Maximum deflection, at mid-span
y_max = 5 × w × L^4 / (384 × E × I) = ?? mm
```

### Diagrams

The shear falls linearly from R to −R, the moment is a parabola with its peak at mid-span, and the deflection is the quartic of case 2e, also peaking at mid-span. Deflection is drawn downward.

```python {description="Shear, moment and deflection along the span, and their diagrams"}
import numpy as np
import plotly.graph_objects as go
from plotly.subplots import make_subplots
from cruncha import Q_, show

_L = L.to("m").magnitude
_w = w.to("N/m").magnitude
_EI = (E * I).to("N*m^2").magnitude
# Roark Table 8.1's expressions along x from A: the values at A, then the load's terms
_R = _w * _L / 2
_th = _w * _L**3 / (24 * _EI)
x_s = np.unique(np.r_[np.linspace(0, _L, 201), _L / 2])
V_s = Q_(_R - _w * x_s, "N").to("kN")
M_s = Q_(_R * x_s - _w * x_s**2 / 2, "N*m").to("kN*m")
y_s = Q_(_th * x_s - (_R * x_s**3 / 6 - _w * x_s**4 / 24) / _EI, "m").to("mm")

fig = make_subplots(rows=3, cols=1, shared_xaxes=True, subplot_titles=("Shear (kN)", "Moment (kN·m)", "Deflection (mm, downward)"))
fig.add_trace(go.Scatter(x=x_s, y=V_s.magnitude, fill="tozeroy", name="V"), row=1, col=1)
fig.add_trace(go.Scatter(x=x_s, y=M_s.magnitude, fill="tozeroy", name="M"), row=2, col=1)
fig.add_trace(go.Scatter(x=x_s, y=y_s.magnitude, fill="tozeroy", name="y"), row=3, col=1)
fig.update_yaxes(autorange="reversed", row=3, col=1)
fig.update_xaxes(title_text="x from A (m)", row=3, col=1)
fig.update_layout(showlegend=False)
show(fig)
```

The plotted peaks should equal the closed-form values:

```calc {description="Largest moment in the plotted diagram"}
M_peak = max(M_s) = ?? kN·m
```

```calc {description="Largest deflection in the plotted diagram"}
y_peak = max(y_s) = ?? mm
```
