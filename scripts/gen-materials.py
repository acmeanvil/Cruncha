#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Materials libraries from Lacewing Lab's material library (ADR-0051).

    dart run --packages=$LACEWING/.dart_tool/package_config.json scripts/lacewing-materials/dump.dart > /tmp/lacewing-materials.json
    python3 scripts/gen-materials.py /tmp/lacewing-materials.json            # both libraries
    python3 scripts/gen-materials.py --builtin-only /tmp/lacewing-materials.json
    python3 scripts/gen-materials.py --check /tmp/lacewing-materials.json   # the built-in file is current

Writes two libraries:

- the built-in library, materials/cruncha.cruncha-materials.json in this repository: Cruncha's
  own generic materials (round typical values, GENERIC below) and, from Lacewing's materials,
  only the items whose source is US government work in the public domain (PUBLIC_DOMAIN below:
  NIST, NBS, NASA, the NRC's NUREG reports, Army and military handbooks). The owner decided
  this on 2026-12-05 (ADR-0051 item 1).
- the user library, lacewing.cruncha-materials.json in Cruncha's app data folder (macOS:
  ~/Library/Application Support/io.github.acmeanvil.cruncha/materials/; --user-dir elsewhere):
  every material, every item. Its sources include licensed standards and handbooks, so it is
  never written inside a git work tree: this script refuses one.

The dump's values are Lacewing's SI base units; the libraries write them in the units engineers
read (GPa, MPa, °C, W/(m·K), µm/(m·K), µΩ·m), converted exactly. Points Lacewing derives (K and G
from E and ν, c_p from k, ρ and α) are left out: the insert writes G's formula instead.
"""

import argparse
import json
import math
import os
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
BUILTIN = REPO / "materials" / "cruncha.cruncha-materials.json"

# Sources in the public domain: works of the US government (17 U.S.C. § 105), matched by the
# start of Lacewing's source title. The owner reviews this list (ADR-0051 §2).
PUBLIC_DOMAIN = [
    "NIST Cryogenic Material Properties",
    "Simon, Drexler & Reed, Properties of Copper and Copper Alloys at Cryogenic Temperatures, NIST Monograph 177",
    "Kasen, MacDonald, Beekman & Schramm (NBS)",
    "Chopra & Stevens, NUREG/CR-6909",
    "de Groh, Ellis & Loewenthal",
    "Maurya, Tanneru, Rajan, Pereira & Miller",
    "Matthews, Plane Strain Fracture Toughness (KIC) Data Handbook for Metals, AMMRC",
    "MIL-HDBK-149B",
    "MIL-S-16216K",
]

# Lacewing's properties: the calc name (ADR-0051 §4), what it is, the unit written, and the factor
# from Lacewing's SI value.
PROPERTIES = {
    "modulus": ("E", "Young's modulus", "GPa", 1e-9),
    "shearModulus": ("G", "Shear modulus", "GPa", 1e-9),
    "bulkModulus": ("K", "Bulk modulus", "GPa", 1e-9),
    "poissonsRatio": ("ν", "Poisson's ratio", "", 1.0),
    "yieldStrength": ("S_y", "Yield strength", "MPa", 1e-6),
    "tensileStrength": ("S_u", "Tensile strength", "MPa", 1e-6),
    "elongation": ("ε_f", "Elongation, %", "", 1.0),
    "strainHardeningModulus": ("E_h", "Strain hardening modulus", "MPa", 1e-6),
    "fractureToughness": ("K_Ic", "Fracture toughness K_Ic", "MPa·m^0.5", 1e-6),
    "thermalConductivity": ("k", "Thermal conductivity", "W/(m·K)", 1.0),
    "specificHeat": ("c_p", "Specific heat", "J/(kg·K)", 1.0),
    "thermalDiffusivity": ("D_th", "Thermal diffusivity", "mm²/s", 1e6),
    "meanCte": ("α", "Mean coefficient of thermal expansion", "µm/(m·K)", 1e6),
    "thermalExpansion": ("ε_th", "Thermal expansion from 20 °C (ΔL/L)", "", 1.0),
    "electricalResistivity": ("ρ_e", "Electrical resistivity", "µΩ·m", 1e6),
}

# Cruncha's own generic materials: round typical values for early estimates, not a design basis
# and from no table. E (GPa), ν, ρ (kg/m³), α (µm/(m·K)), k (W/(m·K)), c_p (J/(kg·K)).
GENERIC = [
    ("Steel (carbon, generic)", "Metal", "Carbon Steel", 200, 0.30, 7850, 12, 50, 490),
    ("Stainless steel (austenitic, generic)", "Metal", "Stainless Steel", 193, 0.29, 8000, 17, 16, 500),
    ("Aluminium alloy (generic)", "Metal", "Aluminum", 70, 0.33, 2700, 23, 150, 900),
    ("Titanium alloy (generic)", "Metal", "Titanium", 110, 0.34, 4500, 9, 7, 530),
    ("Copper (generic)", "Metal", "Copper", 120, 0.34, 8900, 17, 390, 385),
    ("Brass (generic)", "Metal", "Brass/Bronze", 100, 0.34, 8500, 20, 110, 380),
    ("Grey cast iron (generic)", "Metal", "Cast Iron", 100, 0.26, 7200, 11, 50, 460),
    ("Concrete (generic)", "Ceramic", "Concrete", 30, 0.20, 2400, 10, 1.7, 880),
    ("Glass (soda-lime, generic)", "Ceramic", "Glass", 70, 0.22, 2500, 9, 1.0, 840),
    ("Nylon 6/6 (generic)", "Polymer", "Plastic Unfilled", 3, 0.39, 1140, 80, 0.25, 1700),
    ("Polyethylene (HDPE, generic)", "Polymer", "Plastic Unfilled", 1, 0.42, 950, 150, 0.45, 1900),
]

ROOM = 293.15


def number(x, digits=10):
    """A value rounded to `digits` significant digits, as an int when it is one."""
    if x == 0 or not math.isfinite(x):
        return 0
    r = round(x, digits - 1 - int(math.floor(math.log10(abs(x)))))
    return int(r) if r == int(r) and abs(r) < 1e15 else r


def celsius(kelvin):
    return number(kelvin - 273.15, 8)


def slug(name):
    out = "".join(c.lower() if c.isalnum() else "-" for c in name)
    while "--" in out:
        out = out.replace("--", "-")
    return out.strip("-")


def subscript(key, n):
    """The n-th name of a kind: E, E_2; S_y, S_y2; K_Ic, K_Ic2."""
    if n == 1:
        return key
    return f"{key}{n}" if "_" in key else f"{key}_{n}"


def curve_key(key):
    """A property's function of temperature: E_T, S_yT, K_IcT."""
    return f"{key}T" if "_" in key else f"{key}_T"


