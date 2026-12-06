# SPDX-License-Identifier: GPL-3.0-or-later
"""Write the table templates (ADR-0027) under templates/mechanical/tables/ (standard parts) and
templates/structural/shapes/ (the AISC, EN, cold-formed and aluminium shape databases) from a
JSON dump of Lacewing Lab's tables:

    dart run --packages=$LACEWING/.dart_tool/package_config.json scripts/lacewing-tables/dump.dart > tables.json
    python3 scripts/gen-table-templates.py tables.json [--only standard|pipe|shapes|asce7|asme3d]

($LACEWING is ~/Developer/Tension_Meter/App.) Lacewing's generators read the numbers from the
owner's licensed copies of the standards and record the table and page of each; the files
keep those citations. The column names and notes are Lacewing's own words.
"""

import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "templates/mechanical/tables"
VERSION = "1.0.0"
CATEGORY = ["Mechanical engineering", "Standard parts"]

# Lacewing calculator → (folder, subcategory, tags, its tables with each one's part name).
GROUPS = {
    "mechanical.hexScrews": ("screws", "Screws and bolts", ["hex bolt", "hex cap screw", "bolt dimensions", "fastener"], {
        "asme.hexCapScrew": "Hex cap screw", "asme.hexBolt": "Hex bolt", "iso.hexBolt": "Hex head bolt or screw"}),
    "mechanical.heavyHexScrews": ("screws", "Screws and bolts", ["heavy hex", "structural bolt", "bolt dimensions", "fastener"], {
        "asme.heavyHexScrew": "Heavy hex screw", "asme.heavyHexBolt": "Heavy hex bolt",
        "asme.structuralBolt": "Heavy hex structural bolt", "iso.heavyHexBolt": "Heavy hex structural bolt"}),
    "mechanical.socketHeadScrews": ("screws", "Screws and bolts", ["socket head cap screw", "SHCS", "fastener"], {
        "asme.socketHeadCapScrew": "Socket head cap screw", "iso.socketHeadCapScrew": "Socket head cap screw"}),
    "mechanical.lowHeadScrews": ("screws", "Screws and bolts", ["low head cap screw", "socket", "fastener"], {
        "asme.lowHeadCapScrew": "Low head socket cap screw", "din.lowHeadCapScrew": "Low head socket cap screw"}),
    "mechanical.buttonHeadScrews": ("screws", "Screws and bolts", ["button head cap screw", "BHCS", "fastener"], {
        "asme.buttonHeadCapScrew": "Button head socket cap screw", "iso.buttonHeadCapScrew": "Button head socket cap screw",
        "iso.flangedButtonHeadCapScrew": "Button head socket cap screw with collar"}),
    "mechanical.flatHeadScrews": ("screws", "Screws and bolts", ["flat head cap screw", "countersunk", "FHCS", "fastener"], {
        "asme.flatHeadCapScrew": "Flat countersunk head socket cap screw", "iso.flatHeadCapScrew": "Countersunk head socket cap screw"}),
    "mechanical.hexNuts": ("nuts", "Nuts", ["nut", "hex nut", "jam nut", "heavy hex nut", "fastener"], {
        "asme.hexNut": "Hex nut", "asme.hexJamNut": "Hex jam nut", "asme.heavyHexNut": "Heavy hex nut",
        "asme.heavyHexJamNut": "Heavy hex jam nut", "iso.hexNut": "Hex nut, style 1", "iso.thinNut": "Thin hex nut",
        "iso.heavyHexNut": "Heavy hex nut"}),
    "mechanical.washers": ("washers", "Washers", ["washer", "plain washer", "flat washer", "fastener"], {
        "asme.washerTypeAN": "Plain washer, Type A, N series", "asme.washerTypeAW": "Plain washer, Type A, W series",
        "asme.washerTypeBN": "Plain washer, Type B, narrow", "asme.washerTypeBR": "Plain washer, Type B, regular",
        "asme.washerTypeBW": "Plain washer, Type B, wide", "asme.washerTypeAOther": "Plain washer, Type A",
        "astm.f436Washer": "Hardened structural washer (F436)", "iso.washerSmall": "Plain washer, small series",
        "iso.washerNormal": "Plain washer, normal series", "iso.washerLarge": "Plain washer, large series",
        "iso.washerExtraLarge": "Plain washer, extra large series", "asme.metricWasherNarrow": "Metric plain washer, narrow",
        "asme.metricWasherRegular": "Metric plain washer, regular", "asme.metricWasherWide": "Metric plain washer, wide"}),
    "mechanical.boltGrades": ("grades", "Bolt grades", ["bolt grade", "property class", "proof strength", "tensile strength", "marking", "fastener"], {
        "boltGrades.sae": "SAE J429", "boltGrades.astmStructural": "ASTM", "boltGrades.astmPressure": "ASTM",
        "boltGrades.f593": "ASTM F593", "boltGrades.iso898": "ISO 898-1 property class"}),
    "mechanical.discSpringSizes": ("springs", "Disc springs", ["disc spring", "Belleville", "EN 16983", "DIN 2093", "spring"], {
        "en16983.seriesA": "Disc spring, series A", "en16983.seriesB": "Disc spring, series B",
        "en16983.seriesC": "Disc spring, series C"}),
}

