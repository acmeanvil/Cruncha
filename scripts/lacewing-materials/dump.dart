// SPDX-License-Identifier: GPL-3.0-or-later
// Dumps Lacewing Lab's material library as JSON (ADR-0051), for scripts/gen-materials.py. Run it
// with Lacewing's own package config, so nothing is written into that repository:
//
//   dart run --packages=$LACEWING/.dart_tool/package_config.json scripts/lacewing-materials/dump.dart > materials.json
//
// where $LACEWING is ~/Developer/Tension_Meter/App. Values are Lacewing's: SI base units (Pa,
// K, kg/m³, W/m·K, J/kg·K, 1/K, Ω·m, m²/s, Pa·√m; elongation in %). Points Lacewing derives
// (K and G from E and ν, c_p from k, ρ and α) are marked `derived`; the generator leaves them out
// and inserts their formulas instead. The output holds licensed values: never commit it.
import 'dart:convert';
import 'dart:io';

import 'package:cicada_core/profiles/material.dart';
import 'package:cicada_core/profiles/material_details.dart';

Map<String, Object?> source(MaterialSource s) => {'title': s.title, 'link': s.link, 'derived': s.derived};

Map<String, Object?> material(Material m) {
  final d = MaterialDetails.of(m);
  return {
    'name': m.name,
    'type': m.materialType,
    'group': m.materialGroup,
    'specification': m.specification,
    'notes': m.notes,
    'density': m.densityKgM3,
    'modulus': m.modulusOfElasticityPa,
    'yield': m.yieldStrengthPa,
    'ultimate': m.ultimateStrengthPa,
    'fullRange': d.fullRange,
    'thermalFrom': d.thermalFrom,
    'curveModel': {'kind': d.curveModel.kind.name, 'asmeClass': d.curveModel.asmeClass?.name},
    'points': {
      for (final p in d.properties)
        p.name: [
          for (final x in d.points(p))
            {'kelvin': x.kelvin, 'value': x.value, 'source': source(x.source), 'reference': x.reference, 'note': x.note},
        ],
    },
    'sn': [
      for (final c in d.snCurves)
        {
          'name': c.name,
          'basis': c.basis,
          'points': [for (final p in c.points) [p.cycles, p.stress]],
          'source': source(c.source),
          'reference': c.reference,
        },
    ],
    'creep': [
      for (final c in d.creep)
        {
          'kind': c.criterion.kind.name,
          'label': c.criterion.label,
          'hours': c.criterion.hours,
          'strainPercent': c.criterion.strainPercent,
          'ratePercentPerHour': c.criterion.ratePercentPerHour,
          'basis': c.basis,
          'points': [for (final p in c.points) [p.kelvin, p.stress]],
          'source': source(c.source),
          'reference': c.reference,
        },
    ],
    'strainLife': [
      for (final s in d.strainLife)
        {
          'model': s.isLanger ? 'langer' : 'coffinMansonBasquin',
          'a': s.langerA,
          'b': s.langerB,
          'c': s.langerC,
          'fatigueStrength': s.fatigueStrength,
          'strengthExponent': s.strengthExponent,
          'fatigueDuctility': s.fatigueDuctility,
          'ductilityExponent': s.ductilityExponent,
          'modulus': s.modulus,
          'source': source(s.source),
          'reference': s.reference,
        },
    ],
    'transitions': [
      for (final t in d.transitions)
        {'kind': t.kind.name, 'kelvin': t.kelvin, 'upperKelvin': t.upperKelvin, 'source': source(t.source), 'reference': t.reference},
    ],
    'dielectric': [
      for (final e in d.dielectricStrengths)
        {
          'voltsPerMetre': e.voltsPerMetre,
          'thickness': e.thicknessM,
          'kelvin': e.kelvin,
          'method': e.method,
          'note': e.note,
          'source': source(e.source),
          'reference': e.reference,
        },
    ],
    'tracking': [
      for (final t in d.trackingIndices)
        {'volts': t.volts, 'method': t.method, 'note': t.note, 'source': source(t.source), 'reference': t.reference},
    ],
    'weldFillers': [
      for (final (f, note) in d.weldFillers)
        {
          'name': f.name,
          'classification': f.classification,
          'process': f.process,
          'basis': f.basis,
          'tensile': f.tensileStrengthPa,
          'yield': f.yieldStrengthPa,
          'elongation': f.elongationPercent,
          'source': source(f.source),
          'link': f.link,
          'note': f.note,
          'forThis': note,
        },
    ],
    'weldNote': d.weldNote,
  };
}

void main() {
  stdout.write(const JsonEncoder.withIndent(' ').convert({
    'materials': [for (final m in Materials.all) material(m)],
  }));
}