class Builder:
    def __init__(self, keep_source):
        self.keep = keep_source  # title -> bool
        self.sources = []
        self.index = {}

    def source(self, s, licence):
        title = s["title"]
        if title not in self.index:
            link = s.get("link", "")
            # Links into the owner's own file library aren't for others; web links are kept.
            links = [p.strip() for p in link.split(";") if p.strip().startswith("http")]
            self.index[title] = len(self.sources)
            self.sources.append({"title": title, "link": links[0] if links else "", "licence": licence})
        return self.index[title]


def public(title):
    return any(title.startswith(p) for p in PUBLIC_DOMAIN)


def unique(names, key):
    n = 1
    while subscript(key, n) in names:
        n += 1
    name = subscript(key, n)
    names.add(name)
    return name


def convert(m, b, only_public, catalog_source):
    """One Lacewing material as a library material; None if nothing of it is kept."""
    licence = lambda t: "public-domain" if public(t) else "see source"
    keep = lambda s: not s["derived"] and (not only_public or public(s["title"]))
    names = set()
    props, curves, fits, facts = [], [], [], []

    if not only_public:
        basis = (m.get("notes") or "").split(".")[0].strip()
        for key, name, unit, value, f in [
            ("ρ", "Density", "kg/m³", m["density"], 1.0),
            ("E", "Young's modulus", "GPa", m["modulus"], 1e-9),
            ("S_y", "Yield strength", "MPa", m.get("yield"), 1e-6),
            ("S_u", "Tensile strength", "MPa", m.get("ultimate"), 1e-6),
        ]:
            if value is not None:
                props.append({"key": unique(names, key), "name": name, "value": number(value * f), "unit": unit,
                              "basis": basis, "source": catalog_source, "reference": "catalog row"})

    for prop, pts in m["points"].items():
        if prop not in PROPERTIES:
            continue
        key, name, unit, f = PROPERTIES[prop]
        groups = {}
        for p in pts:
            if keep(p["source"]):
                groups.setdefault(p["source"]["title"], []).append(p)
        for title, ps in groups.items():
            si = b.source(ps[0]["source"], licence(title))
            byT = {}
            for p in sorted(ps, key=lambda p: p["kelvin"]):
                byT.setdefault(round(p["kelvin"], 6), p)
            ps = list(byT.values())
            refs = []
            for p in ps:
                if p["reference"] not in refs:
                    refs.append(p["reference"])
            ref = refs[0] if len(refs) == 1 else f"{refs[0].split(';')[0]} (and {len(refs) - 1} more)"
            if len(ps) == 1:
                p = ps[0]
                at = "at room temperature" if abs(p["kelvin"] - ROOM) <= 5 else f"at {celsius(p['kelvin'])} °C"
                props.append({"key": unique(names, key), "name": name, "value": number(p["value"] * f), "unit": unit,
                              "basis": at, "source": si, "reference": p["reference"]})
            else:
                curves.append({"key": unique(names, curve_key(key)), "name": f"{name} against temperature", "x": "T",
                               "x_unit": "°C", "y_unit": unit,
                               "points": [[celsius(p["kelvin"]), number(p["value"] * f)] for p in ps],
                               "source": si, "reference": ref})

    for c in m["sn"]:
        if not keep(c["source"]):
            continue
        pts = {}
        for n, s in sorted(c["points"]):
            pts.setdefault(n, s)
        if len(pts) < 2:
            continue
        curves.append({"key": unique(names, "S_a"), "name": f"S-N curve, {c['name']}", "x": "N", "x_unit": "", "y_unit": "MPa",
                       "points": [[number(n), number(s * 1e-6)] for n, s in pts.items()], "log": True, "basis": c["basis"],
                       "source": b.source(c["source"], licence(c["source"]["title"])), "reference": c["reference"]})

    for c in m["creep"]:
        if not keep(c["source"]):
            continue
        pts = {}
        for k, s in sorted(c["points"]):
            pts.setdefault(round(k, 6), s)
        if len(pts) < 2:
            continue
        key = {"rupture": "σ_R", "creepStrain": "σ_C", "creepRate": "σ_M"}[c["kind"]]
        curves.append({"key": unique(names, key), "name": f"Creep: stress for {c['label']}", "x": "T", "x_unit": "°C",
                       "y_unit": "MPa", "points": [[celsius(k), number(s * 1e-6)] for k, s in pts.items()],
                       "basis": c["basis"], "source": b.source(c["source"], licence(c["source"]["title"])),
                       "reference": c["reference"]})

    for s in m["strainLife"]:
        if not keep(s["source"]):
            continue
        si = b.source(s["source"], licence(s["source"]["title"]))
        if s["model"] == "langer":
            fn = unique(names, "ε_a")
            ks = [unique(names, k) for k in ("A_L", "B_L", "C_L")]
            args = ", ".join(["N", *ks])
            fits.append({"name": "Strain-life, Langer (NUREG/CR-6909): ln N = A − B ln(ε_a% − C)",
                         "params": [{"key": ks[0], "value": number(s["a"]), "name": "Langer A"},
                                    {"key": ks[1], "value": number(s["b"]), "name": "Langer B"},
                                    {"key": ks[2], "value": number(s["c"]), "name": "Langer C, %"}],
                         "function": f"{fn}({args}) = ({ks[2]} + exp(({ks[0]} - ln(N)) / {ks[1]})) / 100",
                         "plot": {"series": f"{fn}({args})", "x": "N", "from": "10", "to": "10000000", "options": "log x, log y"},
                         "source": si, "reference": s["reference"]})
        else:
            fn = unique(names, "ε_aC")
            ks = [unique(names, k) for k in ("σ_F", "b_F", "ε_F", "c_F", "E_F")]
            args = ", ".join(["N", *ks])
            fits.append({"name": "Strain-life, Coffin-Manson-Basquin: ε_a = σ_F/E (2N)^b + ε_F (2N)^c",
                         "params": [{"key": ks[0], "value": number(s["fatigueStrength"] * 1e-6), "unit": "MPa", "name": "Fatigue strength coefficient σ_F'"},
                                    {"key": ks[1], "value": number(s["strengthExponent"]), "name": "Fatigue strength exponent b"},
                                    {"key": ks[2], "value": number(s["fatigueDuctility"]), "name": "Fatigue ductility coefficient ε_F'"},
                                    {"key": ks[3], "value": number(s["ductilityExponent"]), "name": "Fatigue ductility exponent c"},
                                    {"key": ks[4], "value": number(s["modulus"] * 1e-9), "unit": "GPa", "name": "Young's modulus of the fit"}],
                         "function": f"{fn}({args}) = {ks[0]} / {ks[4]} × (2 × N)^{ks[1]} + {ks[2]} × (2 × N)^{ks[3]}",
                         "plot": {"series": f"{fn}({args})", "x": "N", "from": "10", "to": "10000000", "options": "log x, log y"},
                         "source": si, "reference": s["reference"]})

    for t in m["transitions"]:
        if not keep(t["source"]):
            continue
        key, name = {"melting": ("T_m", "Melting temperature"), "softening": ("T_s", "Softening temperature"),
                     "glassTransition": ("T_g", "Glass transition temperature")}[t["kind"]]
        basis = f"range to {celsius(t['upperKelvin'])} °C" if t.get("upperKelvin") and t["upperKelvin"] > t["kelvin"] else ""
        props.append({"key": unique(names, key), "name": name, "value": celsius(t["kelvin"]), "unit": "°C", "basis": basis,
                      "source": b.source(t["source"], licence(t["source"]["title"])), "reference": t["reference"]})

    for e in m["dielectric"]:
        if not keep(e["source"]):
            continue
        at = f" at {number(e['thickness'] * 1e3)} mm" if e.get("thickness") else ""
        text = f"{number(e['voltsPerMetre'] * 1e-6)} kV/mm{at} ({e['method']})" + (f"; {e['note']}" if e.get("note") else "")
        facts.append({"label": "Dielectric strength", "text": text, "source": b.source(e["source"], licence(e["source"]["title"])),
                      "reference": e["reference"]})
    for t in m["tracking"]:
        if not keep(t["source"]):
            continue
        text = f"CTI {number(t['volts'])} V ({t['method']})" + (f"; {t['note']}" if t.get("note") else "")
        facts.append({"label": "Tracking index", "text": text, "source": b.source(t["source"], licence(t["source"]["title"])),
                      "reference": t["reference"]})
    for w in m["weldFillers"]:
        if not keep(w["source"]):
            continue
        parts = [f"{w['classification']} ({w['process']})"]
        if w.get("tensile"):
            parts.append(f"tensile {number(w['tensile'] * 1e-6)} MPa")
        if w.get("yield"):
            parts.append(f"yield {number(w['yield'] * 1e-6)} MPa")
        if w.get("elongation"):
            parts.append(f"elongation {number(w['elongation'])} %")
        if w.get("basis"):
            parts.append(w["basis"])
        if w.get("forThis"):
            parts.append(w["forThis"])
        facts.append({"label": "Weld filler", "text": ", ".join(parts), "source": b.source(w["source"], licence(w["source"]["title"])),
                      "reference": ""})
    if m.get("weldNote") and not only_public:
        facts.append({"label": "Welding", "text": m["weldNote"], "source": catalog_source, "reference": ""})

    if not (props or curves or fits or facts):
        return None
    out = {"id": slug(m["name"]), "name": m["name"], "type": m.get("type") or "", "group": m.get("group") or "",
           "specification": m.get("specification") or "", "notes": "" if only_public else (m.get("notes") or ""),
           "properties": props, "curves": curves, "fits": fits, "facts": facts}
    models = stress_strain_models(m, out, b, only_public, catalog_source)
    if models:
        out["models"] = models
    return out