# Symbols with a name of their own (a word, or one a calc can't spell).
NAMES = {
    "Sizes": "sizes", "Hardness": "hardness", "Marking": "marking", "Material": "material", "Nut": "nut",
    "Washer": "washer", "Group": "group", "UNC": "n_UNC", "UNF": "n_UNF", "FIM": "FIM", "P fine": "P_fine",
    "b ≤125": "b_1", "b ≤200": "b_2", "b >200": "b_3", "B ≤100": "B_1", "B >100": "B_2",
    "σII/III": "σ_(II,III)", "σOM": "σ_OM", "De/t": "ratio_Dt", "h0/t": "ratio_ht", "t′": "t′",
}


def var(c):
    """The calc name of a column: the symbol's tail as a subscript (dk → d_k), the limit with it
    (d_(k,max), F_max)."""
    sym, limit = c["symbol"], (None if c["limit"] == "nominal" else c["limit"])
    if c["name"] == "Thread length, L over 6 in":
        return "L_(T,long)"
    if sym in NAMES:
        base, sub = NAMES[sym], None
        if "_" in base and limit:
            base, sub = base.split("_", 1)
            sub = sub.strip("()")
    elif len(sym) > 1 and re.fullmatch(r"[A-Za-zα-ω][A-Za-z0-9]+", sym):
        base, sub = sym[0], sym[1:]
    else:
        base, sub = sym, None
    if limit:
        sub = f"{sub},{limit}" if sub else limit
    if not sub:
        return base
    return f"{base}_({sub})" if "," in sub else f"{base}_{sub}"


def unit_of(c, table_unit):
    kind = c["kind"]
    if kind == "length":
        return table_unit
    if kind == "stress":
        return "ksi" if table_unit == "in" else "MPa"
    if kind == "angle":
        return "°"
    if kind == "count":
        return c["unit"]
    return None


def s(x):
    return json.dumps(x, ensure_ascii=False)


def value(v):
    if v is None:
        return '""'
    if isinstance(v, str):
        return s(v)
    if isinstance(v, float) and v.is_integer():
        return str(int(v))
    return repr(v)


def write(path, head, columns, rows, row_notes, notes, unit, row_label, part, source, body=""):
    lines = ["+++", "# Generated by scripts/gen-table-templates.py from Lacewing Lab's tables (ADR-0027). Do not edit by hand.",
             "cruncha-template = 1"]
    for k in ("id", "version", "title", "summary"):
        lines.append(f"{k} = {s(head[k])}")
    lines.append(f"category = {s(head['category'])}")
    lines.append(f"tags = {s(head['tags'])}")
    lines.append(f"from = {s(head['from'])}")
    lines.append('license = "GPL-3.0-or-later"')
    for r in head["references"]:
        lines += ["", "[[references]]", f"work = {s(r['work'])}", f"locator = {s(r['locator'])}"]
    lines += ["", "[table]", f"unit = {s(unit)}", f"row_label = {s(row_label)}", f"part = {s(part)}", f"source = {s(source)}"]
    if notes:
        lines.append("notes = [")
        lines += [f"  {s(n)}," for n in notes]
        lines.append("]")
    lines.append("rows = [")
    lines += ["  [" + ", ".join(value(v) for v in r) + "]," for r in rows]
    lines.append("]")
    for c in columns:
        lines += ["", "[[table.columns]]", f"symbol = {s(c['symbol'])}", f"name = {s(c['name'])}"]
        if c.get("limit"):
            lines.append(f"limit = {s(c['limit'])}")
        if c.get("kind", "number") != "number":
            lines.append(f"kind = {s(c['kind'])}")
        if c.get("unit"):
            lines.append(f"unit = {s(c['unit'])}")
        lines.append(f"var = {s(c['var'])}")
    if row_notes:
        lines += ["", "[table.row_notes]"]
        lines += [f"{s(k)} = {s(v)}" for k, v in row_notes.items()]
    # A figure (ADR-0049) written by gen-template-figures.py or by hand is kept: it is last in
    # the front matter, and makes the file format 2.
    figure = existing_figure(path)
    if figure:
        lines[2] = "cruncha-template = 2"
        lines += ["", figure]
    lines.append("+++")
    text = "\n".join(lines) + "\n" + (("\n" + body.strip() + "\n") if body.strip() else "")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def existing_figure(path):
    """The `[figure]` section of the file at `path` as it is (comment line included), if any."""
    if not path.exists():
        return None
    front = path.read_text().split("+++")[1]
    m = re.search(r"(?m)^(# .*\n)?\[figure\]\n(?:(?!\[).*\n?)*", front)
    return m.group(0).rstrip() if m else None


