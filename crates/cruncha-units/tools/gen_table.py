# SPDX-License-Identifier: GPL-3.0-or-later
# Generate the Rust unit table from Hurmet's units.js JSON literal.
# Usage: python3 -I tools/gen_table.py <Hurmet src/units.js at 87f30ed0> src/table.rs
# (Hurmet's file: https://raw.githubusercontent.com/ronkok/Hurmet/87f30ed0/src/units.js)
import json, sys
src = open(sys.argv[1], encoding="utf-8").read()
marker = "export const unitTable = Object.freeze(JSON.parse(`"
start = src.index(marker) + len(marker)
end = src.index("`))", start)
text = src[start:end].replace("\\\\", "\\")  # template literal: \\ -> \
pairs = json.loads(text, object_pairs_hook=lambda p: p)
out = []
out.append("// SPDX-License-Identifier: GPL-3.0-or-later")
out.append("// Ported from Hurmet (https://hurmet.org), Copyright (c) 2026 Ronald Kok, MIT License; see LICENSE-HURMET.")
out.append("// Generated from Hurmet `src/units.js` (`unitTable`, commit 87f30ed0) by a script; do not edit by hand.")
out.append("")
out.append("//! Hurmet's unit table: name, factor numerator, factor denominator, gauge, misc, exponents.")
out.append("//! `misc` is `siSymbol`/`siWord` (SI prefixes allowed), a 3-letter currency code, or `0`.")
out.append("//! Exponents: length, mass, time, current, temperature, amount, luminous intensity, money.")
out.append("//!")
out.append("//! Corrections to Hurmet's data (see `CORRECTIONS` in tools/gen_table.py, with sources):")
out.append("//! - the Fahrenheit gauge is 459.67, not 459 (0 °F = 459.67 °R exactly);")
out.append("//! - tesla and gauss are kg·s⁻²·A⁻¹, not m⁻²·kg⁻²·s⁻²·A⁻¹ (ADR-0022);")
out.append("//! - ampere-turn and gilbert are a current, not temperature × luminous intensity (ADR-0022);")
out.append("//! - the conventional mercury and water columns (mmHg, cmHg, inHg, mH₂O, cmH₂O, inH₂O, ftH₂O),")
out.append("//!   the gauge of psig and barg (one standard atmosphere), the dalton, the poundal and the")
out.append("//!   footlambert have their NIST SP 811 / SI Brochure values (ADR-0032, UNIT-2);")
out.append("//! - the electronvolt, the dalton and the mole (and the katal) have their CODATA 2022 values (ADR-0043);")
out.append("//! - Mscfd, MMscfd and Mscfh are volume rates, and the smoot a length (ADR-0032);")
out.append("//! - factors of π are given to the 50 digits of `Rational::pi`, not 15 (ADR-0032, UNIT-5).")
out.append("")
out.append("pub(crate) type Row = (\n    &'static str,\n    &'static str,\n    &'static str,\n    &'static str,\n    &'static str,\n    [i8; 8],\n);")
out.append("")
out.append("#[rustfmt::skip]")
out.append("pub(crate) static UNIT_TABLE: &[Row] = &[")
# Cruncha's deliberate departures from Hurmet's data: name -> ({index: value}, note).
# Indexes: 0 factor numerator, 1 factor denominator, 2 gauge (added before the factor: SI =
# (x + gauge) × factor), 4 the exponents. Values are cited, not copied: NIST SP 811 (2008),
# Appendix B.8 and B.9; the SI Brochure, 9th ed. (2019), Table 8; ISO 80000-4.
FLUX_DENSITY = ({4: [0, 1, -2, -1, 0, 0, 0, 0]}, "corrected: Hurmet has [-2, -2, -2, -1, …] (ADR-0022)")
MMF = ({4: [0, 0, 0, 1, 0, 0, 0, 0]}, "corrected: Hurmet has temperature × luminous intensity (ADR-0022)")
# Conventional columns (NIST SP 811 B.8, footnotes: mercury 13.5951 g/cm³, water 1000 kg/m³,
# g_n = 9.80665 m/s²). 1 mmHg = 133.322 387 415 Pa; 1 mH₂O = 9806.65 Pa.
MMHG = ({0: "133.322387415", 1: "1"}, "corrected: Hurmet has 133 (NIST SP 811: 1.333 224 E+02 Pa) (ADR-0032)")
CMHG = ({0: "1333.22387415", 1: "1"}, "corrected: Hurmet has 1330 (NIST SP 811: 1.333 22 E+03 Pa) (ADR-0032)")
INHG = ({0: "3386.388640341", 1: "1"}, "corrected: Hurmet has 3378 (NIST SP 811: 3.386 389 E+03 Pa) (ADR-0032)")
MH2O = ({0: "9806.65", 1: "1"}, "corrected: Hurmet has 9807 (NIST SP 811: 9.806 65 E+03 Pa) (ADR-0032)")
CMH2O = ({0: "98.0665", 1: "1"}, "corrected: Hurmet has 98.07 (NIST SP 811: 9.806 65 E+01 Pa) (ADR-0032)")
INH2O = ({0: "249.08891", 1: "1"}, "corrected: Hurmet has 249.1 (NIST SP 811: 2.490 889 E+02 Pa) (ADR-0032)")
FTH2O = ({0: "2989.06692", 1: "1"}, "corrected: Hurmet has 2989 (NIST SP 811: 2.989 067 E+03 Pa) (ADR-0032)")
# A gauge pressure is the absolute one less a standard atmosphere, 101 325 Pa (NIST SP 811
# B.8; ISO 80000-4): 1.01325 bar, 101325 / 6894.757… = 14.695 948 775 513 psi.
BARG = ({2: "1.01325"}, "corrected: Hurmet has no gauge (one standard atmosphere, 1.01325 bar) (ADR-0032)")
PSIG = ({2: "14.695948775513"}, "corrected: Hurmet has 14.6959 (101325 Pa in psi) (ADR-0032)")
# The dalton (the atomic mass constant): 1.660 539 068 92 × 10⁻²⁷ kg (CODATA 2022; ADR-0043
# holds it to the adjustment the constants library carries). Hurmet's value is in grams.
DALTON = ({0: "1.66053906892e-27"}, "corrected: Hurmet has 1.66053872e-24, in grams (ADR-0032; CODATA 2022, ADR-0043)")
# The electronvolt: 1.602 176 634 × 10⁻¹⁹ J, exact since the 2019 SI (CODATA 2022).
EV = ({0: "1.602176634e-19"}, "corrected: Hurmet has 1.602176462e-19, CODATA 1998 (exact in the SI; ADR-0043)")
# The mole: 6.022 140 76 × 10²³ entities, exact since the 2019 SI (the Avogadro constant, CODATA 2022).
MOLE = ({0: "6.02214076e+23"}, "corrected: Hurmet has 6.02214179e+23, CODATA 2006 (exact in the SI; ADR-0043)")
SCFD = ({4: [3, 0, -1, 0, 0, 0, 0, 0]}, "corrected: Hurmet has no time (a volume, not a rate) (ADR-0032)")
PI = "3.1415926535897932384626433832795028841971693993751"
FOOTLAMBERT = ({0: "1", 1: "0.291863507960158704824624496742550987630684996596920890304"},
               "corrected: 1/π cd/ft², Hurmet has 1/π cd/m² (NIST SP 811: 3.426 259 E+00 cd/m²) (ADR-0032)")
