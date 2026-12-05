+++
cruncha-template = 2
id = "materials.rambergOsgood.curve"
version = "1.0.0"
title = "Ramberg–Osgood stress–strain curve"
summary = "A metal's stress–strain curve from E, the 0.2 % offset yield and the hardening exponent n: engineering and true values, tangent and secant moduli, live charts, and the post-yield range as a table for an FE material model."
category = ["Materials", "Stress–strain"]
tags = ["Ramberg-Osgood", "stress-strain", "true stress", "true strain", "tangent modulus", "secant modulus", "hardening exponent", "plasticity", "FE material", "chart"]
from = "lacewing:materials.rambergOsgood"
license = "GPL-3.0-or-later"
inputs = ["E", "σ_y", "n", "σ_max", "σ_u", "ε_u"]
outputs = ["α", "K′", "ε_y", "ε_(t,y)", "σ_(t,y)", "E_(t,y)", "E_(s,y)", "ε_m", "ε_(t,m)", "σ_(t,m)", "E_(t,m)", "E_(s,m)", "n_fit"]

[[references]]
work = "W. Ramberg and W. R. Osgood, Description of Stress-Strain Curves by Three Parameters, NACA Technical Note 902"
edition = "1943"
locator = "The three-parameter relation between strain and stress, and its tangent and secant moduli"

[[references]]
work = "Lacewing Lab, Ramberg-Osgood curve (materials.rambergOsgood)"
locator = "The 0.2 % offset form ε = σ/E + 0.002 (σ/σy)^n, the two-point fit of n, the closed-form tangent modulus, and the post-yield table for multilinear isotropic hardening"

[[tests]]
name = "At the 0.2 % yield: closed-form limits"
source = "At σ = σ_y the plastic part is 0.002 whatever n is, so ε_y = σ_y/E + 0.002 = 250/200 000 + 0.002 = 0.00325; E_s = 250 MPa / 0.00325 = 76 923.08 MPa; (σ/σ_y)^(n−1) = 1 there, so 1/E_t = 1/E + 0.002 n/σ_y = 5e-6 + 8e-5 = 8.5e-5 /MPa, E_t = 11 764.71 MPa; ε_t = ln 1.00325 = 0.0032447; σ_t = 250 × 1.00325 = 250.8125 MPa; α = 0.002 × 200 000/250 = 1.6"
basis = "closed-form"
inputs = { E = "200 GPa", "σ_y" = "250 MPa", n = "10" }
expect = { "ε_y" = "0.00325", "E_(s,y)" = "76923.077 MPa", "E_(t,y)" = "11764.706 MPa", "ε_(t,y)" = "0.00324473", "σ_(t,y)" = "250.8125 MPa", "α" = "1.6" }
tolerance = "1e-6"

[[tests]]
name = "The two-point fit recovers the n that drew the point"
source = "A point taken from the curve with n = 10 (σ = 400 MPa, ε = 400/200 000 + 0.002 × 1.6^10 = 0.2219023): the fit n = ln((ε − σ/E)/0.002) / ln(σ/σ_y) must give back n = 10 exactly"
basis = "closed-form"
inputs = { E = "200 GPa", "σ_y" = "250 MPa", n = "10", "σ_u" = "400 MPa", "ε_u" = "0.22190232555520012" }
expect = { n_fit = "10" }
tolerance = "1e-9"

[[tests]]
name = "Steel-like curve to 400 MPa (hand check)"
source = "By hand, E = 200 GPa, σ_y = 250 MPa, n = 10, at σ = 400 MPa: (400/250)^10 = 109.95116; ε = 0.002 + 0.002 × 109.95116 = 0.2219023; ε_t = ln 1.2219023 = 0.2004089; σ_t = 400 × 1.2219023 = 488.7609 MPa; 1/E_t = 5e-6 + 0.002 × 10/250 × 1.6^9 = 5e-6 + 5.4970e-3, E_t = 181.734 MPa; E_s = 400/0.2219023 = 1802.595 MPa; K′ = 250/0.002^0.1 = 465.411 MPa; with the fit point 400 MPa at ε_u = 0.15: n = ln(0.148/0.002)/ln 1.6 = 9.15751"
inputs = { E = "200 GPa", "σ_y" = "250 MPa", n = "10", "σ_max" = "400 MPa", "σ_u" = "400 MPa", "ε_u" = "0.15" }
expect = { "ε_m" = "0.2219023", "ε_(t,m)" = "0.2004089", "σ_(t,m)" = "488.7609 MPa", "E_(t,m)" = "181.7337 MPa", "E_(s,m)" = "1802.595 MPa", "K′" = "465.4114 MPa", n_fit = "9.157515" }
tolerance = "1e-5"