def standard_tables(dump):
    by_id = {t["id"]: t for t in dump["tables"]}
    written = []
    for calc, (folder, sub, tags, tables) in GROUPS.items():
        for tid, part in tables.items():
            t = by_id[tid]
            cols = []
            for c in t["columns"]:
                cols.append({
                    "symbol": c["symbol"], "name": c["name"],
                    "limit": None if c["limit"] == "nominal" else c["limit"],
                    "kind": "text" if c["kind"] == "text" else "number",
                    "unit": unit_of(c, t["unit"]), "var": var(c),
                })
            # Two columns that would share a name get a number in the subscript.
            seen = {}
            for c in cols:
                n = seen.get(c["var"], 0)
                seen[c["var"]] = n + 1
                if n:
                    v = c["var"]
                    c["var"] = (v[:-1] + f",{n + 1})") if v.endswith(")") else (
                        f"{v.split('_', 1)[0]}_({v.split('_', 1)[1]},{n + 1})" if "_" in v else f"{v}_{n + 1}")
            rows = [[r["size"], *r["values"]] for r in t["rows"]]
            row_notes = {r["size"]: r["note"].rstrip(".") for r in t["rows"] if r["note"]}
            head = {
                "id": f"mechanical.tables.{tid}",
                "version": VERSION,
                "title": f"{t['title']}, {t['standard']}" if t["standard"] not in t["title"] else t["title"],
                "summary": f"{t['title']}: {len(rows)} {t['rowLabel'].lower()}s from {t['standard']}, each "
                           f"{t['rowLabel'].lower()} inserted as named values: "
                           + ", ".join(dict.fromkeys(c["name"].split(" (")[0].lower() for c in cols[:8])) + ".",
                "category": CATEGORY + [sub],
                "tags": tags + [t["standard"]],
                "from": f"lacewing:{calc}",
                "references": [{"work": t["standard"], "locator": t["reference"]}],
            }
            path = OUT / folder / f"mechanical.tables.{tid}.cruncha.md"
            write(path, head, cols, rows, row_notes, t["notes"], t["unit"], t["rowLabel"], part, t["reference"])
            written.append(path)
    return written


PIPE_BODY = """
```calc {{description="Inside diameter"}}
d = D - 2 × t = ?? {u}
```

```calc {{description="Metal area"}}
A = π/4 × (D^2 - d^2) = ?? {u}²
```

```calc {{description="Bore (flow) area"}}
A_b = π/4 × d^2 = ?? {u}²
```

```calc {{description="Second moment of area"}}
I = π/64 × (D^4 - d^4) = ?? {u}⁴
```

```calc {{description="Polar second moment (torsion constant)"}}
J = 2 × I = ?? {u}⁴
```

```calc {{description="Elastic section modulus"}}
S = I / (D / 2) = ?? {u}³
```

```calc {{description="Plastic section modulus"}}
Z = (D^3 - d^3) / 6 = ?? {u}³
```

```calc {{description="Radius of gyration"}}
r = sqrt(I / A) = ?? {u}
```
"""


