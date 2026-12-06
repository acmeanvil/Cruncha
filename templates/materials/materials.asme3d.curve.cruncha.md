+++
cruncha-template = 2
id = "materials.asme3d.curve"
version = "1.0.0"
title = "ASME VIII-2 Annex 3-D stress–strain curve"
summary = "A metal's true stress–strain curve by ASME BPVC VIII-2 Annex 3-D from E, the yield and ultimate strengths and its material class, with the engineering curve, the post-yield table for an FE material, validity checks, and the Ramberg–Osgood exponent fitted through its ultimate point."
category = ["Materials", "Stress–strain"]
tags = ["ASME VIII-2", "Annex 3-D", "stress-strain", "true stress", "true strain", "plasticity", "FE material", "Ramberg-Osgood", "chart"]
from = "lacewing:materials.rambergOsgood"
license = "GPL-3.0-or-later"
inputs = ["E", "S_y", "S_u", "c_m2", "r_0", "ε_p", "T_lim", "T_d"]
outputs = ["R", "m_2", "K", "m_1", "A_1", "A_2", "σ_(t,u)", "ε_(t,u)", "ε_(u,3D)", "n_RO"]

[[references]]
work = "ASME BPVC Section VIII Division 2 (2023)"
locator = "Annex 3-D, the stress–strain curve model: eqs. 3-D.1 to 3-D.14 and Table 3-D.1"

[[references]]
work = "Lacewing Lab, material details (cicada_core stress_strain.dart, Asme3DCurve)"
locator = "The same model, with its numbers used as worked examples here"

[[tests]]
name = "Closed-form parameters (ferritic steel)"
source = "By hand, E = 200 GPa, S_y = 250 MPa, S_u = 400 MPa, ferritic (Table 3-D.1: 0.60, r₀ = 1.00, εp = 2e-5): R = 250/400 = 0.625; m₂ = 0.60 × (1.00 − 0.625) = 0.225; K = 1.5 × 0.625^1.5 − 0.5 × 0.625^2.5 − 0.625^3.5 = 0.741159 − 0.154408 − 0.193010 = 0.393741; σ_t,u = 400 × e^0.225 = 500.9291 MPa"
basis = "closed-form"
inputs = { E = "200 GPa", "S_y" = "250 MPa", "S_u" = "400 MPa", "c_m2" = "0.6", "r_0" = "1", "ε_p" = "0.00002", "T_lim" = "480 °C", "T_d" = "20 °C" }
expect = { R = "0.625", "m_2" = "0.225", K = "0.3937406", "σ_(t,u)" = "500.929086 MPa" }
tolerance = "1e-6"

[[tests]]
name = "Lacewing Lab's Annex 3-D numbers (ferritic steel)"
source = "Lacewing Lab's Asme3DCurve (an independent implementation of Annex 3-D, Table 3-D.1 class 'Ferritic steel') for E = 200 GPa, S_y = 250 MPa, S_u = 400 MPa: m1 = 0.10251196, A1 = 473.727857 MPa, A2 = 700.704946 MPa, true strain at the true ultimate 0.22750805; the engineering strain there e^0.22750805 − 1 = 0.25546755 and n = ln((0.25546755 − 0.002)/0.002)/ln 1.6 = 10.3022367 (Lacewing's own fit through the true point gives 6.7956)"
basis = "other-method"
inputs = { E = "200 GPa", "S_y" = "250 MPa", "S_u" = "400 MPa", "c_m2" = "0.6", "r_0" = "1", "ε_p" = "0.00002", "T_lim" = "480 °C", "T_d" = "20 °C" }
expect = { "m_1" = "0.10251196", "A_1" = "473.727857 MPa", "A_2" = "700.704946 MPa", "ε_(t,u)" = "0.22750805", "ε_(u,3D)" = "0.25546755", "n_RO" = "10.3022367" }
tolerance = "1e-6"