[[tests]]
name = "Aluminium alloy, n = 20 (hand check)"
source = "By hand, E = 70 GPa, σ_y = 280 MPa, n = 20, at σ_max = 300 MPa: (300/280)^20 = 3.974335; ε = 300/70 000 + 0.002 × 3.974335 = 0.0042857 + 0.0079487 = 0.0122344; E_s = 300/0.0122344 = 24 521.1 MPa; 1/E_t = 1/70 000 + 0.002 × 20/280 × (300/280)^19 = 1.42857e-5 + 5.29911e-4, E_t = 1837.6 MPa; at yield 1/E_t = 1/70 000 + 0.002 × 20/280, E_t = 6363.64 MPa"
inputs = { E = "70 GPa", "σ_y" = "280 MPa", n = "20", "σ_max" = "300 MPa" }
expect = { "ε_m" = "0.0122344", "E_(s,m)" = "24521.1 MPa", "E_(t,m)" = "1837.6 MPa", "E_(t,y)" = "6363.64 MPa", "ε_y" = "0.0060" }
tolerance = "0.01%"

# Drawn by scripts/draw-figures.py (stress–strain curve; ADR-0049); edit freely.
[figure]
width = 110
shapes = [
  { line = [[14, 86], [104, 86]] },
  { line = [[14, 86], [14, 8]] },
  { note = [104, 93], text = "ε" },
  { note = [8, 10], text = "σ" },
  { poly = [[14, 86], [14.52, 83.83], [15.04, 81.67], [15.56, 79.5], [16.08, 77.33], [16.6, 75.17], [17.12, 73], [17.64, 70.83], [18.16, 68.67], [18.68, 66.5], [19.21, 64.33], [19.74, 62.17], [20.28, 60], [20.84, 57.83], [21.43, 55.67], [22.05, 53.5], [22.75, 51.33], [23.53, 49.17], [24.46, 47], [25.57, 44.83], [26.95, 42.67], [28.68, 40.5], [30.9, 38.33], [33.75, 36.17], [37.43, 34], [42.18, 31.83], [48.29, 29.67], [56.13, 27.5], [66.14, 25.33], [78.84, 23.17], [94.86, 21]], open = true, accent = true },
  { line = [[22, 86], [36.4, 26]], dashed = true },
  { note = [18, 93], text = "0.2 %" },
  { line = [[20, 61], [32, 72]] },
  { note = [36, 72], label = "E" },
  { marker = [34, 36], label = "σ_y" },
  { marker = [94.86, 21], label = "σ_max" },
]
+++

## Ramberg–Osgood stress–strain curve

The Ramberg–Osgood relation describes the smooth knee of a metal's stress–strain curve with three numbers: Young's modulus E, a reference stress, and an exponent n. In the form used here the reference stress is the 0.2 % offset yield strength σ_y, the stress at which the plastic strain is 0.002, so the curve passes through the yield point a tensile test reports. The strain is the elastic part σ/E plus a plastic part that grows as a power of the stress.