def pipe_tables(dump):
    written = []
    sets = [
        ("steel", "Wrought steel pipe, NPS 1/8 to 14 (ASME B36.10M)", "Steel pipe, NPS",
         [p for p in dump["steelPipe"] if p["source"] == "machinerys"], "in"),
        ("steelLarge", "Wrought steel pipe, NPS 16 to 30 (ASME B36.10)", "Steel pipe, NPS",
         [p for p in dump["steelPipe"] if p["source"] == "crane"], "mm"),
        ("stainless", "Stainless steel pipe (ASME B36.19)", "Stainless steel pipe, NPS", dump["stainlessPipe"], "mm"),
    ]
    for key, title, part, sizes, wall_unit in sets:
        assert all(w["unit"] == wall_unit for p in sizes for w in p["walls"]), key
        weight = any(w["weightLbFt"] is not None for p in sizes for w in p["walls"])
        cols = [
            {"symbol": "Schedule", "name": "Schedule or weight designation", "kind": "text", "var": "schedule"},
            {"symbol": "D", "name": "Outside diameter", "unit": "in", "var": "D"},
            {"symbol": "t", "name": "Wall thickness", "unit": wall_unit, "var": "t"},
        ]
        if weight:
            cols.append({"symbol": "w", "name": "Plain-end weight, carbon steel", "unit": "lb/ft", "var": "w"})
        rows = []
        for p in sizes:
            for w in p["walls"]:
                label = " / ".join(w["designations"]) if w["designations"] else ("API 5L" if w["api5L"] else "")
                t = value(w["printed"])
                size = f"{p['nps']} × {t} {wall_unit}" + (f" ({label})" if label else "")
                row = [size, label, round(p["odIn"], 4), w["printed"]]
                if weight:
                    row.append(w["weightLbFt"])
                rows.append(row)
        source = sizes[0]["reference"]
        notes = [
            "A size is NPS × wall thickness, with its schedule or weight designation (STD, XS, XXS; 5S to 80S for stainless) "
            "where it has one; API 5L marks a wall only API 5L lists.",
            "The outside diameter is the NPS's; the wall is as the source prints it (inches in Machinery's, millimetres in Crane).",
            "The cells after the values compute the inside diameter and the section: metal and bore areas, I, J, the elastic "
            "and plastic section moduli and the radius of gyration.",
        ]
        if weight:
            notes.append("The weight is the tabulated plain-end weight of carbon steel pipe in lb/ft (B36.10M: "
                         "W = 10.68 (D − t) t, D and t in inches).")
        head = {
            "id": f"mechanical.tables.pipe.{key}",
            "version": VERSION,
            "title": title,
            "summary": f"{title}: {len(rows)} sizes (NPS and wall), each inserted with its outside diameter and wall, then "
                       "the inside diameter, areas, second moments, section moduli and radius of gyration.",
            "category": CATEGORY + ["Pipe"],
            "tags": ["pipe", "schedule", "NPS", "pipe size", "section properties", "B36.10", "B36.19"],
            "from": "lacewing:mechanical.pipeSizes",
            "references": [{"work": "ASME B36.19" if key == "stainless" else "ASME B36.10M", "locator": source}],
        }
        u = "in" if wall_unit == "in" else "mm"
        path = OUT / "pipe" / f"mechanical.tables.pipe.{key}.cruncha.md"
        write(path, head, cols, rows, {}, notes, "in", "Size", part, source, PIPE_BODY.format(u=u))
        written.append(path)
    return written


SHAPES = ROOT / "templates/structural/shapes"

# Shape symbols a calc can't spell as they are, or that read better as AISC writes them.
SHAPE_NAMES = {
    "OD": "OD", "ID": "ID", "x": "x̄", "y": "y\u0304", "bf/2tf": "λ_f", "b/t": "λ_b", "b/tdes": "λ_(b,des)",
    "h/tw": "λ_w", "h/tdes": "λ_(h,des)", "D/t": "λ_D", "tan(α)": "tanα", "Wel.y": "W_(el,y)", "Wpl.y": "W_(pl,y)",
    "Wel.z": "W_(el,z)", "Wpl.z": "W_(pl,z)", "alpha": "α", "clsMyS355": "cls_(y,355)", "clsMyS460": "cls_(y,460)",
    "clsNS355": "cls_(N,355)", "clsNS460": "cls_(N,460)", "beta": "β", "Rt": "ratio_Rt", "bt": "λ_b", "slope": "slope",
    "W": "W", "G": "G", "J": "J", "A": "A", "H": "H", "C": "C",
}

US = {"length": "in", "area": "in²", "length3": "in³", "length4": "in⁴", "length6": "in⁶", "ratio": None, "weight": "lbf/ft"}


def shape_var(sym):
    if sym in SHAPE_NAMES:
        return SHAPE_NAMES[sym]
    if len(sym) > 1 and re.fullmatch(r"[A-Za-zα-ω][A-Za-z0-9]+", sym):
        return f"{sym[0]}_{sym[1:]}"
    return sym


def scaled(v, k):
    """v × 10^k, exactly as a decimal shift."""
    from decimal import Decimal
    x = Decimal(repr(v)).scaleb(k)
    return int(x) if x == x.to_integral_value() else float(x)


def shape_table(path, head, fields, rows, part, source, notes, body=""):
    """fields: (symbol, label, unit, scale exponent); rows: (designation, values by symbol)."""
    used = [f for f in fields if any(f[0] in v for _, v in rows)]
    cols = [{"symbol": sym, "name": label, "kind": "number", "unit": unit, "var": shape_var(sym)} for sym, label, unit, _ in used]
    out = []
    for name, v in rows:
        r = [name]
        for sym, _, _, k in used:
            x = v.get(sym)
            r.append(None if x is None else (scaled(x, k) if k else x))
        out.append(r)
    write(path, head, cols, out, {}, notes, "in" if "in" in {c["unit"] for c in cols} else "mm", "Shape", part, source, body)


# ArcelorMittal's V2026-1 programme prints the radii of gyration of its I, H and channel sections
# to one decimal in cm, and for the I and H sections cut short rather than rounded (IPE 80: i_z
# printed 1.0 cm, √(I_z/A) of the same row 1.057 cm; HE 300 B: i_y 12.9 cm, √(I_y/A) 12.99 cm),
# up to 5.4 % low (ADR-0032 TPL-1). Those families carry no radius column: the radius is computed
# from the row's own I and A, which the programme prints to four figures. Angles print two
# decimals that agree with √(I/A) within 0.5 %, so their columns stay as printed.
EN_RADII = {"iy": ("Iy", "strong axis (EN iy)"), "iz": ("Iz", "weak axis (EN iz)")}
EN_ANGLES = {"L", "LU"}
EN_VERSION = "1.1.0"  # 1.1.0: the I, H and channel radii computed (TPL-1)