# ADR-0053: the class table (cleared, numbers only), for whether Annex 3-D applies.
ASME3D_TABLE = REPO / "templates/materials/tables/materials.tables.asme3dClasses.cruncha.md"
ASME3D_LABELS = {"ferritic": "Ferritic steel", "stainlessAndNickel": "Stainless steel and nickel base alloys",
                 "duplex": "Duplex stainless steel", "precipitationHardeningNickel": "Precipitation-hardening, nickel-based austenitic alloys",
                 "aluminum": "Aluminum", "copper": "Copper", "titanium": "Titanium and zirconium"}


def asme3d_rows():
    import tomllib
    text = ASME3D_TABLE.read_text()
    front = text.split("+++")[1]
    return {r[0]: r[1:] for r in tomllib.loads(front)["table"]["rows"]}


def applies(cls, sy, su):
    row = asme3d_rows().get(ASME3D_LABELS.get(cls, ""))
    return bool(row) and sy > 0 and su > sy and row[0] * (row[1] - sy / su) > 0


def infer_class(kind, group, name):
    """Lacewing's CurveModel.infer (cruncha-templates materials.rs infer_asme3d_class)."""
    if kind and kind != "Metal":
        return None
    n = name.lower()
    if "duplex" in n:
        return "duplex"
    if "17-4" in n:
        return "ferritic"
    if "718" in n:
        return "precipitationHardeningNickel"
    return {"Stainless Steel": "stainlessAndNickel", "Super Alloy": "stainlessAndNickel", "Carbon Steel": "ferritic",
            "Aluminum": "aluminum", "Copper": "copper", "Brass/Bronze": "copper", "Titanium": "titanium"}.get(group)