[[tests]]
name = "Lacewing Lab's Annex 3-D numbers (aluminium)"
source = "Lacewing Lab's Asme3DCurve, class 'Aluminum' (Table 3-D.1: 0.52, r₀ = 0.98, εp = 5e-6), for E = 70 GPa, S_y = 240 MPa, S_u = 290 MPa: R = 0.82758621, m2 = 0.07925517, K = 0.30213264, m1 = 0.03192355, A1 = 293.260465 MPa, A2 = 383.774256 MPa, σ_t,u = 313.919347 MPa, true ultimate strain 0.08374118, engineering 0.08734743, n = 19.7004634"
basis = "other-method"
inputs = { E = "70 GPa", "S_y" = "240 MPa", "S_u" = "290 MPa", "c_m2" = "0.52", "r_0" = "0.98", "ε_p" = "0.000005", "T_lim" = "120 °C", "T_d" = "20 °C" }
expect = { R = "0.82758621", "m_2" = "0.07925517", K = "0.30213264", "m_1" = "0.03192355", "A_1" = "293.260465 MPa", "A_2" = "383.774256 MPa", "σ_(t,u)" = "313.919347 MPa", "ε_(t,u)" = "0.08374118", "ε_(u,3D)" = "0.08734743", "n_RO" = "19.7004634" }
tolerance = "1e-6"

# Labels name the template's own inputs and outputs (ADR-0049).
[figure]
width = 110
shapes = [
  { line = [[14, 86], [104, 86]] },
  { line = [[14, 86], [14, 8]] },
  { note = [104, 93], text = "ε_t" },
  { note = [6, 10], text = "σ_t" },
  { poly = [[14, 86], [15.1, 81.5], [16.2, 77], [17.3, 72.5], [18.4, 68], [19.5, 63.5], [20.6, 59], [21.8, 54.6], [23.3, 50.3], [25.4, 46.2], [28.4, 42.4], [32.6, 38.9], [38.1, 35.6], [45, 32.6], [53.4, 29.8], [63.3, 27.2], [74.8, 24.8], [87.8, 22.6], [98, 21]], open = true, accent = true },
  { line = [[98, 21], [104, 21]], dashed = true },
  { line = [[17, 70], [27, 80]] },
  { note = [31, 80], label = "E" },
  { marker = [21.8, 54.6], label = "S_y" },
  { marker = [98, 21], label = "σ_(t,u)" },
  { dimension = [[14, 92], [98, 92]], label = "ε_(t,u)" },
]
+++

## ASME VIII-2 Annex 3-D stress–strain curve

ASME's Section VIII Division 2, Annex 3-D, gives a metal's **true** stress–strain curve from four numbers: Young's modulus E, the yield strength S_y, the ultimate tensile strength S_u, and the material's class in Table 3-D.1. The curve is the elastic strain plus two plastic terms: one shapes the curve near yield, the other near the ultimate, and a tanh blends them across the knee (eqs. 3-D.1 to 3-D.13). It ends at the true ultimate stress σ_t,u = S_u e^m₂ (eq. 3-D.14); beyond it the code takes the material as perfectly plastic.

The model applies while R = S_y/S_u is below the class's r₀ (so m₂ > 0) and up to the class's upper temperature. Use E, S_y and S_u at the temperature of interest. This is the curve Lacewing Lab draws for a material; its worked examples here are Lacewing's numbers.

### Inputs

```calc {description="Temperature of E, S_y and S_u (with values against temperature, set them as functions of it)"}
T_d = 20 °C_
```

```calc {description="Young's modulus at the temperature"}
E = 200 GPa_
```

```calc {description="Yield strength at the temperature"}
S_y = 250 MPa_
```

```calc {description="Ultimate tensile strength at the temperature"}
S_u = 400 MPa_
```

The class's numbers come from Table 3-D.1 (the table template `materials.tables.asme3dClasses` inserts a row of them).

```calc {description="Coefficient of m₂ for the material class (Table 3-D.1)"}
c_m2 = 0.6_
```

```calc {description="Ratio limit r₀ for the class (Table 3-D.1)"}
r_0 = 1_
```

```calc {description="Proportional-limit strain εp for the class (Table 3-D.1)"}
ε_p = 0.00002_
```

```calc {description="Upper temperature of the model for the class (Table 3-D.1)"}
T_lim = 480 °C_
```

### Parameters

```calc {description="Yield to ultimate ratio"}
R = S_y / S_u = ??
```

```calc {description="Exponent of the large-strain term (eq. 3-D.9; Table 3-D.1)"}
m_2 = c_m2 × (r_0 - R) = ??
```

```calc
@test m_2 > 0
```

```calc
@test T_d ≤ T_lim
```

```calc {description="Blend parameter (eq. 3-D.7)"}
K = 1.5 × R^1.5 - 0.5 × R^2.5 - R^3.5 = ??
```

```calc {description="Exponent of the small-strain term, with the 0.2 % yield strain (eq. 3-D.8)"}
m_1 = (ln(R) + (ε_p - 0.002)) / ln(ln(1 + ε_p) / ln(1 + 0.002)) = ??
```