# The ADM's taper-flange tables (5, American standard channels; 11, American standard I-beams)
# print the average flange thickness as "t" and the flange tip thickness as "tf" (ADM 2015
# Part V pp. V-8, V-15): the opposite of what this table's symbols suggest (ADR-0032 TPL-4).
ADM_TAPER = {"5", "11"}
ADM_TAPER_LABELS = {"tf": "Average flange thickness (the ADM's t)", "t1": "Flange tip thickness (the ADM's tf)"}
ADM_TAPER_VERSION = "1.0.1"  # 1.0.1: the flange thickness columns say which ADM symbol they are


def en_radius_body():
    cells = []
    for i, (big, axis) in EN_RADII.items():
        cells.append(f'```calc {{description="Radius of gyration, {axis}: √({big}/A), as the programme prints it only to one decimal"}}\n'
                     f"{shape_var(i)} = sqrt({shape_var(big)} / A) = ?? cm\n```")
    return "\n\n".join(cells)


def shape_head(tid, title, sub, calc, tags, work, locator, n, cols_hint):
    return {
        "id": tid, "version": VERSION, "title": title,
        "summary": f"{title}: {n} shapes, each inserted as named values: {cols_hint}.",
        "category": ["Structural engineering", "Shapes", sub], "tags": tags, "from": f"lacewing:{calc}",
        "references": [{"work": work, "locator": locator}],
    }


def slug(s):
    """An id segment: "HE AA" → heAA, "IPE" → ipe, "Non-structural studs" → nonStructuralStuds."""
    t = re.findall(r"[A-Za-z0-9]+", s.replace("HSSround", "HSS round"))
    return t[0].lower() + "".join(w if w.isupper() else w.capitalize() for w in t[1:])


