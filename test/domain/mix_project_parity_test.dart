import 'dart:convert';
import 'dart:io';

import 'package:dj_brain_studio/domain/models/mix_project.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('Dart flattenClips matches Rust golden_mix_v1.json parity output', () {
    final file = File('schemas/fixtures/golden_mix_v1.json');
    expect(file.existsSync(), isTrue);
    final decoded = jsonDecode(file.readAsStringSync()) as Map<String, dynamic>;
    final project = MixProjectModel.fromJson(decoded);
    final segs = flattenClips(project);

    expect(segs.length, 4);
    expect(segs[0].clipId, 'clip-1');
    expect(segs[0].sourceOutSec, closeTo(12.0, 1e-3));
    expect(segs[1].sourceInSec, closeTo(8.0, 1e-3));
    expect(segs[1].xfadeInMs, closeTo(20.0, 1e-6));
    expect(segs.where((s) => s.clipId == 'clip-2').length, 1);
  });
}