def stress_strain_models(m, out, b, only_public, catalog_source):
    """A material's stress–strain model (ADR-0053 §3): Lacewing's own in the user library; in
    the built-in one, a class inferred for a metal whose E, S_y and S_u are kept. Annex 3-D only
    where it applies (R below the class's r₀), as Lacewing falls back to the elastic line."""
    have = {p["key"]: p for p in out["properties"]}
    def asme(cls, basis, source):
        sy, su = have.get("S_y"), have.get("S_u")
        if "E" in have and sy and su and sy["unit"] == su["unit"] and applies(cls, sy["value"], su["value"]):
            return [{"kind": "asme-3d", "class": cls, "basis": basis, "source": source, "reference": "Annex 3-D"}]
        return None
    if only_public:
        cls = infer_class(out["type"], out["group"], out["name"])
        src = have["S_u"]["source"] if "S_u" in have else 0
        return (asme(cls, "class inferred from type and group", src) if cls else None) or []
    model = m.get("curveModel") or {}
    kind = model.get("kind")
    if kind == "asme3D" and model.get("asmeClass"):
        return asme(model["asmeClass"], "", catalog_source) or [{"kind": "elastic", "class": "", "basis": "Annex 3-D doesn't apply (R at or above the class's r₀)", "source": catalog_source, "reference": ""}]
    if kind == "linearToFracture":
        return [{"kind": "linear-to-fracture", "class": "", "basis": "", "source": catalog_source, "reference": ""}]
    if kind == "elasticOnly":
        return [{"kind": "elastic", "class": "", "basis": "", "source": catalog_source, "reference": ""}]
    return []