def shape_tables(dump):
    sh = dump["shapes"]
    written = []
    # AISC Shapes Database v16.0: one table per family (HSS split into rectangular and round).
    a = sh["aisc"]
    fields = [(f["symbol"], f["label"], US[f["unit"]], 0) for f in a["fields"]]
    groups = {}
    for r in a["rows"]:
        g, title = r["group"], r["groupTitle"]
        if g == "HSS":
            rect = r["name"].count("X") == 2
            g, title = ("HSS", "HSS, rectangular and square") if rect else ("HSSround", "HSS, round")
        groups.setdefault((g, title), []).append((r["name"], r["values"]))
    for (g, title), rows in groups.items():
        tid = f"structural.tables.aisc.{slug(g)}"
        head = shape_head(tid, f"{title}, AISC", "AISC shapes", "structural.aiscShapes",
                          ["AISC", "shape", "section properties", "steel", title.split(" (")[0]], "AISC Shapes Database",
                          f"v16.0 (Aug. 2023), {title}", len(rows), "area, depth, flange and web, I, S, Z, r, J, Cw")
        notes = ["Values as the AISC Shapes Database v16.0 tabulates them (consistent with the Steel Construction Manual, "
                 "16th ed.), in US units; W is the nominal weight in lbf/ft.",
                 "Columns the family doesn't tabulate are left out."]
        path = SHAPES / "aisc" / f"{tid}.cruncha.md"
        shape_table(path, head, fields, rows, "AISC", a["source"], notes)
        written.append(path)
    # ArcelorMittal (EN 10365, EN 10056-1): one table per family; units as printed (mm, cm², cm⁴…).
    e = sh["en"]
    def en_unit(f):
        u, k = f["unit"], f["factor"]
        sym = f["symbol"]
        if u == "weight":
            return "kg/m", 0
        if u == "length":
            return ("mm" if abs(k - 1e-3) < 1e-12 else "cm"), 0
        if u in ("area", "length3", "length4"):
            return {"area": "cm²", "length3": "cm³", "length4": "cm⁴"}[u], 0
        if u == "length6":
            return "cm⁶", 3  # tabulated in 10³ cm⁶
        if sym.startswith("ApV"):
            return "1/m", 0
        return {"AL": "m²/m", "AG": "m²/tonne", "alpha": "°"}.get(sym), 0
    fields = []
    for f in e["fields"]:
        unit, k = en_unit(f)
        label = f["label"] + (" (tabulated in 10³ cm⁶)" if k else "")
        fields.append((f["symbol"], label, unit, k))
    groups = {}
    for r in e["rows"]:
        groups.setdefault(r["group"], []).append((r["name"], r["values"]))
    for fam, rows in groups.items():
        title, pages = e["families"][fam]["title"], e["families"][fam]["pages"]
        tid = f"structural.tables.en.{slug(fam)}"
        head = shape_head(tid, f"{title}, EN", "EN sections", "structural.enShapes",
                          ["EN 10365", "Eurocode", "shape", "section properties", "steel", fam], "ArcelorMittal Europe, Sections and Merchant Bars",
                          f"sales programme V2026-1, {title}, {pages}", len(rows), "mass, dimensions, A, I, W_el, W_pl, i, I_t, I_w, classes")
        notes = ["Dimensions to EN 10365:2017 (angles EN 10056-1:2017); properties and cross-section classes to EN 1993-1-1:2005, "
                 "as ArcelorMittal's sales programme V2026-1 tabulates them: mm, cm², cm³, cm⁴, radii and positions in cm.",
                 "Iw is tabulated in 10³ cm⁶; here it is in cm⁶ (the tabulated value × 1000).",
                 "Classes are numbers (1 to 4) for bending about the strong axis and for compression, in S355 and S460.",
                 "Columns the family doesn't tabulate are left out."]
        fam_fields, body = fields, ""
        if fam not in EN_ANGLES:
            fam_fields = [f for f in fields if f[0] not in EN_RADII]
            body = en_radius_body()
            notes.append("The radii of gyration i_y and i_z are computed from the row's I and A: the programme prints them to "
                         "one decimal only, cut short for the I and H sections (up to 5 % low).")
            head["version"] = EN_VERSION
        path = SHAPES / "en" / f"{tid}.cruncha.md"
        shape_table(path, head, fam_fields, rows, "EN section", f"{e['source']}, {title}, {pages}", notes, body)
        written.append(path)
    # SFIA cold-formed steel framing: one table per group.
    c = sh["sfia"]
    allow = {"Ma": "in·kip", "Mad": "in·kip", "Vag": "lbf", "Vanet": "lbf", "Va": "lbf", "Lu": "in"}
    groups = {}
    for r in c["rows"]:
        groups.setdefault(r["group"], []).append((r["name"], r["values"]))
    for g, rows in groups.items():
        fields = []
        for f in c["fields"]:
            if f["unit"] == "allowable":
                unit = "ft·lbf" if (f["symbol"] == "Ma" and g == "Hat furring channels") else allow[f["symbol"]]
                label = f["label"].split(" (")[0]
            else:
                unit = "ksi" if f["symbol"] == "Fy" else US[f["unit"]]
                label = f["label"].replace(" (ksi)", "")
            fields.append((f["symbol"], label, unit, 0))
        tid = f"structural.tables.sfia.{slug(g)}"
        head = shape_head(tid, f"Cold-formed steel {g.lower()}, SFIA", "Cold-formed steel", "structural.coldFormedShapes",
                          ["SFIA", "cold-formed", "stud", "track", "AISI S100", "section properties"], "SFIA Technical Guide for Cold-Formed Steel Framing Products",
                          f"v2025.1, {g.lower()}", len(rows), "thickness, F_y, A, I, S, effective properties, allowables")
        notes = ["As the SFIA Technical Guide v2025.1 tabulates them (properties to AISI S100-16 and S2-20), in US units; a "
                 "designation's yield strength is in brackets.",
                 "Allowable moments and shears are ASD values from the guide; J is in in⁴ (the guide tabulates J × 1000)."]
        path = SHAPES / "coldFormed" / f"{tid}.cruncha.md"
        shape_table(path, head, fields, rows, "Cold-formed", f"{c['source']}, {g.lower()}", notes)
        written.append(path)
    # Aluminum Design Manual 2015 Part V: one table per ADM table.
    m = sh["adm"]
    fields = [(f["symbol"], f["label"], ("°" if f["symbol"] == "alpha" else US[f["unit"]]), 0) for f in m["fields"]]
    fields.append(("slope", "Flange slope", None, 0))
    od = {round(p["odIn"], 3): p["nps"] for p in dump["steelPipe"]}
    groups = {}
    for r in m["rows"]:
        name = r["name"]
        if r["group"] == "22":  # Lacewing's pipe labels lost their schedules: name by NPS and wall
            name = f"NPS {od[round(r['values']['OD'], 3)]} × {value(r['values']['t'])} in"
        groups.setdefault(r["group"], []).append((name, r["values"]))
    for n, rows in groups.items():
        title = m["tables"][n]
        tid = f"structural.tables.adm.table{n}"
        head = shape_head(tid, f"Aluminum {title[0].lower() + title[1:]}, ADM Table {n}", "Aluminum shapes", "structural.admShapes",
                          ["Aluminum Design Manual", "ADM", "aluminum", "shape", "section properties"], "Aluminum Association, Aluminum Design Manual",
                          f"2015, Part V, Table {n} ({title})", len(rows), "dimensions, A, I, S, Z, r, J, Cw")
        notes = ["As the Aluminum Design Manual 2015 Part V tabulates them, in US units; W is the weight of 6061 in lbf/ft."]
        if n == "22":
            notes.append("Each pipe is named by its NPS and wall: the schedules in Lacewing's data were misread, so they are left out.")
        tbl_fields = fields
        if any("t1" in v for _, v in rows) and any("tf" in v for _, v in rows) and n in ADM_TAPER:
            # The taper-flange tables head the average flange thickness "t" and the tip thickness
            # "tf": say so, since this table's tf (t_f) is the average (TPL-4).
            tbl_fields = [(s, ADM_TAPER_LABELS.get(s, lbl), u, k) for s, lbl, u, k in fields]
            head["version"] = ADM_TAPER_VERSION
        path = SHAPES / "aluminum" / f"{tid}.cruncha.md"
        shape_table(path, head, tbl_fields, rows, "Aluminum", f"{m['source']}, Table {n} ({title})", notes)
        written.append(path)
    return written