```calc {description="Coefficient of the small-strain term (eq. 3-D.5)"}
A_1 = S_y × (1 + 0.002) / ln(1 + 0.002)^m_1 = ?? MPa
```

```calc {description="Coefficient of the large-strain term (eq. 3-D.6)"}
A_2 = S_u × exp(m_2) / m_2^m_2 = ?? MPa
```

```calc {description="True ultimate stress, where the curve ends (eq. 3-D.14)"}
σ_(t,u) = S_u × exp(m_2) = ?? MPa
```

### The model

The blend's argument H, the two plastic terms blended, and the true strain: elastic plus the plastic part once it passes εp (eqs. 3-D.1 to 3-D.4, 3-D.10 to 3-D.13). Each function takes the parameters as arguments, so it can be charted and read at any true stress.

```calc {description="Argument of the tanh blend at true stress σ (eq. 3-D.10)"}
H_3D(σ, S_y, S_u, K) = 2 × (σ - (S_y + K × (S_u - S_y))) / (K × (S_u - S_y))
```

```calc {description="Plastic strain of the two terms, blended (eqs. 3-D.3, 3-D.4, 3-D.11 to 3-D.13)"}
γ_3D(σ, S_y, S_u, K, m_1, m_2, A_1, A_2) = (σ / A_1)^(1 / m_1) / 2 × (1 - tanh(H_3D(σ, S_y, S_u, K))) + (σ / A_2)^(1 / m_2) / 2 × (1 + tanh(H_3D(σ, S_y, S_u, K)))
```

```calc {description="True strain at true stress σ: elastic, plus the plastic part once it passes εp (eqs. 3-D.1, 3-D.2)"}
ε_3D(σ, E, S_y, S_u, K, m_1, m_2, A_1, A_2, ε_p) = σ / E + { γ_3D(σ, S_y, S_u, K, m_1, m_2, A_1, A_2) if γ_3D(σ, S_y, S_u, K, m_1, m_2, A_1, A_2) > ε_p; 0 otherwise }
```

```calc {description="True strain at the true ultimate stress"}
ε_(t,u) = ε_3D(σ_(t,u), E, S_y, S_u, K, m_1, m_2, A_1, A_2, ε_p) = ??
```

### Charts

The true curve, and the engineering curve from it (ε = e^ε_t − 1, σ = σ_t / (1 + ε)), strain in per cent. Point at a chart to read it; its tangent and secant give the moduli at a point.

```calc {description="True (σ_t against ε_t) and engineering stress–strain curves, to the true ultimate"}
curves_3D = plot([curve(ε_3D(σ, E, S_y, S_u, K, m_1, m_2, A_1, A_2, ε_p), σ); curve(exp(ε_3D(σ, E, S_y, S_u, K, m_1, m_2, A_1, A_2, ε_p)) - 1, σ / exp(ε_3D(σ, E, S_y, S_u, K, m_1, m_2, A_1, A_2, ε_p)))], σ, 0 'MPa', σ_(t,u)) = ?? MPa, %
```

### Post-yield range for an FE material

The true curve from yield to the true ultimate at even steps of true stress, ready for an FE material table (multilinear isotropic hardening takes true stress against plastic strain, ε_t − σ_t/E). The table is live: it follows E, S_y, S_u and the class.

```calc {description="Post-yield true curve, S_y to the true ultimate"}
post_yield_3D = samples(curve(ε_3D(σ, E, S_y, S_u, K, m_1, m_2, A_1, A_2, ε_p), σ), σ, S_y, σ_(t,u), 21) = ?
```

### Ramberg–Osgood fitted through the ultimate point

The Ramberg–Osgood curve ε = σ/E + 0.002 (σ/S_y)^n (template `materials.rambergOsgood.curve`) describes the engineering curve, so its n is fitted here through the engineering ultimate point: S_u at the engineering strain e^ε_t,u − 1. Lacewing Lab fits the same form through the true ultimate point instead, which gives a smaller n (6.80 against 10.30 for the ferritic example); the two describe different curves, and this one matches the Ramberg–Osgood template's meaning.

```calc {description="Engineering strain at the ultimate"}
ε_(u,3D) = exp(ε_(t,u)) - 1 = ??
```

```calc {description="Ramberg–Osgood exponent through the 0.2 % yield and the engineering ultimate point"}
n_RO = ln((ε_(u,3D) - S_u / E) / 0.002) / ln(S_u / S_y) = ??
```
