// SPDX-License-Identifier: GPL-3.0-or-later
// Dumps the sketches Lacewing Lab's calculators draw (ADR-0049 §5) as JSON, for
// scripts/gen-template-figures.py. Each calculator page is opened as Lacewing's own screen tests
// open one, and every Sketch on it is read back as its shapes. Run it from Lacewing's app with
// its own packages; nothing is written into that repository but Flutter's usual caches:
//
//   cd $LACEWING/apps/lacewing_lab
//   FIGURES_OUT=/tmp/figures.json flutter test --no-pub $CRUNCHA/scripts/lacewing-figures/dump_test.dart
//
// where $LACEWING is ~/Developer/Tension_Meter/App.
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lacewing_lab/app.dart';
import 'package:lacewing_lab/calculators/registry.dart';
import 'package:lacewing_lab/calculators/sketch.dart';
import 'package:lacewing_lab/storage/app_data.dart';

List<double> pt(Offset o) => [o.dx, o.dy];

Map<String, Object?> shape(Shape s) => switch (s) {
      Box(:final rect, :final accent, :final fill) => {'box': [pt(rect.topLeft), pt(rect.bottomRight)], 'accent': accent, 'fill': fill},
      Disc(:final centre, :final radius, :final fill, :final accent) => {'disc': pt(centre), 'radius': radius, 'fill': fill, 'accent': accent},
      Poly(:final points, :final fill, :final accent, :final open, :final dashed) =>
        {'poly': [for (final p in points) pt(p)], 'fill': fill, 'accent': accent, 'open': open, 'dashed': dashed},
      Stroke(:final a, :final b, :final dashed, :final current) => {'line': [pt(a), pt(b)], 'dashed': dashed, 'accent': current},
      Dimension(:final a, :final b, :final label, :final offset) => {'dimension': [pt(a), pt(b)], 'label': label, 'offset': offset},
      Note(:final at, :final text, :final accent) => {'note': pt(at), 'label': text, 'accent': accent},
      Marker(:final at, :final text) => {'marker': pt(at), 'label': text},
    };

void main() {
  final out = <String, Object?>{};
  late Directory dir;
  setUpAll(() => dir = Directory.systemTemp.createTempSync('lacewing-figures'));
  tearDownAll(() {
    dir.deleteSync(recursive: true);
    final path = Platform.environment['FIGURES_OUT'] ?? 'figures.json';
    File(path).writeAsStringSync(const JsonEncoder.withIndent(' ').convert(out));
    stdout.writeln('${out.length} calculators with figures written to $path');
  });

  for (final c in calculators) {
    testWidgets(c.id, (tester) async {
      tester.view.physicalSize = const Size(1300, 4000);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(ProviderScope(
        overrides: [appDataDirectoryProvider.overrideWithValue(dir), ...lacewingOverrides],
        child: MaterialApp(home: Builder(builder: c.page)),
      ));
      await tester.pump();
      await tester.pump();
      tester.takeException();
      final sketches = tester.widgetList<Sketch>(find.byType(Sketch, skipOffstage: false)).toList();
      if (sketches.isEmpty) return;
      out[c.id] = {
        'title': c.title,
        'sketches': [
          for (final s in sketches) {'width': s.width, 'shapes': [for (final x in s.shapes) shape(x)]},
        ],
      };
    });
  }
}