ASCE7 = ROOT / "templates/structural/tables/asce7"
ASCE_SRC = "ASCE/SEI 7-10, Minimum Design Loads for Buildings and Other Structures"


def asce7_tables(dump):
    """ASCE 7-10's coefficient tables. Column names are the loads templates' input names, so a
    row binds to them; where ASCE interpolates, each tabulated point is a row."""
    a = dump["asce7"]
    out = []

    def table(key, title, calc, locator, part, cols, rows, notes, tags):
        tid = f"structural.tables.asce7.{key}"
        head = {"id": tid, "version": VERSION, "title": f"{title}, ASCE 7-10",
                "summary": f"{title} (ASCE 7-10 {locator}): pick a row to insert "
                           + ", ".join(c["var"] for c in cols if c.get("kind") != "text") + ".",
                "category": ["Structural engineering", "Loads", "ASCE 7 tables"], "tags": ["ASCE 7", "ASCE 7-10"] + tags,
                "from": f"lacewing:{calc}", "references": [{"work": "ASCE/SEI 7-10", "locator": locator}]}
        path = ASCE7 / f"{tid}.cruncha.md"
        write(path, head, cols, rows, {}, notes, "in", "Case", part, f"{ASCE_SRC}, {locator}")
        out.append(path)

    num = lambda sym, name, var, unit=None: {"symbol": sym, "name": name, "kind": "number", "unit": unit, "var": var}
    table("importance", "Importance factors by risk category", "structural.snow", "Table 1.5-2 (risk categories, Table 1.5-1)",
          "Risk category", [num("Is", "Snow importance factor", "I_s"), num("Ie", "Seismic importance factor", "I_e")],
          [[f"Risk category {r['label']}", r["Is"], r["Ie"]] for r in a["risk"]],
          ["Risk categories are defined in Table 1.5-1 by the use and occupancy of the building."], ["importance factor", "risk category", "snow", "seismic"])
    rows = []
    for t in a["ce"]:
        for exp, v in zip(["fully exposed", "partially exposed", "sheltered"], t["ce"]):
            if v is not None:
                rows.append([f"{t['label']}, {exp}", v])
    table("snowExposure", "Snow exposure factor Ce", "structural.snow", "Table 7-2", "Snow exposure",
          [num("Ce", "Exposure factor", "C_e")], rows,
          ["Rows are the surface roughness category and the roof's exposure (Table 7-2's footnotes define fully, partially "
           "and sheltered); the table gives no sheltered value above the tree line or in Alaska without trees."],
          ["snow", "exposure factor"])
    table("snowThermal", "Snow thermal factor Ct", "structural.snow", "Table 7-3", "Thermal condition",
          [num("Ct", "Thermal factor", "C_t")], [[t["label"], t["ct"]] for t in a["ct"]], [], ["snow", "thermal factor"])
    for key, name, sym, var, pts, calc, loc, ps in [
            ("siteFa", "Site coefficient Fa", "Fa", "F_a", a["fa"], "structural.seismic", "Table 11.4-1", "S_S"),
            ("siteFv", "Site coefficient Fv", "Fv", "F_v", a["fv"], "structural.seismic", "Table 11.4-2", "S_1")]:
        rows = []
        for r in pts["rows"]:
            for i, (x, v) in enumerate(zip(pts["points"], r["values"])):
                rel = "≤" if i == 0 else ("≥" if i == len(pts["points"]) - 1 else "=")
                rows.append([f"Site class {r['label']}, {ps} {rel} {value(x)}", v])
        table(key, name, calc, loc, "Site class", [num(sym, name, var)], rows,
              [f"Interpolate linearly in {ps} between rows of the same site class (the standard's note a); below the "
               f"first point use its value, above the last use the last.",
               "Site class F needs a site response analysis (Section 21.1); the table gives no value."], ["seismic", "site class", "site coefficient"])
    table("seismicSystems", "Seismic force-resisting systems", "structural.seismic", "Table 12.2-1 (a selection), with Table 12.8-2",
          "Seismic system",
          [num("R", "Response modification coefficient", "R"), num("Ω0", "Overstrength factor", "Ω_0"),
           num("Cd", "Deflection amplification factor", "C_d"), num("Ct", "Period coefficient Ct (Table 12.8-2, hn in ft)", "C_t"),
           num("x", "Period exponent x (Table 12.8-2)", "x")],
          [[s["label"], s["R"], s["omega0"], s["Cd"], s["ct"], s["x"]] for s in a["systems"]],
          ["A selection of Table 12.2-1's systems, labelled by its line (C1, B2, …); its height limits and detailing "
           "requirements are not included, so check the system's line in the standard.",
           "Ct and x are Table 12.8-2's for the system's structure type, with hn in ft."], ["seismic", "R", "Cd", "overstrength"])
    names = {"steelMrf": "Steel moment-resisting frames", "concreteMrf": "Concrete moment-resisting frames",
             "ebf": "Steel eccentrically braced and buckling-restrained braced frames", "other": "All other structural systems"}
    table("periodParameters", "Approximate period parameters Ct and x", "structural.seismic", "Table 12.8-2", "Structure type",
          [num("Ct", "Period coefficient (hn in ft)", "C_t"), num("x", "Period exponent", "x")],
          [[names[p["name"]], p["ct"], p["x"]] for p in a["periods"]],
          ["Ct is for hn in ft; the table's SI values are in brackets there."], ["seismic", "period"])
    table("periodCu", "Coefficient for the upper limit on period Cu", "structural.seismic", "Table 12.8-1", "S_D1",
          [num("Cu", "Coefficient for upper limit on calculated period", "C_u")],
          [[("S_D1 ≥ " if i == len(a["cu"]) - 1 else ("S_D1 ≤ " if i == 0 else "S_D1 = ")) + value(c["sd1"]), c["cu"]] for i, c in enumerate(a["cu"])],
          ["Interpolate linearly in S_D1 between rows."], ["seismic", "period"])
    return out