CORRECTIONS = {
    "Fahrenheit": ({2: "459.67"}, "corrected: Hurmet has 459"),
    "°F": ({2: "459.67"}, "corrected: Hurmet has 459"),
    "℉": ({2: "459.67"}, "corrected: Hurmet has 459"),
    "T": FLUX_DENSITY, "tesla": FLUX_DENSITY, "G": FLUX_DENSITY, "gauss": FLUX_DENSITY,
    "At": MMF, "ampere turn": MMF, "Gi": MMF, "gilbert": MMF,
    "mmHg": MMHG, "cmHg": CMHG, "inHg": INHG, "in Hg": INHG,
    "mH₂O": MH2O, "cmH₂O": CMH2O, "inH₂O": INH2O, "ftH₂O": FTH2O, "ft water": FTH2O,
    "barg": BARG, "psig": PSIG,
    "Da": DALTON, "Dalton": DALTON, "amu": DALTON,
    "eV": EV, "electron volt": EV,
    "mol": MOLE, "mole": MOLE, "katal": MOLE,
    "Mscfd": SCFD, "MMscfd": SCFD, "Mscfh": SCFD,
    "smoot": ({4: [1, 0, 0, 0, 0, 0, 0, 0]}, "corrected: Hurmet has a mass (the smoot is 1.7018 m) (ADR-0032)"),
    # lb·ft/s² = 0.453 592 37 × 0.3048 N exactly (NIST SP 811: 1.382 550 E-01 N).
    "poundal": ({0: "0.138254954376", 1: "1"}, "corrected: Hurmet has lbf/32.174 (ADR-0032)"),
    "footlambert": FOOTLAMBERT, "ftl": FOOTLAMBERT,
    # The arcsecond, π/648000 rad; Hurmet's factor "4.3.14159265358979" doesn't parse.
    "as": ({0: PI}, "corrected: Hurmet's factor doesn't parse (ADR-0032)"),
    # (π/180)², to the same digits.
    "square degree": ({0: "0.000304617419786708599346743549378893553559064796519776359634231"},
                      "π to 50 digits (ADR-0032, UNIT-5)"),
}
# Multiples of π that Hurmet gives to 15 digits, so 1 gon = 0.899999999999999° (UNIT-5): to
# the 50 digits of `Rational::pi`, in any factor, so all angles share one π.
PI_DIGITS = {
    "3.14159265358979": PI,
    "6.28318530717959": "6.2831853071795864769252867665590057683943387987502",
    "6.28318530717958": "6.2831853071795864769252867665590057683943387987502",
    "12.5663706143592": "12.5663706143591729538505735331180115367886775975004",
    "31.4159265358979": "31.4159265358979323846264338327950288419716939937510",
}
seen = {}
for k, v in pairs:
    v = list(v)
    note = ""
    if k in CORRECTIONS:
        for i, val in CORRECTIONS[k][0].items():
            v[i] = val
    pi_fixed = False
    for i in (0, 1):
        if v[i] in PI_DIGITS:
            v[i] = PI_DIGITS[v[i]]
            pi_fixed = True
    ex = v[4]
    if len(ex) != 8:
        note = "  // Hurmet has a ninth exponent here (bug); dropped"
        ex = ex[:8]
    if k in seen:
        note += "  // duplicate key in Hurmet's JSON: the last one wins"
    if k in CORRECTIONS:
        note += "  // " + CORRECTIONS[k][1]
    if pi_fixed and "π to 50" not in note:
        note += ("; " if k in CORRECTIONS else "  // ") + "π to 50 digits (ADR-0032, UNIT-5)"
    seen[k] = True
    out.append("    (%s, %s, %s, %s, %s, [%s]),%s" % (
        json.dumps(k, ensure_ascii=False), json.dumps(v[0]), json.dumps(v[1]),
        json.dumps(v[2]), json.dumps(v[3]), ", ".join(str(x) for x in ex), note))
out.append("];")
open(sys.argv[2], "w", encoding="utf-8").write("\n".join(out) + "\n")
print(len(pairs), "rows", len(seen), "unique")