def generic(b):
    si = b.source({"title": "Cruncha generic materials: round typical values for early estimates, from no table", "link": ""}, "cruncha")
    out = []
    for name, kind, group, e, nu, rho, alpha, k, cp in GENERIC:
        basis = "Typical, generic"
        props = [
            {"key": "E", "name": "Young's modulus", "value": e, "unit": "GPa", "basis": basis, "source": si, "reference": ""},
            {"key": "ν", "name": "Poisson's ratio", "value": nu, "unit": "", "basis": basis, "source": si, "reference": ""},
            {"key": "ρ", "name": "Density", "value": rho, "unit": "kg/m³", "basis": basis, "source": si, "reference": ""},
            {"key": "α", "name": "Coefficient of thermal expansion", "value": alpha, "unit": "µm/(m·K)", "basis": basis, "source": si, "reference": ""},
            {"key": "k", "name": "Thermal conductivity", "value": k, "unit": "W/(m·K)", "basis": basis, "source": si, "reference": ""},
            {"key": "c_p", "name": "Specific heat", "value": cp, "unit": "J/(kg·K)", "basis": basis, "source": si, "reference": ""},
        ]
        out.append({"id": "generic-" + slug(name), "name": name, "type": kind, "group": group, "specification": "",
                    "notes": "Generic: round typical values for early estimates; use a specific material's data for design.",
                    "properties": props, "curves": [], "fits": [], "facts": []})
    return out