ASME3D = ROOT / "templates/materials/tables"


def asme3d_tables(dump):
    """ASME VIII-2 Table 3-D.1's material classes for the Annex 3-D stress–strain curve (ADR-0053,
    cleared by the owner 2026-12-05): numbers only, as Lacewing's model reads them. The column
    names are the inputs of materials.asme3d.curve, so a row binds to them."""
    if "asme3d" not in dump:
        return []
    tid = "materials.tables.asme3dClasses"
    locator = "Annex 3-D, Table 3-D.1"
    num = lambda sym, name, var, unit=None: {"symbol": sym, "name": name, "kind": "number", "unit": unit, "var": var}
    cols = [num("m2 coefficient", "Coefficient of m₂ = c (r₀ − R)", "c_m2"), num("r0", "Ratio limit r₀ (R = yield / ultimate below it)", "r_0"),
            num("εp", "Proportional-limit strain", "ε_p"), num("Tmax", "Upper temperature for the model", "T_lim", "°C")]
    head = {"id": tid, "version": VERSION, "title": "Material classes of the Annex 3-D stress–strain curve, ASME VIII-2",
            "summary": f"Material classes of ASME BPVC VIII-2 {locator}: pick a class to insert c_m2, r_0, ε_p and T_lim for materials.asme3d.curve.",
            "category": ["Materials", "Stress–strain"], "tags": ["ASME VIII-2", "Annex 3-D", "stress-strain", "material class", "true stress"],
            "from": "lacewing:materials.rambergOsgood", "references": [{"work": "ASME BPVC Section VIII Division 2 (2023)", "locator": locator}]}
    path = ASME3D / f"{tid}.cruncha.md"
    write(path, head, cols, [[c["label"], c["m2"], c["r0"], c["ep"], c["tmax"]] for c in dump["asme3d"]], {},
          ["The model applies only while R = S_y / S_u is below the class's r₀ (m₂ > 0), and up to the class's upper temperature."],
          "in", "Class", "Material class", f"ASME BPVC Section VIII Division 2 (2023), {locator}")
    return [path]


def main():
    dump = json.loads(pathlib.Path(sys.argv[1]).read_text())
    only = sys.argv[3] if len(sys.argv) > 3 and sys.argv[2] == "--only" else None
    makers = {"standard": standard_tables, "pipe": pipe_tables, "shapes": shape_tables, "asce7": asce7_tables, "asme3d": asme3d_tables}
    if only and only not in makers:
        sys.exit(f"--only takes one of {', '.join(makers)}")
    written = [p for k, f in makers.items() if not only or k == only for p in f(dump)]
    print(f"{len(written)} table templates")


if __name__ == "__main__":
    main()
