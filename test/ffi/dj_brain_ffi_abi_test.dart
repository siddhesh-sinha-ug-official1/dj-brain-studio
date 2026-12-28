import 'dart:ffi' as ffi;
import 'dart:io';

import 'package:dj_brain_studio/data/ffi/dj_brain_abi.dart';
import 'package:dj_brain_studio/data/services/studio_engine_service.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('Native dj_brain_engine.dll matches ABI v2 layout and lifecycle', () {
    final dll = File('native/target/release/dj_brain_engine.dll');
    expect(dll.existsSync(), isTrue, reason: 'Run cargo build --release before flutter test');

    final dylib = ffi.DynamicLibrary.open(dll.absolute.path);
    final bindings = DjBrainNativeBindings(dylib);
    expect(bindings.abiVersion(), kDjBrainAbiVersion);
    expect(bindings.deckSize(), 356);
    expect(bindings.snapshotSize(), 2312);
    expect(bindings.snapshotSize(), ffi.sizeOf<DjBrainEngineSnapshotC>());
    expect(bindings.deckSize(), ffi.sizeOf<DjBrainDeckSnapshotC>());

    final svc = StudioEngineService(explicitLibPath: dll.absolute.path);
    expect(svc.start(), isTrue);
    final snap = svc.pollSnapshot();
    expect(snap.connected, isTrue);
    expect(snap.masterDeck, -1);
    final cfgRes = svc.invoke({'cmd': 'get_config'});
    expect(cfgRes['ok'], isTrue);
    svc.dispose();
  });
}