def library(lib_id, title, version, notes, materials, b):
    return {"format": "cruncha-materials", "version": 1,
            "library": {"id": lib_id, "title": title, "version": version, "notes": notes},
            "sources": b.sources, "materials": materials}


def in_git_tree(path):
    p = path.resolve()
    for d in [p, *p.parents]:
        if (d / ".git").exists():
            return True
    return False


def app_data_dir():
    if sys.platform == "darwin":
        return Path.home() / "Library" / "Application Support" / "io.github.acmeanvil.cruncha"
    if os.name == "nt":
        return Path(os.environ["APPDATA"]) / "io.github.acmeanvil.cruncha"
    return Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share")) / "io.github.acmeanvil.cruncha"


def dumps(lib):
    return json.dumps(lib, ensure_ascii=False, indent=1) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dump", type=Path, help="the JSON scripts/lacewing-materials/dump.dart printed")
    ap.add_argument("--builtin-only", action="store_true", help="write only the built-in library")
    ap.add_argument("--check", action="store_true", help="fail if the built-in library isn't what the dump makes")
    ap.add_argument("--user-dir", type=Path, default=app_data_dir() / "materials", help="where the user library goes")
    a = ap.parse_args()
    ms = json.load(open(a.dump, encoding="utf-8"))["materials"]

    b = Builder(public)
    builtin = generic(b)
    for m in ms:
        c = convert(m, b, True, None)
        if c:
            c["id"] = "pd-" + c["id"]
            builtin.append(c)
    text = dumps(library("cruncha", "Cruncha built-in materials", "2026-12-05",
                         "Generic materials Cruncha writes, and data from public-domain US government sources (NIST, NBS, NASA, "
                         "NUREG, Army and military handbooks) from Lacewing Lab's library (ADR-0051).", builtin, b))
    if a.check:
        if not BUILTIN.exists() or BUILTIN.read_text(encoding="utf-8") != text:
            sys.exit(f"{BUILTIN.relative_to(REPO)} is stale: run scripts/gen-materials.py <dump>")
        print(f"{BUILTIN.relative_to(REPO)} is current")
        return
    BUILTIN.parent.mkdir(parents=True, exist_ok=True)
    BUILTIN.write_text(text, encoding="utf-8")
    print(f"wrote {BUILTIN.relative_to(REPO)}: {len(builtin)} materials, {len(b.sources)} sources")

    if a.builtin_only:
        return
    if in_git_tree(a.user_dir):
        sys.exit(f"refusing {a.user_dir}: it is inside a git work tree, and the user library holds licensed data (ADR-0051 §2)")
    u = Builder(None)
    catalog = u.source({"title": "Lacewing Lab material catalog (the owner's Materials_Hunt_List.xlsx): values as the row's basis says",
                        "link": ""}, "see source")
    user = [c for m in ms if (c := convert(m, u, False, catalog))]
    a.user_dir.mkdir(parents=True, exist_ok=True)
    out = a.user_dir / "lacewing.cruncha-materials.json"
    out.write_text(dumps(library("lacewing", "Lacewing Lab materials", "2026-12-05",
                                 "Every material of Lacewing Lab's library, built on this computer; its sources include licensed "
                                 "standards and handbooks, so it is not for sharing (ADR-0051 §2).", user, u)), encoding="utf-8")
    print(f"wrote {out}: {len(user)} materials, {len(u.sources)} sources")


if __name__ == "__main__":
    main()