The relation fits the curve up to the ultimate strength. It has no yield plateau (a mild steel's Lüders band) and does not model necking, so stop the curve at or below the ultimate strength. The parameters here describe the engineering curve (nominal stress and strain, as a test reports them); the true curve follows from it.

### Inputs

```calc {description="Young's modulus (the initial slope)"}
E = 200 GPa_
```

```calc {description="0.2 % offset yield strength"}
σ_y = 250 MPa_
```

```calc {description="Hardening exponent: larger n gives a sharper knee and a flatter curve after yield (about 5 to 30 for most metals)"}
n = 10_
```

```calc {description="Highest stress the curve is drawn to (at most the ultimate strength)"}
σ_max = 400 MPa_
```

### The model

Each function takes the document's values as arguments, so it can be plotted and evaluated at any stress.

```calc {description="Engineering strain at stress σ: elastic plus plastic"}
ε(σ, E, σ_y, n) = σ / E + 0.002 × (σ / σ_y)^n
```

```calc {description="True stress from engineering stress and strain (constant volume)"}
σ_t(σ, ε) = σ × (1 + ε)
```

```calc {description="True (logarithmic) strain from engineering strain"}
ε_t(ε) = ln(1 + ε)
```

The tangent modulus is the slope dσ/dε of the curve. Differentiating ε(σ) gives its reciprocal in closed form, 1/E_t = 1/E + 0.002 n σ^(n−1)/σ_y^n. It starts at E and falls as the curve bends over. The secant modulus is the slope of the line from the origin to the point, σ/ε.

```calc {description="Tangent modulus dσ/dε at stress σ (closed form)"}
E_t(σ, E, σ_y, n) = 1 / (1 / E + 0.002 × n / σ_y × (σ / σ_y)^(n - 1))
```

```calc {description="Secant modulus σ/ε at stress σ (E at zero stress)"}
E_s(σ, E, σ_y, n) = { E if σ ≤ 0 'MPa'; σ / ε(σ, E, σ_y, n) otherwise }
```

The same curve in two other common forms: normalised by the yield point, ε/ε₀ = σ/σ₀ + α (σ/σ₀)^n with σ₀ = σ_y and ε₀ = σ_y/E; and as a power law of the plastic strain, σ = K′ ε_p^(1/n).

```calc
> Coefficient of the normalised form
α = 0.002 × E / σ_y = ??
> Strength coefficient of the power-law form
K′ = σ_y / 0.002^(1 / n) = ?? MPa
```

### At the yield strength

```calc
> Engineering strain at yield (σ_y/E + 0.002)
ε_y = ε(σ_y, E, σ_y, n) = ??
> True strain at yield
ε_(t,y) = ε_t(ε_y) = ??
> True stress at yield
σ_(t,y) = σ_t(σ_y, ε_y) = ?? MPa
> Tangent modulus at yield
E_(t,y) = E_t(σ_y, E, σ_y, n) = ?? MPa
> Secant modulus at yield
E_(s,y) = E_s(σ_y, E, σ_y, n) = ?? MPa
```

### At the end of the curve

```calc
> Engineering strain at σ_max
ε_m = ε(σ_max, E, σ_y, n) = ??
> True strain at σ_max
ε_(t,m) = ε_t(ε_m) = ??
> True stress at σ_max
σ_(t,m) = σ_t(σ_max, ε_m) = ?? MPa
> Tangent modulus at σ_max
E_(t,m) = E_t(σ_max, E, σ_y, n) = ?? MPa
> Secant modulus at σ_max
E_(s,m) = E_s(σ_max, E, σ_y, n) = ?? MPa
```

### Charts

The engineering curve and the true curve, strain in per cent. The true curve lies above and to the left of the engineering one, and the two part as the strain grows. A chart's probe gives the stress, tangent and secant at any point.

```calc {description="Engineering (σ) and true (σ_t) stress–strain curves"}
curves = plot([curve(ε(σ, E, σ_y, n), σ); curve(ε_t(ε(σ, E, σ_y, n)), σ_t(σ, ε(σ, E, σ_y, n)))], σ, 0 'MPa', σ_max) = ?? MPa, %
```

```calc {description="Tangent and secant moduli against stress"}
moduli = plot([E_t(σ, E, σ_y, n); E_s(σ, E, σ_y, n)], σ, 0 'MPa', σ_max) = ?? GPa, MPa
```

### Fitting n through a second point

If n isn't known, it can be fitted through one more point on the curve, usually the ultimate strength σ_u at the uniform elongation ε_u (the total strain there, elastic and plastic). The plastic strain at that point is ε_u − σ_u/E, and n is the power that takes 0.002 at σ_y to that value at σ_u. To draw the fitted curve, type the value of n_fit into n above.

```calc {description="Stress at the fit point (usually the ultimate strength, above σ_y)"}
σ_u = 400 MPa_
```

```calc {description="Total engineering strain at the fit point as a fraction (usually the uniform elongation; 0.15 for 15 %)"}
ε_u = 0.15_
```

```calc {description="Exponent n fitted through the yield and the fit point"}
n_fit = ln((ε_u - σ_u / E) / 0.002) / ln(σ_u / σ_y) = ??
```

### Post-yield range for an FE material

The curve beyond yield, from σ_y to σ_max at even steps of stress, with the engineering strain and stress and the true strain and stress. It is ready for an FE material table (multilinear isotropic hardening takes true stress against plastic strain: the true plastic strain is ε_t − σ_t/E, counted from its value at the first row). The table is live: it follows E, σ_y, n and σ_max. To keep a fixed copy, use Export values on a chart, which freezes the values as a table.

```calc {description="Post-yield curve, engineering and true, from σ_y to σ_max"}
post_yield = samples([curve(ε(σ, E, σ_y, n), σ); curve(ε_t(ε(σ, E, σ_y, n)), σ_t(σ, ε(σ, E, σ_y, n)))], σ, σ_y, σ_max, 21) = ?
```
