import 'package:dj_brain_studio/data/services/studio_engine_service.dart';
import 'package:dj_brain_studio/main.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

class _OfflineFakeEngine extends StudioEngineService {
  @override
  bool get isConnected => false;

  @override
  bool start() => false;

  @override
  void dispose() {}
}

void main() {
  for (final size in const [Size(1280, 720), Size(1440, 900), Size(1920, 1080)]) {
    testWidgets('All 5 workspaces render cleanly at ${size.width.toInt()}x${size.height.toInt()}', (tester) async {
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      await tester.pumpWidget(
        DjBrainStudioApp(
          engineOverride: _OfflineFakeEngine(),
          pollInterval: null,
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('DJ BRAIN STUDIO'), findsOneWidget);
      expect(find.text('DOUBLE-DROP AUDITOR (±15 ms)'), findsOneWidget);

      for (final label in ['Library', 'DNA', 'Architect', 'Export/MCP', 'Decks']) {
        await tester.tap(find.text(label));
        await tester.pumpAndSettle();
      }
      expect(tester.takeException(), isNull);
    });
  }
}
